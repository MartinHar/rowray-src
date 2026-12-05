//! `variants/`: small files for delimiter, encoding, header and broken-row detection, plus
//! the number-rules table. Every file is described in `variants_manifest.json`.

use crate::csvw::{Dialect, push_fields, push_record};
use crate::manifest::{BrokenRecord, Variant, VariantsManifest, write_json};
use crate::numbers::number_cases;
use crate::rng::Rng;
use crate::row::{COLUMNS, Row, Style, fill};
use std::io;
use std::path::Path;

/// Data rows in most variants.
pub const ROWS: u64 = 200;
/// Size of the note in `long_cell.csv`.
pub const LONG_CELL_BYTES: usize = 10 << 20;
/// Columns in `wide.csv`.
pub const WIDE_COLUMNS: u64 = 2_000;

/// Output encodings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enc {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Windows1252,
}

impl Enc {
    fn name(self) -> &'static str {
        match self {
            Enc::Utf8 => "utf-8",
            Enc::Utf8Bom => "utf-8-bom",
            Enc::Utf16Le => "utf-16le",
            Enc::Utf16Be => "utf-16be",
            Enc::Windows1252 => "windows-1252",
        }
    }
}

/// Encodes UTF-8 text. UTF-16 files start with a BOM; Windows-1252 has none.
pub fn encode(text: &str, enc: Enc) -> io::Result<Vec<u8>> {
    Ok(match enc {
        Enc::Utf8 => text.as_bytes().to_vec(),
        Enc::Utf8Bom => [&[0xEF, 0xBB, 0xBF], text.as_bytes()].concat(),
        Enc::Utf16Le => [0xFF, 0xFE]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect(),
        Enc::Utf16Be => [0xFE, 0xFF]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_be_bytes))
            .collect(),
        Enc::Windows1252 => {
            let (bytes, _, lossy) = encoding_rs::WINDOWS_1252.encode(text);
            if lossy {
                return Err(io::Error::other("text not representable in Windows-1252"));
            }
            bytes.into_owned()
        }
    })
}

/// `n` transactions rows as UTF-8 text.
fn rows_text(seed: u64, n: u64, style: Style, d: Dialect, header: bool) -> String {
    let mut out = Vec::new();
    if header {
        push_record(&mut out, COLUMNS, d);
    }
    let mut row = Row::default();
    for i in 0..n {
        fill(&mut row, seed, i, style);
        push_record(&mut out, row.strs(), d);
    }
    // Every field is a valid `&str`, and the writer only adds ASCII bytes.
    String::from_utf8_lossy(&out).into_owned()
}

pub(crate) struct Spec {
    file: &'static str,
    description: &'static str,
    enc: Enc,
    d: Dialect,
    style: Style,
    header: bool,
    trailing_newline: bool,
}

pub(crate) const fn spec(
    file: &'static str,
    description: &'static str,
    enc: Enc,
    delim: u8,
) -> Spec {
    Spec {
        file,
        description,
        enc,
        d: Dialect {
            delimiter: delim,
            crlf: false,
        },
        style: Style {
            unicode: false,
            comma_decimal: false,
        },
        header: true,
        trailing_newline: true,
    }
}

fn specs() -> Vec<Spec> {
    let mut v = vec![
        spec(
            "comma_lf.csv",
            "Baseline: comma, LF, UTF-8, header",
            Enc::Utf8,
            b',',
        ),
        spec("semicolon.csv", "Semicolon delimiter", Enc::Utf8, b';'),
        spec("tab.tsv", "Tab delimiter", Enc::Utf8, b'\t'),
        spec("pipe.csv", "Pipe delimiter", Enc::Utf8, b'|'),
        spec(
            "crlf.csv",
            "CRLF line endings (LF inside quoted cells)",
            Enc::Utf8,
            b',',
        ),
        spec("utf8_bom.csv", "UTF-8 with BOM", Enc::Utf8Bom, b','),
        spec("utf16le.csv", "UTF-16 LE with BOM", Enc::Utf16Le, b','),
        spec("utf16be.csv", "UTF-16 BE with BOM", Enc::Utf16Be, b','),
        spec(
            "windows1252.csv",
            "Windows-1252, no BOM (é ü ñ €)",
            Enc::Windows1252,
            b',',
        ),
        spec(
            "unicode.csv",
            "Armenian, Cyrillic, CJK, Greek, Arabic, emoji",
            Enc::Utf8,
            b',',
        ),
        spec(
            "comma_decimal.csv",
            "Semicolon, comma decimals, 1.234,56",
            Enc::Utf8,
            b';',
        ),
        spec(
            "no_header.csv",
            "No header row: first line is data",
            Enc::Utf8,
            b',',
        ),
        spec(
            "no_trailing_newline.csv",
            "Last record has no line ending",
            Enc::Utf8,
            b',',
        ),
    ];
    v[4].d.crlf = true;
    v[9].style.unicode = true;
    v[10].style.comma_decimal = true;
    v[11].header = false;
    v[12].trailing_newline = false;
    v
}

