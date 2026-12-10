//! File check and column profile (step 14): what is wrong with a file, and what each column
//! holds. One pass over every row on all cores, with progress (rows) and cancel.
//!
//! Findings are never fixes: the file is only read. Each finding lists the data rows it
//! is about, so the grid can show just those rows.

mod distinct;
mod profile;
mod scan;

use std::sync::Arc;

use rayon::prelude::*;

pub use distinct::DistinctCount;
pub use profile::ColumnProfile;

use crate::BrokenKind;
use crate::edit::Rows;
use crate::error::Error;
use crate::job::{CancelToken, Progress};
use crate::number::NumberFormat;
use crate::record::{FieldParser, Record};
use crate::search::Haystack;
use scan::{Part, ending};

/// Distinct hashes all unique counters may keep at once (8 bytes each, kept twice over
/// while counting: ≈ 64 MB at most). Split between columns and workers.
const UNIQUE_BUDGET: usize = 4 << 20;
/// Bounds of the per-column limit set from the budget.
const UNIQUE_MIN: usize = 64;
const UNIQUE_MAX: usize = 65_536;
/// Rows per unit of work (cancel and progress between units).
const CHUNK_ROWS: usize = 16_384;
/// Most columns profiled (the grid shows as many). The rest are counted in
/// [`FileCheck::not_profiled`], so a header of a million names can't use up memory.
pub const MAX_PROFILE_COLUMNS: usize = 16_384;

/// How a line ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineEnd {
    /// `\r\n` (Windows).
    Crlf,
    /// `\n` (macOS, Linux).
    Lf,
    /// `\r` alone (old Mac).
    Cr,
}

impl LineEnd {
    /// Its usual name.
    pub fn name(self) -> &'static str {
        match self {
            LineEnd::Crlf => "CRLF",
            LineEnd::Lf => "LF",
            LineEnd::Cr => "CR",
        }
    }
}

/// Records ending with each kind of line end (the last record may have none).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineEnds {
    /// `\r\n`.
    pub crlf: u64,
    /// `\n`.
    pub lf: u64,
    /// `\r`.
    pub cr: u64,
    /// No line end (the last record of a file without a final newline).
    pub none: u64,
}

impl LineEnds {
    fn add(&mut self, end: Option<LineEnd>) {
        match end {
            Some(LineEnd::Crlf) => self.crlf += 1,
            Some(LineEnd::Lf) => self.lf += 1,
            Some(LineEnd::Cr) => self.cr += 1,
            None => self.none += 1,
        }
    }

    fn merge(&mut self, o: LineEnds) {
        self.crlf += o.crlf;
        self.lf += o.lf;
        self.cr += o.cr;
        self.none += o.none;
    }

    /// The most used line end, if any record has one (ties: CRLF, then LF).
    pub fn most(&self) -> Option<LineEnd> {
        [
            (self.crlf, LineEnd::Crlf),
            (self.lf, LineEnd::Lf),
            (self.cr, LineEnd::Cr),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .max_by_key(|(n, e)| (*n, std::cmp::Reverse(*e as u8)))
        .map(|(_, e)| e)
    }

    /// More than one kind of line end is used.
    pub fn mixed(&self) -> bool {
        [self.crlf, self.lf, self.cr]
            .iter()
            .filter(|&&n| n > 0)
            .count()
            > 1
    }
}

/// What a finding is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FindingKind {
    /// Rows with `fields` fields instead of `expected`.
    FieldCount {
        /// Fields in these rows.
        fields: u64,
        /// Fields a row should have.
        expected: u64,
    },
    /// A quote opened and never closed: the row runs to the end of the file.
    UnclosedQuote,
    /// Bytes that aren't valid UTF-8 (the grid shows `�`).
    InvalidUtf8,
    /// Characters that could not be read when the file was converted to UTF-8 (`�`).
    Unreadable,
    /// Values with spaces, tabs or non-breaking spaces at the start or end.
    Spaces,
    /// Rows where every field is empty.
    EmptyRows,
    /// Blank lines, which are skipped when reading (rows: the rows they follow).
    BlankLines,
    /// Rows that don't end like most (`most`).
    MixedLineEnds {
        /// The line end most rows have.
        most: LineEnd,
    },
    /// Header names used by more than one column (the name as stored, and the columns).
    DuplicateNames {
        /// The name.
        name: String,
        /// Its columns (0-based).
        columns: Vec<usize>,
    },
    /// Columns with an empty header name.
    EmptyNames {
        /// The columns (0-based).
        columns: Vec<usize>,
    },
}

