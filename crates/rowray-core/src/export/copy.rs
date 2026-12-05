//! Copying a selection as text (step 10): TSV, CSV, JSON or Markdown, with or without the
//! column names.
//!
//! The selection is the same list of [`CellBlock`]s the totals use. It is written as one
//! table: the rows with at least one selected cell, in display order, × the columns with at
//! least one selected cell, in display order. A cell of that table that isn't selected (a
//! Cmd/Ctrl-click selection that isn't a rectangle) is written empty (JSON: left out of the
//! object, or `null` in an array). Values are written as stored; bytes that aren't UTF-8
//! become `�` and are counted.

use crate::error::Error;
use crate::job::{CancelToken, Progress};
use crate::record::{FieldParser, Record};
use crate::stats::{CellBlock, Segment, segments};
use crate::{CsvSource, RowIndex};

/// Most text a copy puts on the clipboard (50 MB); larger selections are exported to a file.
pub const COPY_LIMIT: usize = 50 * 1024 * 1024;
/// Rows between checks for cancel (and progress updates).
const CHECK_ROWS: u64 = 4096;

/// A text format for copied cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum CopyFormat {
    /// Tab-separated: pastes into Excel, Numbers and Google Sheets as cells.
    #[default]
    Tsv,
    /// Comma-separated (RFC 4180 quoting).
    Csv,
    /// An array of objects (with headers) or of arrays (without).
    Json,
    /// A pipe table: pastes into Jira, GitHub and Confluence.
    Markdown,
}

impl CopyFormat {
    /// Every format, in menu order.
    pub const ALL: [CopyFormat; 4] = [
        CopyFormat::Tsv,
        CopyFormat::Csv,
        CopyFormat::Json,
        CopyFormat::Markdown,
    ];

    /// Short name.
    pub fn name(self) -> &'static str {
        match self {
            CopyFormat::Tsv => "TSV",
            CopyFormat::Csv => "CSV",
            CopyFormat::Json => "JSON",
            CopyFormat::Markdown => "Markdown",
        }
    }
}

/// What to copy, and how.
#[derive(Debug, Clone, Copy)]
pub struct CopyOptions<'a> {
    /// Text format.
    pub format: CopyFormat,
    /// Start with the column names (Markdown without them gets an empty header row; JSON
    /// without them is an array of arrays).
    pub headers: bool,
    /// Field numbers in the order to write them (the grid's column order). Fields no block
    /// selects are left out.
    pub order: &'a [usize],
    /// Column names, by field number.
    pub names: &'a [String],
    /// Most bytes of text (see [`COPY_LIMIT`]).
    pub limit: usize,
}

/// Copied text and what it holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Copied {
    /// The text.
    pub text: String,
    /// Rows written (without the header row).
    pub rows: u64,
    /// Columns written.
    pub columns: usize,
    /// Selected cells written.
    pub cells: u64,
    /// Selected fields that broken rows lack (written empty, or `null` in JSON).
    pub missing: u64,
    /// Cells with bytes that aren't UTF-8 (written with `�`).
    pub not_utf8: u64,
}

/// One cell of the table.
#[derive(Debug, Clone, Copy)]
enum Slot<'a> {
    /// Not selected.
    Off,
    /// Selected, but the row has no such field.
    Missing,
    /// Selected: the value as stored.
    Value(&'a [u8]),
}