pub(crate) fn variant(s: &Spec, rows: u64, columns: u64) -> Variant {
    Variant {
        file: s.file.to_owned(),
        description: s.description.to_owned(),
        encoding: s.enc.name().to_owned(),
        delimiter: Some((s.d.delimiter as char).to_string()),
        line_ending: Some(if s.d.crlf { "crlf" } else { "lf" }.to_owned()),
        has_header: s.header,
        rows,
        columns,
        decimal: if s.style.comma_decimal {
            "comma"
        } else {
            "dot"
        }
        .to_owned(),
        trailing_newline: s.trailing_newline,
        broken: Vec::new(),
        checks: None,
    }
}

/// Writes every variant and `variants_manifest.json` into `dir`.
pub fn generate(dir: &Path, seed: u64) -> io::Result<VariantsManifest> {
    std::fs::create_dir_all(dir)?;
    let mut files = Vec::new();
    for s in specs() {
        let mut text = rows_text(seed, ROWS, s.style, s.d, s.header);
        if !s.trailing_newline {
            text.truncate(text.len() - s.d.eol().len());
        }
        std::fs::write(dir.join(s.file), encode(&text, s.enc)?)?;
        files.push(variant(&s, ROWS, COLUMNS.len() as u64));
    }
    files.push(broken_rows(dir, seed)?);
    files.push(crate::health::health(dir, seed)?);
    files.push(wide(dir, seed)?);
    files.push(long_cell(dir, seed)?);
    files.push(numbers(dir)?);

    let base = spec("", "", Enc::Utf8, b',');
    let mut header_only = variant(&base, 0, COLUMNS.len() as u64);
    header_only.file = "header_only.csv".into();
    header_only.description = "Header row only, no data".into();
    let mut out = Vec::new();
    push_record(&mut out, COLUMNS, Dialect::COMMA);
    std::fs::write(dir.join(&header_only.file), out)?;
    files.push(header_only);

    std::fs::write(dir.join("empty.csv"), b"")?;
    files.push(special("empty.csv", "Zero bytes", "empty"));
    std::fs::write(dir.join("binary.csv"), binary(seed))?;
    files.push(special(
        "binary.csv",
        "Random bytes with NULs (not a CSV)",
        "binary",
    ));

    let m = VariantsManifest {
        seed,
        files,
        numbers: number_cases(),
    };
    write_json(&dir.join("variants_manifest.json"), &m)?;
    Ok(m)
}

fn special(file: &str, description: &str, encoding: &str) -> Variant {
    Variant {
        file: file.to_owned(),
        description: description.to_owned(),
        encoding: encoding.to_owned(),
        delimiter: None,
        line_ending: None,
        has_header: false,
        rows: 0,
        columns: 0,
        decimal: "dot".to_owned(),
        trailing_newline: false,
        broken: Vec::new(),
        checks: None,
    }
}

