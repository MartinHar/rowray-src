//! Exporting the rows shown to a new CSV file (step 10): filter and sort applied, every
//! column as it is or chosen columns in a chosen order. Values are written as stored, with
//! the least quoting RFC 4180 needs, so the file reads back to the same values. The source
//! file is never written: a target that is a file Rowray has open is refused, and the
//! export goes to a temporary file next to the target that is renamed when complete.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::dialect::LineEnding;
use crate::error::Error;
use crate::job::{CancelToken, Progress};
use crate::record::{FieldParser, Record};
use crate::{CsvSource, RowIndex};

/// Rows between checks for cancel (and progress updates).
const CHECK_ROWS: u64 = 16_384;

/// How to export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportOptions {
    /// Field numbers to write, in order; `None` writes every field of each row as it is
    /// (also the extra fields of broken rows).
    pub fields: Option<Vec<usize>>,
    /// Put `'` before values that start with `=`, `+`, `-` or `@` (not before numbers), so a
    /// spreadsheet doesn't run them as formulas.
    pub protect_formulas: bool,
    /// Field delimiter of the new file.
    pub delimiter: u8,
    /// Line ending of the new file.
    pub line_ending: LineEnding,
    /// Start the file with a UTF-8 byte order mark.
    pub bom: bool,
}

impl ExportOptions {
    /// Every column, comma-separated, with the source's line ending and byte order mark.
    pub fn like(source: &CsvSource) -> Self {
        ExportOptions {
            fields: None,
            protect_formulas: false,
            delimiter: b',',
            line_ending: source.dialect().line_ending.unwrap_or(LineEnding::Lf),
            bom: source.has_bom(),
        }
    }
}

/// What an export wrote.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExportStats {
    /// Data rows written (without the header row).
    pub rows: u64,
    /// Values that got a `'` in front (formula protection).
    pub protected: u64,
    /// Rows that lacked a chosen field (written empty).
    pub short_rows: u64,
}

/// `true` for a value a spreadsheet could run as a formula: it starts with `=`, `+`, `-` or
/// `@` (also after spaces), or with a tab or carriage return (OWASP), and isn't a plain
/// number (`-5`, `+1.5`, `-2e3` are left alone).
pub fn needs_formula_guard(v: &[u8]) -> bool {
    let after_spaces = v.iter().find(|&&b| b != b' ');
    let risky = matches!(v.first(), Some(b'\t' | b'\r'))
        || matches!(after_spaces, Some(b'=' | b'+' | b'-' | b'@'));
    risky && !plain_number(v)
}

/// `[+-]digits[.digits][e[+-]digits]` (at least one digit before the exponent).
fn plain_number(v: &[u8]) -> bool {
    let mut i = usize::from(matches!(v.first(), Some(b'+' | b'-')));
    let digits = |i: &mut usize| {
        let start = *i;
        while v.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
        }
        *i - start
    };
    let mut n = digits(&mut i);
    if v.get(i) == Some(&b'.') {
        i += 1;
        n += digits(&mut i);
    }
    if n == 0 {
        return false;
    }
    if matches!(v.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(v.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        if digits(&mut i) == 0 {
            return false;
        }
    }
    i == v.len()
}

