//! Writing a file's rows with their edits in the file's own encoding (step 20).
//!
//! The text between edited records is copied as it is (encoded back for a converted file);
//! an edited record is its re-encoded line plus the original record's own line end, so a
//! diff of the saved file shows only the edited lines.
//!
//! Once rows were added or deleted (step 21) the rows are written in their new order: runs
//! of file rows still next to each other are copied as one piece; an added row gets the
//! file's line end; a file row that had none (the last one) gets it when rows follow;
//! a row with an unclosed quote that is no longer last is written as a normal record (it
//! would take the rows after it), counted as a broken row rewritten.

mod columns;

use std::io::{self, Write};

use crate::edit::{RowId, Rows, encode_fields};
use crate::encoding::TextEncoding;
use crate::error::Error;
use crate::index::BrokenKind;
use crate::job::{CancelToken, Progress};
use crate::record::{FieldParser, Record};

/// Bytes copied between checks for cancel (and progress updates).
const COPY_STEP: usize = 4 << 20;

/// How a file is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveFormat {
    /// Encoding of the written file.
    pub encoding: TextEncoding,
    /// Start it with the encoding's byte order mark (ignored for Windows-1252, which has none).
    pub bom: bool,
}

impl SaveFormat {
    /// UTF-8, with or without a byte order mark.
    pub fn utf8(bom: bool) -> Self {
        SaveFormat {
            encoding: TextEncoding::Utf8,
            bom,
        }
    }
}

/// What a save wrote.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SaveStats {
    /// Records written from their edits.
    pub rows_changed: u64,
    /// Changed cells.
    pub cells_changed: u64,
    /// Rows added.
    pub rows_added: u64,
    /// File rows left out (deleted).
    pub rows_deleted: u64,
    /// Rows the index found broken (wrong field count, unclosed quote) that were written
    /// from their cells as shown.
    pub broken_rewritten: u64,
    /// Column changes saved.
    pub columns: crate::edit::ColumnCounts,
    /// Bytes written.
    pub bytes: u64,
}

/// Checks that every edited value can be stored in `format`'s encoding.
///
/// # Errors
/// [`Error::Unencodable`] with the count of such cells and the first one.
pub fn check_encodable(rows: &Rows<'_>, format: SaveFormat) -> Result<(), Error> {
    if format.encoding != TextEncoding::Windows1252 {
        return Ok(()); // UTF-8 and UTF-16 store every character.
    }
    let mut cells = 0u64;
    let mut first = None;
    let layer = rows.edits().columns();
    for (id, patch) in rows.edits().patches() {
        for (field, value) in patch.cells() {
            let column = match layer {
                Some(l) => match l.column_of(field) {
                    Some(c) => c,
                    None => continue, // A deleted column isn't saved.
                },
                None => field,
            };
            if !fits_windows_1252(value) {
                cells += 1;
                if first.is_none() {
                    first = rows.position_of(id).map(|row| (row, column));
                }
            }
        }
    }
    // Names typed for columns (shown in the header).
    if let Some(l) = layer.filter(|_| rows.has_header()) {
        for c in 0..l.order().len() {
            if l.name(c).is_some_and(|n| !fits_windows_1252(n)) {
                cells += 1;
                first.get_or_insert((0, c));
            }
        }
    }
    match first {
        None => Ok(()),
        Some(first) => Err(Error::Unencodable {
            cells,
            encoding: format.encoding.name(),
            first,
        }),
    }
}

fn fits_windows_1252(value: &[u8]) -> bool {
    let text = String::from_utf8_lossy(value);
    let (_, _, had_errors) = encoding_rs::WINDOWS_1252.encode(&text);
    !had_errors && !matches!(text, std::borrow::Cow::Owned(_))
}