/// Records with too many / too few fields and a final unterminated quote.
fn broken_rows(dir: &Path, seed: u64) -> io::Result<Variant> {
    const ROWS_BROKEN: u64 = 100;
    let d = Dialect::COMMA;
    let mut out = Vec::new();
    push_record(&mut out, COLUMNS, d);
    let mut row = Row::default();
    let mut broken = Vec::new();
    let ncol = COLUMNS.len() as u64;
    for i in 0..ROWS_BROKEN {
        let line = out.iter().filter(|&&b| b == b'\n').count() as u64 + 1;
        fill(&mut row, seed, i, Style::default());
        let mut flag = |kind: &str, fields| {
            broken.push(BrokenRecord {
                record: i,
                line,
                kind: kind.to_owned(),
                fields,
            })
        };
        match i {
            10 | 60 => {
                let extra = if i == 10 { 1 } else { 2 };
                let fields = row.strs().chain(std::iter::repeat_n("EXTRA", extra));
                push_record(&mut out, fields, d);
                flag("too_many_fields", ncol + extra as u64);
            }
            25 => {
                push_record(&mut out, row.strs().take(17), d);
                flag("too_few_fields", 17);
            }
            i if i == ROWS_BROKEN - 1 => {
                push_fields(&mut out, row.strs().take(17), d.delimiter);
                out.extend_from_slice(b",\"unterminated note, runs to the end of the file\n");
                flag("unterminated_quote", 18);
            }
            _ => push_record(&mut out, row.strs(), d),
        }
    }
    std::fs::write(dir.join("broken_rows.csv"), out)?;
    let mut v = variant(
        &spec("broken_rows.csv", "", Enc::Utf8, b','),
        ROWS_BROKEN,
        ncol,
    );
    v.description = "Too many / too few fields; last record has an unterminated quote".into();
    v.trailing_newline = true;
    v.broken = broken;
    Ok(v)
}

fn wide(dir: &Path, seed: u64) -> io::Result<Variant> {
    const ROWS_WIDE: u64 = 100;
    let mut out = Vec::new();
    let header: Vec<String> = (1..=WIDE_COLUMNS).map(|c| format!("c{c:04}")).collect();
    push_record(&mut out, header.iter().map(String::as_str), Dialect::COMMA);
    let mut cells: Vec<String> = Vec::new();
    for i in 0..ROWS_WIDE {
        let mut r = Rng::new(seed, 2, i);
        cells.clear();
        cells.extend((0..WIDE_COLUMNS).map(|_| r.range(-99_999, 99_999).to_string()));
        push_record(&mut out, cells.iter().map(String::as_str), Dialect::COMMA);
    }
    std::fs::write(dir.join("wide.csv"), out)?;
    let mut v = variant(
        &spec("wide.csv", "", Enc::Utf8, b','),
        ROWS_WIDE,
        WIDE_COLUMNS,
    );
    v.description = format!("{WIDE_COLUMNS} columns of integers");
    Ok(v)
}

fn long_cell(dir: &Path, seed: u64) -> io::Result<Variant> {
    let mut out = Vec::new();
    push_record(&mut out, COLUMNS, Dialect::COMMA);
    let mut row = Row::default();
    let mut r = Rng::new(seed, 3, 0);
    for i in 0..3 {
        fill(&mut row, seed, i, Style::default());
        if i == 1 {
            let note = &mut row.fields[crate::row::col::NOTE];
            note.clear();
            while note.len() < LONG_CELL_BYTES {
                note.push_str(r.pick(crate::pools::WORDS));
                note.push(if r.chance(1, 50) { '\n' } else { ' ' });
            }
        }
        push_record(&mut out, row.strs(), Dialect::COMMA);
    }
    std::fs::write(dir.join("long_cell.csv"), out)?;
    let mut v = variant(
        &spec("long_cell.csv", "", Enc::Utf8, b','),
        3,
        COLUMNS.len() as u64,
    );
    v.description = "Second row's note is over 10 MiB, with line breaks".into();
    Ok(v)
}

fn numbers(dir: &Path) -> io::Result<Variant> {
    let mut out = Vec::new();
    push_record(&mut out, ["case", "value"], Dialect::COMMA);
    let cases = number_cases();
    for (n, c) in cases.iter().enumerate() {
        push_record(
            &mut out,
            [(n + 1).to_string().as_str(), &c.raw],
            Dialect::COMMA,
        );
    }
    std::fs::write(dir.join("numbers.csv"), out)?;
    let mut v = variant(
        &spec("numbers.csv", "", Enc::Utf8, b','),
        cases.len() as u64,
        2,
    );
    v.description = "Number rules table; expected readings in `numbers`".into();
    Ok(v)
}

fn binary(seed: u64) -> Vec<u8> {
    let mut r = Rng::new(seed, 4, 0);
    (0..4096)
        .map(|k| if k % 16 == 0 { 0 } else { r.next_u64() as u8 })
        .collect()
}
