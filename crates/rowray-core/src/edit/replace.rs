//! Find & replace (step 21): every cell the search matches, with its new value. Planned on
//! a worker (progress, Stop), then shown as "N cells in M rows will change" with the first
//! changes, then applied by the app as one undo step.

use std::ops::Range;

use rayon::prelude::*;

use crate::error::Error;
use crate::job::{CancelToken, Progress};
use crate::record::{FieldParser, Record};
use crate::search::{Haystack, Matcher};

/// Most bytes of changed rows a replace may keep (each changed row is held whole, as a
/// line, until the file is saved).
pub const REPLACE_LIMIT: usize = 512 << 20;

/// Changes shown before applying.
pub const PREVIEW: usize = 20;

/// Rows per unit of work (cancel and progress between units).
const CHUNK_ROWS: u64 = 4096;

/// One cell to change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellReplace {
    /// Logical row.
    pub row: u64,
    /// Field.
    pub field: usize,
    /// The value now.
    pub before: Box<[u8]>,
    /// The value after the replace.
    pub after: Box<[u8]>,
}

/// What a replace will do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReplacePlan {
    /// Every cell that changes, in row then field order.
    pub cells: Vec<CellReplace>,
    /// Rows with at least one change.
    pub rows: u64,
    /// Bytes the changed rows will hold.
    pub bytes: usize,
}

impl ReplacePlan {
    /// The first changes, to show before applying.
    pub fn preview(&self) -> &[CellReplace] {
        &self.cells[..self.cells.len().min(PREVIEW)]
    }
}

/// Plans replacing what `matcher` finds in the rows of `hay` (its view, or every row) by
/// `with` (`expand`: regex groups such as `$1`). Cells that would stay the same are left
/// out. Runs on all cores; progress counts rows.
///
/// # Errors
/// [`Error::Cancelled`]; [`Error::ReplaceTooBig`] past `limit` bytes of changed rows.
pub fn plan_replace(
    hay: &Haystack<'_>,
    matcher: &Matcher,
    with: &[u8],
    expand: bool,
    limit: usize,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<ReplacePlan, Error> {
    let rows = hay.len();
    progress.reset(rows);
    let units: Vec<Range<u64>> = (0..rows)
        .step_by(CHUNK_ROWS as usize)
        .map(|a| a..(a + CHUNK_ROWS).min(rows))
        .collect();
    let too_big = || Error::ReplaceTooBig {
        limit_mb: (limit >> 20) as u64,
    };
    let held = std::sync::atomic::AtomicUsize::new(0);
    let parts: Vec<Result<ReplacePlan, Error>> = units
        .into_par_iter()
        .map_init(
            || (FieldParser::new(hay.delimiter()), Record::default()),
            |(parser, record), unit| {
                cancel.check()?;
                let part = plan_unit(hay, matcher, with, expand, unit.clone(), parser, record);
                progress.add(unit.end - unit.start);
                let total = held.fetch_add(part.bytes, std::sync::atomic::Ordering::Relaxed);
                if total + part.bytes > limit {
                    return Err(too_big());
                }
                Ok(part)
            },
        )
        .collect();
    let mut plan = ReplacePlan::default();
    for part in parts {
        let part = part?;
        plan.rows += part.rows;
        plan.bytes += part.bytes;
        plan.cells.extend(part.cells);
    }
    cancel.check()?;
    // In view order the rows may not ascend; the app applies them in any order.
    Ok(plan)
}

fn plan_unit(
    hay: &Haystack<'_>,
    matcher: &Matcher,
    with: &[u8],
    expand: bool,
    unit: Range<u64>,
    parser: &mut FieldParser,
    record: &mut Record,
) -> ReplacePlan {
    let mut out = ReplacePlan::default();
    for pos in unit {
        let row = hay.file_row(pos);
        let raw = hay.raw(row);
        if !matcher.may_match_row(raw) {
            continue;
        }
        parser.parse(raw, record);
        hay.rows.project(record);
        let before = out.cells.len();
        let mut try_field = |field: usize, cell: &[u8]| {
            if let Some(new) = matcher.replace(cell, with, expand)
                && new != cell
            {
                // Both values (the edit and undo), with their bookkeeping.
                out.bytes += new.len() + cell.len() + 48;
                out.cells.push(CellReplace {
                    row,
                    field,
                    before: cell.into(),
                    after: new.into(),
                });
            }
        };
        match matcher.column() {
            Some(c) => {
                if let Some(cell) = record.get(c) {
                    try_field(c, cell);
                }
            }
            None => {
                for (i, cell) in record.iter().enumerate() {
                    try_field(i, cell);
                }
            }
        }
        if out.cells.len() > before {
            out.rows += 1;
            // The row is held whole once changed, as a line.
            out.bytes += raw.len();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::Dialect;
    use crate::edit::Rows;
    use crate::index::RowIndex;
    use crate::search::{SearchMode, SearchQuery};

    fn plan(
        text: &[u8],
        find: &str,
        mode: SearchMode,
        with: &str,
        limit: usize,
    ) -> Result<ReplacePlan, Error> {
        let d = Dialect {
            delimiter: b',',
            has_header: true,
            line_ending: None,
        };
        let idx = RowIndex::build(text, &d, &CancelToken::new(), &Progress::default()).unwrap();
        let hay = Haystack::of_rows(Rows::new(text, &idx, b','));
        let m = Matcher::new(&SearchQuery {
            text: find.into(),
            mode,
            match_case: true,
            whole_word: false,
            column: None,
        })
        .unwrap();
        let expand = mode == SearchMode::Regex;
        plan_replace(
            &hay,
            &m,
            with.as_bytes(),
            expand,
            limit,
            &CancelToken::new(),
            &Progress::default(),
        )
    }

    #[test]
    fn plain_replaces_every_match_as_typed() {
        let text = b"a,b\nUSD 10,USD\nEUR,x\n";
        let p = plan(text, "USD", SearchMode::Plain, "$1 US", usize::MAX).unwrap();
        let after: Vec<&[u8]> = p.cells.iter().map(|c| &c.after[..]).collect();
        assert_eq!(after, [&b"$1 US 10"[..], b"$1 US"]);
        assert_eq!((p.rows, p.cells[1].field), (1, 1));
        assert_eq!(&p.cells[0].before[..], b"USD 10");
    }

    #[test]
    fn regex_groups_expand() {
        let text = b"d\n2024-01-31\n1999-12-01\nnone\n";
        let p = plan(
            text,
            r"(\d{4})-(\d{2})-(\d{2})",
            SearchMode::Regex,
            "$3/$2/$1",
            usize::MAX,
        )
        .unwrap();
        let after: Vec<&[u8]> = p.cells.iter().map(|c| &c.after[..]).collect();
        assert_eq!(after, [&b"31/01/2024"[..], b"01/12/1999"]);
        assert_eq!(p.preview().len(), 2);
    }

    #[test]
    fn same_value_is_no_change_and_the_limit_refuses() {
        let text = b"a\nx\nx\n";
        assert!(
            plan(text, "x", SearchMode::Plain, "x", usize::MAX)
                .unwrap()
                .cells
                .is_empty()
        );
        let e = plan(text, "x", SearchMode::Plain, "y", 10).unwrap_err();
        assert!(matches!(e, Error::ReplaceTooBig { .. }), "{e}");
    }
}