impl FindingKind {
    /// It breaks rows (fields land in the wrong column), rather than something to look at.
    pub fn breaks_rows(&self) -> bool {
        matches!(
            self,
            FindingKind::FieldCount { .. } | FindingKind::UnclosedQuote
        )
    }
}

/// Something worth knowing about a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// What it is.
    pub kind: FindingKind,
    /// The data rows concerned (0-based, ascending). Empty for header findings.
    pub rows: Arc<[u32]>,
    /// How many cells (spaces) or lines (blank lines); otherwise the row count.
    pub count: u64,
}

/// What [`check_file`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCheck {
    /// Data rows checked.
    pub rows: u64,
    /// Findings, those that break rows first.
    pub findings: Vec<Finding>,
    /// Line ends of all records, the header included.
    pub line_ends: LineEnds,
    /// Header names, when the file has a header.
    pub header_names: Option<usize>,
    /// One profile per expected column (the header's count). Extra fields of broken rows
    /// aren't profiled; those rows are findings.
    pub columns: Vec<ColumnProfile>,
    /// Columns past [`MAX_PROFILE_COLUMNS`], not profiled.
    pub not_profiled: u64,
    /// Distinct values counted exactly per column; past this the count is estimated.
    pub unique_limit: usize,
}

impl FileCheck {
    /// Findings that break rows.
    pub fn breaking(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.kind.breaks_rows())
            .count()
    }
}