/// Writes the selected cells as text. `view`: the sort and filter view the blocks' rows are
/// positions in.
///
/// # Errors
/// [`Error::Cancelled`] when `cancel` is set; [`Error::CopyTooLarge`] past `opts.limit`.
pub fn copy_text(
    source: &CsvSource,
    index: &RowIndex,
    view: Option<&[u32]>,
    blocks: &[CellBlock],
    opts: &CopyOptions<'_>,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<Copied, Error> {
    let shown = view.map_or(index.row_count(), |v| v.len() as u64);
    let segs = segments(blocks, shown);
    let columns = output_columns(&segs, opts.order);
    let mut out = Copied {
        columns: columns.len(),
        ..Copied::default()
    };
    if columns.is_empty() {
        return Ok(out);
    }
    progress.reset(segs.iter().map(|s| s.rows.end - s.rows.start).sum());
    let names: Vec<String> = columns
        .iter()
        .map(|&f| opts.names.get(f).cloned().unwrap_or_default())
        .collect();
    let mut w = Writer::new(opts.format, opts.headers, &names, &columns);
    let single = opts.format == CopyFormat::Tsv
        && !opts.headers
        && columns.len() == 1
        && segs.iter().map(|s| s.rows.end - s.rows.start).sum::<u64>() == 1;
    let mut parser = FieldParser::new(source.dialect().delimiter);
    let mut record = Record::default();
    let too_large = || Error::CopyTooLarge {
        limit_mb: (opts.limit / (1024 * 1024)) as u64,
    };
    for seg in &segs {
        let selected: Vec<bool> = columns
            .iter()
            .map(|f| seg.fields.binary_search(f).is_ok())
            .collect();
        for pos in seg.rows.clone() {
            if (pos - seg.rows.start) % CHECK_ROWS == 0 {
                cancel.check()?;
                progress.add(CHECK_ROWS.min(seg.rows.end - pos));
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
            let mut slots: Vec<Slot<'_>> = Vec::with_capacity(columns.len());
            for (k, &f) in columns.iter().enumerate() {
                slots.push(if !selected[k] {
                    Slot::Off
                } else if let Some(v) = record.get(f) {
                    out.cells += 1;
                    Slot::Value(v)
                } else {
                    out.missing += 1;
                    Slot::Missing
                });
            }
            if single {
                if let Some(Slot::Value(v)) = slots.first() {
                    let (text, bad) = utf8(v);
                    out.not_utf8 += u64::from(bad);
                    w.text.push_str(&text);
                }
            } else {
                w.row(&slots, &mut out.not_utf8);
            }
            out.rows += 1;
            if w.text.len() > opts.limit {
                return Err(too_large());
            }
        }
    }
    w.finish();
    if w.text.len() > opts.limit {
        return Err(too_large());
    }
    out.text = w.text;
    Ok(out)
}

/// Fields any segment selects, in `order` (fields missing from `order` go last).
fn output_columns(segs: &[Segment], order: &[usize]) -> Vec<usize> {
    let mut used: Vec<usize> = segs.iter().flat_map(|s| s.fields.iter().copied()).collect();
    used.sort_unstable();
    used.dedup();
    let mut cols: Vec<usize> = order
        .iter()
        .copied()
        .filter(|f| used.binary_search(f).is_ok())
        .collect();
    cols.dedup();
    for f in used {
        if !cols.contains(&f) {
            cols.push(f);
        }
    }
    cols
}

/// `bytes` as text, and whether any byte wasn't UTF-8.
fn utf8(bytes: &[u8]) -> (std::borrow::Cow<'_, str>, bool) {
    match std::str::from_utf8(bytes) {
        Ok(s) => (s.into(), false),
        Err(_) => (String::from_utf8_lossy(bytes), true),
    }
}

/// Builds the text row by row.
struct Writer {
    format: CopyFormat,
    headers: bool,
    /// JSON keys (unique, never empty).
    keys: Vec<String>,
    text: String,
    rows: u64,
}

impl Writer {
    fn new(format: CopyFormat, headers: bool, names: &[String], fields: &[usize]) -> Self {
        let mut w = Writer {
            format,
            headers,
            keys: json_keys(names, fields),
            text: String::new(),
            rows: 0,
        };
        match format {
            CopyFormat::Tsv | CopyFormat::Csv if headers => {
                let sep = if format == CopyFormat::Tsv { '\t' } else { ',' };
                for (k, name) in names.iter().enumerate() {
                    if k > 0 {
                        w.text.push(sep);
                    }
                    push_delimited(&mut w.text, name, sep);
                }
                w.rows = 1;
            }
            CopyFormat::Markdown => {
                w.text.push('|');
                for name in names {
                    w.text.push(' ');
                    if headers {
                        push_markdown(&mut w.text, name);
                    }
                    w.text.push_str(" |");
                }
                w.text.push_str("\n|");
                for _ in names {
                    w.text.push_str(" --- |");
                }
                w.rows = 1;
            }
            CopyFormat::Json => w.text.push('['),
            _ => {}
        }
        w
    }

    fn row<'a>(&mut self, slots: &[Slot<'a>], not_utf8: &mut u64) {
        let mut cell = |s: &Slot<'a>| -> Option<std::borrow::Cow<'a, str>> {
            match *s {
                Slot::Value(v) => {
                    let (t, bad) = utf8(v);
                    *not_utf8 += u64::from(bad);
                    Some(t)
                }
                _ => None,
            }
        };
        match self.format {
            CopyFormat::Tsv | CopyFormat::Csv => {
                let sep = if self.format == CopyFormat::Tsv {
                    '\t'
                } else {
                    ','
                };
                if self.rows > 0 {
                    self.text.push('\n');
                }
                for (k, s) in slots.iter().enumerate() {
                    if k > 0 {
                        self.text.push(sep);
                    }
                    if let Some(v) = cell(s) {
                        push_delimited(&mut self.text, &v, sep);
                    }
                }
            }
            CopyFormat::Markdown => {
                self.text.push_str("\n|");
                for s in slots {
                    self.text.push(' ');
                    if let Some(v) = cell(s) {
                        push_markdown(&mut self.text, &v);
                    }
                    self.text.push_str(" |");
                }
            }
            CopyFormat::Json => {
                self.text
                    .push_str(if self.rows == 0 { "\n  " } else { ",\n  " });
                if self.headers {
                    self.text.push('{');
                    let mut first = true;
                    for (k, s) in slots.iter().enumerate() {
                        if matches!(s, Slot::Off) {
                            continue;
                        }
                        if !first {
                            self.text.push_str(", ");
                        }
                        first = false;
                        push_json(&mut self.text, &self.keys[k]);
                        self.text.push_str(": ");
                        match cell(s) {
                            Some(v) => push_json(&mut self.text, &v),
                            None => self.text.push_str("null"),
                        }
                    }
                    self.text.push('}');
                } else {
                    self.text.push('[');
                    for (k, s) in slots.iter().enumerate() {
                        if k > 0 {
                            self.text.push_str(", ");
                        }
                        match cell(s) {
                            Some(v) => push_json(&mut self.text, &v),
                            None => self.text.push_str("null"),
                        }
                    }
                    self.text.push(']');
                }
            }
        }
        self.rows += 1;
    }

    fn finish(&mut self) {
        if self.format == CopyFormat::Json {
            self.text.push_str(if self.rows == 0 { "]" } else { "\n]" });
        }
    }
}