/// Writes the header row (if the file has one) and the rows shown (`view`, else every data
/// row) as CSV to `out`.
///
/// # Errors
/// [`Error::Cancelled`] when `cancel` is set; [`Error::Write`] if `out` fails.
pub fn write_csv<W: Write>(
    source: &CsvSource,
    index: &RowIndex,
    view: Option<&[u32]>,
    opts: &ExportOptions,
    out: &mut W,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<ExportStats, Error> {
    let io = |source: io::Error| Error::Write {
        place: "the export".to_owned(),
        source,
    };
    let shown = view.map_or(index.row_count(), |v| v.len() as u64);
    progress.reset(shown);
    let mut parser = FieldParser::new(source.dialect().delimiter);
    let mut record = Record::default();
    let mut line = Vec::new();
    let mut stats = ExportStats::default();
    if opts.bom {
        out.write_all(b"\xEF\xBB\xBF").map_err(io)?;
    }
    if let Some(range) = index.header_range() {
        parser.parse(source.bytes().get(range).unwrap_or(&[]), &mut record);
        // A spreadsheet reads the header row as cells too, so it is protected the same way.
        let mut header = ExportStats::default();
        encode(&record, opts, &mut line, &mut header);
        stats.protected += header.protected;
        out.write_all(&line).map_err(io)?;
    }
    for pos in 0..shown {
        if pos % CHECK_ROWS == 0 {
            cancel.check()?;
            progress.add(CHECK_ROWS.min(shown - pos));
        }
        let row = match view {
            Some(v) => usize::try_from(pos)
                .ok()
                .and_then(|i| v.get(i))
                .map_or(u64::MAX, |&r| u64::from(r)),
            None => pos,
        };
        let raw = index
            .row_range(row)
            .and_then(|r| source.bytes().get(r))
            .unwrap_or(&[]);
        parser.parse(raw, &mut record);
        encode(&record, opts, &mut line, &mut stats);
        out.write_all(&line).map_err(io)?;
        stats.rows += 1;
    }
    out.flush().map_err(io)?;
    Ok(stats)
}

/// Appends `v` as one CSV field (quoted only when needed, `"` doubled). With `protect`, a
/// value a spreadsheet could run as a formula gets `'` in front; returns `true` then. `lone`:
/// the field is the line's only one (an empty one is quoted, or the line would read as an
/// empty line, which CSV readers skip).
#[inline]
pub(crate) fn push_field(
    line: &mut Vec<u8>,
    v: &[u8],
    delimiter: u8,
    protect: bool,
    lone: bool,
) -> bool {
    let guard = protect && needs_formula_guard(v);
    let quote = v.iter().any(|&b| matches!(b, b'"' | b'\r' | b'\n'))
        || v.contains(&delimiter)
        || (lone && v.is_empty() && !guard);
    if quote {
        line.push(b'"');
    }
    if guard {
        line.push(b'\'');
    }
    if memchr::memchr(b'"', v).is_none() {
        line.extend_from_slice(v);
    } else {
        for &b in v {
            if b == b'"' {
                line.push(b'"');
            }
            line.push(b);
        }
    }
    if quote {
        line.push(b'"');
    }
    guard
}

/// The bytes that end a line.
pub(crate) fn line_end(ending: LineEnding) -> &'static [u8] {
    match ending {
        LineEnding::Lf => b"\n",
        LineEnding::CrLf => b"\r\n",
        LineEnding::Cr => b"\r",
    }
}

/// One record as a CSV line (with its line ending) in `line`.
fn encode(record: &Record, opts: &ExportOptions, line: &mut Vec<u8>, stats: &mut ExportStats) {
    line.clear();
    let mut short = false;
    let mut put = |line: &mut Vec<u8>, k: usize, v: &[u8], count: usize| {
        if k > 0 {
            line.push(opts.delimiter);
        }
        if push_field(line, v, opts.delimiter, opts.protect_formulas, count == 1) {
            stats.protected += 1;
        }
    };
    match &opts.fields {
        None => {
            let n = record.len();
            for (k, v) in record.iter().enumerate() {
                put(line, k, v, n);
            }
        }
        Some(fields) => {
            for (k, &f) in fields.iter().enumerate() {
                let v = record.get(f).unwrap_or_else(|| {
                    short = true;
                    &[]
                });
                put(line, k, v, fields.len());
            }
        }
    }
    if short {
        stats.short_rows += 1;
    }
    line.extend_from_slice(line_end(opts.line_ending));
}