/// Checks every row of `hay` (its `rows` are ignored: the whole file is checked).
/// `converted`: the text is a UTF-8 copy of a file in another encoding. `formats` gives
/// each field's number format (missing: dot decimal). Run it on a worker.
///
/// # Errors
/// [`Error::Cancelled`], or [`Error::TooManyRows`] past `u32::MAX` data rows.
pub fn check_file(
    hay: &Haystack<'_>,
    converted: bool,
    formats: &[NumberFormat],
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<FileCheck, Error> {
    let index = hay.rows.index();
    let n = hay.rows.row_count();
    let n32 = u32::try_from(n).map_err(|_| Error::TooManyRows)?;
    progress.reset(n.max(1));
    let expected = index.expected_fields();
    let ncols =
        usize::try_from(expected).map_or(MAX_PROFILE_COLUMNS, |n| n.min(MAX_PROFILE_COLUMNS));
    // Every worker keeps a counter per column: fewer workers for very wide files, so the
    // counters together stay within the budget even at their smallest.
    let workers = rayon::current_num_threads()
        .min(UNIQUE_BUDGET / (ncols.max(1) * UNIQUE_MIN))
        .max(1);
    let unique_limit =
        (UNIQUE_BUDGET / workers.saturating_mul(ncols).max(1)).clamp(UNIQUE_MIN, UNIQUE_MAX);
    let formats: Vec<NumberFormat> = (0..ncols)
        .map(|f| formats.get(f).copied().unwrap_or_default())
        .collect();

    // One contiguous range per worker, so the counters stay few; units inside for cancel.
    let per = (n32 as usize).div_ceil(workers).max(1);
    let ranges: Vec<std::ops::Range<u32>> = (0..n32 as usize)
        .step_by(per)
        .map(|a| a as u32..(a + per).min(n32 as usize) as u32)
        .collect();
    let parts: Vec<Result<Part, Error>> = ranges
        .into_par_iter()
        .map(|range| {
            let mut part = Part::new(&formats, unique_limit);
            let mut parser = FieldParser::new(hay.delimiter());
            let mut record = Record::default();
            let mut start = range.start;
            while start < range.end {
                cancel.check()?;
                let end = range.end.min(start.saturating_add(CHUNK_ROWS as u32));
                for row in start..end {
                    let raw = hay.raw(u64::from(row));
                    parser.parse(raw, &mut record);
                    hay.rows.project(&mut record);
                    part.add_row(row, raw, hay.original(u64::from(row)), &record, converted);
                }
                progress.add(u64::from(end - start));
                start = end;
            }
            Ok(part)
        })
        .collect();
    let mut all = Part::new(&formats, unique_limit);
    for part in parts {
        all.merge(part?);
    }
    cancel.check()?;

    // The header record's line end, and blank lines before or after it.
    let mut line_ends = all.line_ends;
    let mut blank_lines = all.blank_lines;
    if let Some(range) = index.header_range() {
        let (end, blanks) = ending(&hay.rows.text()[range]);
        line_ends.add(end);
        blank_lines += blanks;
    }
    blank_lines += leading_blank_lines(hay);

    let mut findings = broken_findings(&hay.rows);
    let mut push = |kind, rows: Vec<u32>, count| {
        if count > 0 {
            findings.push(Finding {
                kind,
                rows: rows.into(),
                count,
            });
        }
    };
    let bad_text = if converted {
        FindingKind::Unreadable
    } else {
        FindingKind::InvalidUtf8
    };
    let bad = all.bad_text.len() as u64;
    push(bad_text, all.bad_text, bad);
    push(FindingKind::Spaces, all.spaces, all.space_cells);
    let empty = all.empty_rows.len() as u64;
    push(FindingKind::EmptyRows, all.empty_rows, empty);
    push(FindingKind::BlankLines, all.blank_before, blank_lines);
    if line_ends.mixed()
        && let Some(most) = line_ends.most()
    {
        let rows = odd_line_ends(hay, n32, most, cancel)?;
        let count = rows.len() as u64;
        // Only the header may end differently: still a finding, with no rows to show.
        findings.push(Finding {
            kind: FindingKind::MixedLineEnds { most },
            rows: rows.into(),
            count,
        });
    }
    let header_names = header_findings(hay, &mut findings);
    // Stable: rows that break first, then in the order above.
    findings.sort_by_key(|f| !f.kind.breaks_rows());

    let columns = all
        .columns
        .into_iter()
        .enumerate()
        .map(|(c, acc)| acc.finish(c))
        .collect();
    Ok(FileCheck {
        rows: n,
        findings,
        line_ends,
        header_names,
        columns,
        not_profiled: expected.saturating_sub(ncols as u64),
        unique_limit,
    })
}

/// Data row `row` as mapped: line ends are the file's, not the edits'.
fn raw<'a>(hay: &Haystack<'a>, row: u64) -> &'a [u8] {
    hay.original(row)
}