/// JSON keys for `names`: an empty name becomes `column N` (N = field number + 1), and a
/// repeated one gets ` (2)`, ` (3)`… so no key is lost.
fn json_keys(names: &[String], fields: &[usize]) -> Vec<String> {
    let mut keys: Vec<String> = Vec::with_capacity(names.len());
    for (name, &f) in names.iter().zip(fields) {
        let base = if name.is_empty() {
            format!("column {}", f + 1)
        } else {
            name.clone()
        };
        let mut key = base.clone();
        let mut n = 2;
        while keys.contains(&key) {
            key = format!("{base} ({n})");
            n += 1;
        }
        keys.push(key);
    }
    keys
}

/// A TSV or CSV field: quoted (`"` doubled) when it holds the separator, a quote or a line
/// break, as Excel and RFC 4180 expect.
fn push_delimited(out: &mut String, v: &str, sep: char) {
    if v.contains([sep, '"', '\n', '\r']) {
        out.push('"');
        out.push_str(&v.replace('"', "\"\""));
        out.push('"');
    } else {
        out.push_str(v);
    }
}

/// A Markdown table cell: `|` escaped, line breaks as `<br>`.
fn push_markdown(out: &mut String, v: &str) {
    let mut chars = v.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '|' => out.push_str("\\|"),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push_str("<br>");
            }
            '\n' => out.push_str("<br>"),
            c => out.push(c),
        }
    }
}

/// A JSON string.
fn push_json(out: &mut String, v: &str) {
    out.push('"');
    for c in v.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_and_escaping() {
        let mut s = String::new();
        push_delimited(&mut s, "a\tb", '\t');
        push_delimited(&mut s, "say \"hi\"", ',');
        push_delimited(&mut s, "a,b", '\t');
        assert_eq!(s, "\"a\tb\"\"say \"\"hi\"\"\"a,b");
        let mut m = String::new();
        push_markdown(&mut m, "a|b\r\nc\nd");
        assert_eq!(m, "a\\|b<br>c<br>d");
        let mut j = String::new();
        push_json(&mut j, "q\"\\\n\u{1}é");
        assert_eq!(j, "\"q\\\"\\\\\\n\\u0001é\"");
    }

    #[test]
    fn json_keys_are_unique_and_named() {
        let names = ["id", "", "id", "id"].map(String::from);
        assert_eq!(
            json_keys(&names, &[0, 4, 2, 3]),
            ["id", "column 5", "id (2)", "id (3)"]
        );
    }
}