/// Exports to `target` (see [`write_csv`]). Refuses a target that is one of `open` (the
/// files Rowray has open, the source first). Writes a temporary file in the same folder and
/// renames it over `target` only when complete, so a failed or stopped export leaves
/// nothing half-written.
///
/// # Errors
/// [`Error::ExportOverSource`], [`Error::Write`], [`Error::Cancelled`].
#[allow(clippy::too_many_arguments)]
pub fn export_to_file(
    target: &Path,
    open: &[&Path],
    source: &CsvSource,
    index: &RowIndex,
    view: Option<&[u32]>,
    opts: &ExportOptions,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<ExportStats, Error> {
    write_new_file(target, open, |w| {
        write_csv(source, index, view, opts, w, cancel, progress)
    })
}

/// Writes a new file at `target` with `write`. Refuses a target that is one of `open` (the
/// files Rowray has open). Writes a temporary file in the same folder and renames it over
/// `target` only when `write` succeeded, so a failed or stopped write leaves nothing
/// half-written. An [`Error::Write`] from `write` names `target`.
///
/// # Errors
/// [`Error::ExportOverSource`], [`Error::Write`], or `write`'s error.
pub fn write_new_file<T>(
    target: &Path,
    open: &[&Path],
    write: impl FnOnce(&mut BufWriter<File>) -> Result<T, Error>,
) -> Result<T, Error> {
    if open.iter().any(|p| same_file(p, target)) {
        return Err(Error::ExportOverSource {
            path: target.to_path_buf(),
        });
    }
    let place = || target.display().to_string();
    let io = |source: io::Error| Error::Write {
        place: place(),
        source,
    };
    let name = target
        .file_name()
        .ok_or_else(|| io(io::Error::new(io::ErrorKind::InvalidInput, "no file name")))?;
    let (part, file) = create_part(target, name).map_err(io)?;
    let mut w = BufWriter::with_capacity(1 << 20, file);
    let result = write(&mut w).and_then(|out| finish(w, &part, target).map_err(io).map(|()| out));
    result.map_err(|e| {
        let _ = fs::remove_file(&part);
        match e {
            Error::Write { source, .. } => io(source),
            e => e,
        }
    })
}

/// Creates a new temporary file next to `target`: `create_new` (never an existing file, nor
/// a link someone put there), with a fresh name on each try.
pub(crate) fn create_part(target: &Path, name: &std::ffi::OsStr) -> io::Result<(PathBuf, File)> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let mut last = io::Error::from(io::ErrorKind::AlreadyExists);
    for attempt in 0..16u32 {
        let part = target.with_file_name(format!(
            ".{}.rowray-{}-{stamp:08x}-{attempt}.part",
            name.to_string_lossy(),
            std::process::id(),
        ));
        match OpenOptions::new().write(true).create_new(true).open(&part) {
            Ok(file) => return Ok((part, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// Flushes and syncs the temporary file, then puts it in place.
fn finish(w: BufWriter<File>, part: &Path, target: &Path) -> io::Result<()> {
    let file = w.into_inner().map_err(io::IntoInnerError::into_error)?;
    file.sync_all()?;
    drop(file);
    fs::rename(part, target)
}

/// `a` and `b` are the same file (after links, `..` and case on case-blind disks).
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(x), Ok(y)) = (fs::metadata(a), fs::metadata(b)) {
            return x.dev() == y.dev() && x.ino() == y.ino();
        }
    }
    match (full(a), full(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

/// `p` resolved, also when it doesn't exist yet (its folder resolved, its name added).
fn full(p: &Path) -> Option<PathBuf> {
    fs::canonicalize(p).ok().or_else(|| {
        let parent = p.parent().filter(|d| !d.as_os_str().is_empty())?;
        Some(fs::canonicalize(parent).ok()?.join(p.file_name()?))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formula_guard_leaves_numbers_alone() {
        for v in [
            "=SUM(A1)", "+cmd", "-x", "@here", "-", "+", "-1-2", "=1", "--5", "-.e3",
        ] {
            assert!(needs_formula_guard(v.as_bytes()), "{v}");
        }
        for v in [
            "-5", "+5", "-1.50", "+.5", "-5.", "-2e3", "-2E-3", "5", "a=b", "",
        ] {
            assert!(!needs_formula_guard(v.as_bytes()), "{v}");
        }
    }

    #[test]
    fn encode_quotes_only_when_needed() {
        let mut parser = FieldParser::new(b',');
        let mut r = Record::default();
        parser.parse(b"a,\"b,c\",\"q\"\"x\",\"l\nm\",=1+1,-3\n", &mut r);
        let mut opts = ExportOptions {
            fields: None,
            protect_formulas: true,
            delimiter: b',',
            line_ending: LineEnding::CrLf,
            bom: false,
        };
        let (mut line, mut stats) = (Vec::new(), ExportStats::default());
        encode(&r, &opts, &mut line, &mut stats);
        assert_eq!(line, b"a,\"b,c\",\"q\"\"x\",\"l\nm\",'=1+1,-3\r\n");
        assert_eq!(stats.protected, 1);
        opts.fields = Some(vec![5, 0, 9]);
        encode(&r, &opts, &mut line, &mut stats);
        assert_eq!(line, b"-3,a,\r\n");
        assert_eq!(stats.short_rows, 1);
        // One empty field is quoted, or the line would be skipped as empty.
        parser.parse(b"\n", &mut r);
        opts.fields = Some(vec![0]);
        encode(&r, &opts, &mut line, &mut stats);
        assert_eq!(line, b"\"\"\r\n");
    }
}
