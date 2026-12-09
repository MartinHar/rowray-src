//! Writing a file's rows with their edits in the file's own encoding (step 20).
//!
//! The text between edited records is copied as it is (encoded back for a converted file);
//! an edited record is its re-encoded line plus the original record's own line end, so a
//! diff of the saved file shows only the edited lines.

use std::io::{self, Write};

use crate::edit::Rows;
use crate::encoding::TextEncoding;
use crate::error::Error;
use crate::index::BrokenKind;
use crate::job::{CancelToken, Progress};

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
    for (row, patch) in rows.edits().rows() {
        for (field, value) in patch.cells() {
            if !fits_windows_1252(value) {
                cells += 1;
                first.get_or_insert((u64::from(row), field));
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
    let text = rows.text();
    let index = rows.index();
    progress.reset(text.len() as u64);
    let mut sink = Sink {
        out,
        encoding: format.encoding,
        stats: SaveStats::default(),
        scratch: Vec::new(),
    };
    if format.bom {
        sink.raw(format.encoding.bom())?;
    }
    let header = u64::from(index.has_header());
    let mut pos = 0usize;
    for (row, patch) in rows.edits().rows() {
        let Some(range) = index.row_range(u64::from(row)) else {
            continue; // Edits are only made on indexed rows.
        };
        sink.copy(&text[pos..range.start], cancel, progress)?;
        let raw = &text[range.clone()];
        let unterminated = index
            .broken()
            .binary_search_by_key(&(u64::from(row) + header), |b| b.record)
            .is_ok_and(|i| index.broken()[i].kind == BrokenKind::UnterminatedQuote);
        let content = if unterminated {
            raw.len()
        } else {
            raw.len()
                - raw
                    .iter()
                    .rev()
                    .take_while(|&&b| matches!(b, b'\r' | b'\n'))
                    .count()
        };
        sink.text(patch.line())?;
        sink.text(&raw[content..])?;
        progress.add(raw.len() as u64);
        sink.stats.rows_changed += 1;
        sink.stats.cells_changed += patch.cells().count() as u64;
        pos = range.end;
    }
    sink.copy(&text[pos..], cancel, progress)?;
    sink.out.flush().map_err(write_error)?;
    Ok(sink.stats)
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