/// Wrong field counts (one finding per count) and unclosed quotes, from the index, at
/// their logical rows (deleted rows left out; added rows are written whole, so never
/// broken).
fn broken_findings(rows: &Rows<'_>) -> Vec<Finding> {
    let index = rows.index();
    let header = u64::from(index.has_header());
    // Once rows were added or deleted: each file row's logical position. Rows never move,
    // so positions stay ascending.
    let positions: Option<Vec<u32>> = rows.edits().order().map(|order| {
        let mut pos = vec![u32::MAX; index.row_count() as usize];
        for (p, id) in order.iter().enumerate() {
            if let Some(r) = id.file_row() {
                pos[r as usize] = p as u32;
            }
        }
        pos
    });
    let mut by_count: Vec<(u64, Vec<u32>)> = Vec::new();
    let mut quote = Vec::new();
    for b in index.broken() {
        // Data rows fit in `u32`: checked before the pass.
        let Some(row) = b.record.checked_sub(header).map(|r| r as u32) else {
            continue;
        };
        let row = match &positions {
            Some(p) => match p.get(row as usize) {
                Some(&p) if p != u32::MAX => p,
                _ => continue,
            },
            None => row,
        };
        match b.kind {
            BrokenKind::UnterminatedQuote => quote.push(row),
            BrokenKind::TooManyFields | BrokenKind::TooFewFields => {
                match by_count.iter_mut().find(|(f, _)| *f == b.fields) {
                    Some((_, rows)) => rows.push(row),
                    None => by_count.push((b.fields, vec![row])),
                }
            }
        }
    }
    // Most rows first.
    by_count.sort_by_key(|(f, rows)| (std::cmp::Reverse(rows.len()), *f));
    let expected = index.expected_fields();
    let mut out: Vec<Finding> = by_count
        .into_iter()
        .map(|(fields, rows)| Finding {
            count: rows.len() as u64,
            kind: FindingKind::FieldCount { fields, expected },
            rows: rows.into(),
        })
        .collect();
    if !quote.is_empty() {
        out.push(Finding {
            count: quote.len() as u64,
            kind: FindingKind::UnclosedQuote,
            rows: quote.into(),
        });
    }
    out
}

/// Blank lines before the first record.
fn leading_blank_lines(hay: &Haystack<'_>) -> u64 {
    let text = hay.rows.text();
    let Some(first) = hay.rows.index().record_range(0) else {
        return 0;
    };
    scan::count_breaks(&text[..first.start]) + {
        let raw = &text[first];
        let lead = raw
            .iter()
            .position(|&b| b != b'\n' && b != b'\r')
            .unwrap_or(0);
        scan::count_breaks(&raw[..lead])
    }
}

/// Data rows whose line end isn't `most` (a second, light pass: only line ends are read).
fn odd_line_ends(
    hay: &Haystack<'_>,
    n: u32,
    most: LineEnd,
    cancel: &CancelToken,
) -> Result<Vec<u32>, Error> {
    let parts: Vec<Result<Vec<u32>, Error>> = (0..n as usize)
        .step_by(CHUNK_ROWS)
        .collect::<Vec<_>>()
        .into_par_iter()
        .map(|a| {
            cancel.check()?;
            let b = (a + CHUNK_ROWS).min(n as usize);
            Ok((a as u32..b as u32)
                .filter(|&row| {
                    let (end, _) = ending(raw(hay, u64::from(row)));
                    end.is_some_and(|e| e != most)
                })
                .collect())
        })
        .collect();
    let mut rows = Vec::new();
    for p in parts {
        rows.extend(p?);
    }
    Ok(rows)
}

/// Duplicate and empty header names; returns the number of names.
fn header_findings(hay: &Haystack<'_>, findings: &mut Vec<Finding>) -> Option<usize> {
    hay.rows.index().header_range()?;
    let mut record = Record::default();
    hay.rows
        .read_header(&mut FieldParser::new(hay.delimiter()), &mut record);
    let names: Vec<&[u8]> = record.iter().collect();
    let mut empty = Vec::new();
    let mut seen: Vec<(&[u8], Vec<usize>)> = Vec::new();
    for (c, name) in names.iter().enumerate() {
        if name.trim_ascii().is_empty() {
            empty.push(c);
        } else {
            match seen.iter_mut().find(|(n, _)| n == name) {
                Some((_, cols)) => cols.push(c),
                None => seen.push((name, vec![c])),
            }
        }
    }
    for (name, columns) in seen.into_iter().filter(|(_, c)| c.len() > 1) {
        findings.push(Finding {
            count: columns.len() as u64,
            kind: FindingKind::DuplicateNames {
                name: String::from_utf8_lossy(name).into_owned(),
                columns,
            },
            rows: Arc::from(Vec::new()),
        });
    }
    if !empty.is_empty() {
        findings.push(Finding {
            count: empty.len() as u64,
            kind: FindingKind::EmptyNames { columns: empty },
            rows: Arc::from(Vec::new()),
        });
    }
    Some(names.len())
}

#[cfg(test)]
mod tests;