/// Writes `rows` (the mapped text with its edits) in `format` to `out`. Progress counts
/// bytes of the mapped text.
///
/// # Errors
/// [`Error::Cancelled`] when `cancel` is set; [`Error::Write`] (place "the file") if `out`
/// fails; [`Error::Unencodable`] if a value can't be stored (call [`check_encodable`]
/// first to name the cells).
pub fn write_rows<W: Write>(
    rows: Rows<'_>,
    format: SaveFormat,
    out: &mut W,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<SaveStats, Error> {
    progress.reset(rows.text().len() as u64);
    let mut sink = Sink {
        out,
        encoding: format.encoding,
        stats: SaveStats::default(),
        scratch: Vec::new(),
    };
    if format.bom {
        sink.raw(format.encoding.bom())?;
    }
    if let Some(layer) = rows.edits().columns_to_write() {
        columns::write_columns(&rows, layer, &mut sink, cancel, progress)?;
    } else if rows.is_reordered() {
        write_reordered(&rows, &mut sink, cancel, progress)?;
    } else {
        write_in_place(&rows, &mut sink, cancel, progress)?;
    }
    sink.stats.rows_added = rows.edits().rows_added();
    sink.stats.rows_deleted = rows.edits().rows_deleted();
    sink.stats.columns = rows.edits().column_counts();
    sink.out.flush().map_err(write_error)?;
    Ok(sink.stats)
}

/// Rows in the file's order: the text between edited rows is copied as it is.
fn write_in_place<W: Write>(
    rows: &Rows<'_>,
    sink: &mut Sink<'_, W>,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<(), Error> {
    let text = rows.text();
    let index = rows.index();
    let mut pos = 0usize;
    for (id, patch) in rows.edits().patches() {
        // Without an order list every row shown is a file row.
        let Some(row) = id.file_row().map(u64::from) else {
            continue;
        };
        let Some(range) = index.row_range(row) else {
            continue; // Edits are only made on indexed rows.
        };
        sink.copy(&text[pos..range.start], cancel, progress)?;
        let raw = &text[range.clone()];
        let broken = broken_kind(rows, row);
        sink.text(patch.line())?;
        sink.text(tail(raw, broken))?;
        progress.add(raw.len() as u64);
        sink.stats.rows_changed += 1;
        sink.stats.cells_changed += patch.cells().count() as u64;
        sink.stats.broken_rewritten += u64::from(broken.is_some());
        pos = range.end;
    }
    sink.copy(&text[pos..], cancel, progress)
}

/// Rows in their new order (rows were added or deleted).
fn write_reordered<W: Write>(
    rows: &Rows<'_>,
    sink: &mut Sink<'_, W>,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<(), Error> {
    let text = rows.text();
    let index = rows.index();
    let edits = rows.edits();
    let n = rows.row_count();
    let eol = line_end(rows);
    // The header and anything before the first data row, as it is; a header with an
    // unclosed quote and no rows after it is written from its cells when rows are added
    // (it would take them).
    let head = index.row_range(0).map_or(text.len(), |r| r.start);
    let open_header = index.has_header()
        && index.row_count() == 0
        && n > 0
        && index
            .broken()
            .first()
            .is_some_and(|b| b.record == 0 && b.kind == BrokenKind::UnterminatedQuote);
    let mut ended = if open_header {
        let mut record = Record::default();
        FieldParser::new(rows.delimiter()).parse(&text[..head], &mut record);
        sink.text(&encode_fields(record.iter(), rows.delimiter()))?;
        sink.stats.broken_rewritten += 1;
        false
    } else if index.has_header() && index.header_range().is_none() && n > 0 {
        // Read with a header but the file has none (it was empty): an empty header line,
        // so the rows added stay data rows.
        sink.copy(&text[..head], cancel, progress)?;
        sink.text(&crate::edit::empty_line(1, rows.delimiter()))?;
        false
    } else {
        sink.copy(&text[..head], cancel, progress)?;
        head == 0 || ends_with_break(&text[..head])
    };
    let file_ended = text.is_empty() || ends_with_break(text);
    let unterminated = |row: u64, at: u64| {
        broken_kind(rows, row) == Some(BrokenKind::UnterminatedQuote) && at + 1 < n
    };
    let mut at = 0u64;
    let (mut parser, mut record) = (FieldParser::new(rows.delimiter()), Record::default());
    while at < n {
        cancel.check()?;
        let Some(id) = rows.id(at) else { break };
        if !ended {
            sink.text(eol)?;
        }
        let patch = edits.patch(id);
        match id.file_row().map(u64::from) {
            Some(first) if patch.is_none() && !unterminated(first, at) => {
                // A run of file rows still next to each other, none changed.
                let mut last = first;
                let mut next = at + 1;
                while next < n
                    && rows.id(next) == Some(RowId::file(last as u32 + 1))
                    && edits.patch(RowId::file(last as u32 + 1)).is_none()
                    && !unterminated(last + 1, next)
                {
                    last += 1;
                    next += 1;
                }
                let start = index.row_range(first).map_or(0, |r| r.start);
                let end = index.row_range(last).map_or(start, |r| r.end);
                sink.copy(&text[start..end], cancel, progress)?;
                ended = ends_with_break(&text[start..end]);
                at = next;
                continue;
            }
            Some(row) => {
                let raw = rows.file_original(row);
                let broken = broken_kind(rows, row);
                match patch {
                    Some(p) => {
                        sink.text(p.line())?;
                        sink.stats.rows_changed += 1;
                        sink.stats.cells_changed += p.cells().count() as u64;
                    }
                    None => {
                        // An unclosed quote, no longer last: its cells as one record.
                        parser.parse(raw, &mut record);
                        sink.text(&encode_fields(record.iter(), rows.delimiter()))?;
                    }
                }
                let end = if unterminated(row, at) {
                    &[][..]
                } else {
                    tail(raw, broken)
                };
                sink.text(end)?;
                ended = !end.is_empty();
                progress.add(raw.len() as u64);
                sink.stats.broken_rewritten += u64::from(broken.is_some());
            }
            None => {
                match patch {
                    Some(p) => {
                        sink.text(p.line())?;
                        sink.stats.cells_changed += p.cells().count() as u64;
                    }
                    None => sink.text(edits.added_line(id).unwrap_or(&[]))?,
                }
                ended = false;
            }
        }
        at += 1;
    }
    if !ended && file_ended && n > 0 {
        sink.text(eol)?;
    }
    Ok(())
}

/// How data row `row` of the file is broken, if it is.
fn broken_kind(rows: &Rows<'_>, row: u64) -> Option<BrokenKind> {
    let index = rows.index();
    let record = row + u64::from(index.has_header());
    let broken = index.broken();
    broken
        .binary_search_by_key(&record, |b| b.record)
        .ok()
        .map(|i| broken[i].kind)
}

/// The line ends (and blank lines) at the end of a mapped record; none for an unclosed
/// quote, whose line ends are inside its last field.
fn tail(raw: &[u8], broken: Option<BrokenKind>) -> &[u8] {
    if broken == Some(BrokenKind::UnterminatedQuote) {
        return &[];
    }
    let content = raw.len()
        - raw
            .iter()
            .rev()
            .take_while(|&&b| matches!(b, b'\r' | b'\n'))
            .count();
    &raw[content..]
}

fn ends_with_break(text: &[u8]) -> bool {
    matches!(text.last(), Some(b'\r' | b'\n'))
}

/// The file's line end, from its first record (CRLF when it has none, as RFC 4180).
fn line_end(rows: &Rows<'_>) -> &'static [u8] {
    let index = rows.index();
    let first = index.header_range().or_else(|| index.row_range(0));
    let raw = first.and_then(|r| rows.text().get(r)).unwrap_or(&[]);
    let end = tail(raw, None);
    match end {
        [b'\r', b'\n', ..] => b"\r\n",
        [b'\n', ..] => b"\n",
        [b'\r', ..] => b"\r",
        _ => b"\r\n",
    }
}

fn write_error(source: io::Error) -> Error {
    Error::Write {
        place: "the file".to_owned(),
        source,
    }
}

/// Encodes UTF-8 text into the target encoding as it is written.
struct Sink<'w, W: Write> {
    out: &'w mut W,
    encoding: TextEncoding,
    stats: SaveStats,
    scratch: Vec<u8>,
}

impl<W: Write> Sink<'_, W> {
    fn raw(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.out.write_all(bytes).map_err(write_error)?;
        self.stats.bytes += bytes.len() as u64;
        Ok(())
    }

    /// Copies a run of mapped text in steps, checking `cancel` between them. Steps end on
    /// character boundaries.
    fn copy(
        &mut self,
        mut run: &[u8],
        cancel: &CancelToken,
        progress: &Progress,
    ) -> Result<(), Error> {
        while !run.is_empty() {
            cancel.check()?;
            let step = run.len().min(COPY_STEP);
            let mut end = step;
            // Never split a character: step back at most 3 bytes (a UTF-8 character has at
            // most 3 continuation bytes). Invalid text with no boundary is cut where it is.
            while end < run.len() && run[end] & 0xC0 == 0x80 && step - end < 3 {
                end -= 1;
            }
            if end < run.len() && run[end] & 0xC0 == 0x80 {
                end = step;
            }
            self.text(&run[..end])?;
            progress.add(end as u64);
            run = &run[end..];
        }
        Ok(())
    }

    /// Writes UTF-8 text (whole characters) in the target encoding.
    fn text(&mut self, utf8: &[u8]) -> Result<(), Error> {
        if self.encoding == TextEncoding::Utf8 {
            return self.raw(utf8);
        }
        // The mapped text of a converted file and typed values are valid UTF-8; anything
        // else is read as the app shows it.
        let text = String::from_utf8_lossy(utf8);
        let mut scratch = std::mem::take(&mut self.scratch);
        scratch.clear();
        match self.encoding {
            TextEncoding::Utf8 => scratch.extend_from_slice(utf8),
            TextEncoding::Utf16Le => text
                .encode_utf16()
                .for_each(|u| scratch.extend_from_slice(&u.to_le_bytes())),
            TextEncoding::Utf16Be => text
                .encode_utf16()
                .for_each(|u| scratch.extend_from_slice(&u.to_be_bytes())),
            TextEncoding::Windows1252 => {
                let (bytes, _, had_errors) = encoding_rs::WINDOWS_1252.encode(&text);
                if had_errors {
                    self.scratch = scratch;
                    return Err(Error::Unencodable {
                        cells: 1,
                        encoding: self.encoding.name(),
                        first: (0, 0),
                    });
                }
                scratch.extend_from_slice(&bytes);
            }
        }
        let result = self.raw(&scratch);
        self.scratch = scratch;
        result
    }
}
