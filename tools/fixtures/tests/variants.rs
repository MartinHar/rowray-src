//! Every variant is checked against its manifest entry by decoding it and parsing it with
//! the `csv` crate, and against the baseline file where the rows are the same.

mod common;

use common::*;
use gen_fixtures::manifest::{Variant, VariantsManifest, read_json};
use gen_fixtures::variants;
use std::path::Path;

fn decode(bytes: &[u8], encoding: &str) -> String {
    match encoding {
        "utf-8" => String::from_utf8(bytes.to_vec()).unwrap(),
        "utf-8-bom" => {
            assert_eq!(&bytes[..3], [0xEF, 0xBB, 0xBF]);
            String::from_utf8(bytes[3..].to_vec()).unwrap()
        }
        "utf-16le" | "utf-16be" => {
            let (enc, bom) = if encoding == "utf-16le" {
                (encoding_rs::UTF_16LE, [0xFF, 0xFE])
            } else {
                (encoding_rs::UTF_16BE, [0xFE, 0xFF])
            };
            assert_eq!(bytes[..2], bom);
            let (text, bad) = enc.decode_without_bom_handling(&bytes[2..]);
            assert!(!bad);
            text.into_owned()
        }
        "windows-1252" => {
            assert!(
                std::str::from_utf8(bytes).is_err(),
                "should not be valid UTF-8"
            );
            let (text, bad) = encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes);
            assert!(!bad);
            text.into_owned()
        }
        other => panic!("unexpected encoding {other}"),
    }
}

fn load(dir: &Path, v: &Variant) -> Vec<Vec<String>> {
    let bytes = std::fs::read(dir.join(&v.file)).unwrap();
    let text = decode(&bytes, &v.encoding);
    if let Some(le) = &v.line_ending {
        let crlf = text.matches("\r\n").count();
        if le == "crlf" {
            assert!(crlf > v.rows as usize, "{}", v.file);
        } else {
            assert_eq!(crlf, 0, "{}", v.file);
        }
    }
    assert_eq!(text.ends_with('\n'), v.trailing_newline, "{}", v.file);
    let delim = v.delimiter.as_ref().unwrap().as_bytes()[0];
    records(text.as_bytes(), delim)
}

#[test]
fn every_variant_matches_its_manifest() {
    let t = TempDir::new("variants");
    let dir = t.root();
    let m = variants::generate(dir, 42).unwrap();
    assert_eq!(
        m,
        read_json::<VariantsManifest>(&dir.join("variants_manifest.json")).unwrap()
    );
    let get = |f: &str| m.files.iter().find(|v| v.file == f).unwrap();
    let base = load(dir, get("comma_lf.csv"));

    for v in &m.files {
        let bytes = std::fs::read(dir.join(&v.file)).unwrap();
        match v.encoding.as_str() {
            "empty" => {
                assert!(bytes.is_empty());
                continue;
            }
            "binary" => {
                assert!(bytes.contains(&0));
                continue;
            }
            // Made to break the rules (invalid UTF-8, mixed line endings): own test.
            _ if v.checks.is_some() => continue,
            _ => {}
        }
        let recs = load(dir, v);
        let header = usize::from(v.has_header);
        assert_eq!(recs.len() as u64, v.rows + header as u64, "{}", v.file);
        let broken: Vec<u64> = v.broken.iter().map(|b| b.record).collect();
        for (k, r) in recs.iter().enumerate().skip(header) {
            if !broken.contains(&(k as u64 - header as u64)) {
                assert_eq!(r.len() as u64, v.columns, "{} record {k}", v.file);
            }
        }
        let same_rows = [
            "semicolon.csv",
            "tab.tsv",
            "pipe.csv",
            "crlf.csv",
            "utf8_bom.csv",
            "utf16le.csv",
            "utf16be.csv",
            "windows1252.csv",
            "no_trailing_newline.csv",
        ];
        if same_rows.contains(&v.file.as_str()) {
            assert_eq!(recs, base, "{} should hold the baseline rows", v.file);
        }
    }
    assert_eq!(load(dir, get("no_header.csv"))[..], base[1..]);
    assert_eq!(load(dir, get("header_only.csv")).len(), 1);
}

#[test]
fn comma_decimal_holds_the_same_numbers() {
    let t = TempDir::new("comma");
    let m = variants::generate(t.root(), 42).unwrap();
    let get = |f: &str| m.files.iter().find(|v| v.file == f).unwrap();
    let base = load(t.root(), get("comma_lf.csv"));
    let comma = load(t.root(), get("comma_decimal.csv"));
    assert_eq!(get("comma_decimal.csv").decimal, "comma");
    let mut grouped = 0;
    for (a, b) in base.iter().zip(&comma).skip(1) {
        for c in [7, 8, 9, 11, 12] {
            if a[c].is_empty() {
                assert!(b[c].is_empty());
                continue;
            }
            assert_eq!(dec(&a[c]), dec_comma(&b[c]), "{} vs {}", a[c], b[c]);
            grouped += usize::from(b[c].matches('.').count() > 0);
        }
    }
    assert!(grouped > 0, "some amounts should have thousands separators");
}

#[test]
fn broken_rows_are_where_the_manifest_says() {
    let t = TempDir::new("broken");
    let m = variants::generate(t.root(), 42).unwrap();
    let v = m
        .files
        .iter()
        .find(|v| v.file == "broken_rows.csv")
        .unwrap();
    let bytes = std::fs::read(t.root().join(&v.file)).unwrap();
    let found: Vec<(u64, u64, u64)> = with_lines(&bytes, b',')
        .into_iter()
        .skip(1)
        .enumerate()
        .filter(|(_, (_, r))| r.len() as u64 != v.columns)
        .map(|(k, (line, r))| (k as u64, line, r.len() as u64))
        .collect();
    let mut expected: Vec<(u64, u64, u64)> = v
        .broken
        .iter()
        .map(|b| (b.record, b.line, b.fields))
        .collect();
    expected.sort_unstable();
    assert_eq!(found, expected);
    assert_eq!(v.broken.len(), 4);
    let last = v.broken.last().unwrap();
    assert_eq!(
        (last.kind.as_str(), last.record),
        ("unterminated_quote", v.rows - 1)
    );
    // The unterminated quote is real: an odd number of quote bytes in the file.
    assert_eq!(bytes.iter().filter(|&&b| b == b'"').count() % 2, 1);
}

#[test]
fn special_shapes() {
    let t = TempDir::new("shapes");
    let m = variants::generate(t.root(), 42).unwrap();
    let get = |f: &str| m.files.iter().find(|v| v.file == f).unwrap();

    let wide = load(t.root(), get("wide.csv"));
    assert_eq!(wide[0].len() as u64, variants::WIDE_COLUMNS);

    let long = load(t.root(), get("long_cell.csv"));
    assert!(long[2][17].len() >= variants::LONG_CELL_BYTES);
    assert!(long[2][17].contains('\n'));

    let uni = std::fs::read_to_string(t.root().join("unicode.csv")).unwrap();
    for s in ["Ա", "О", "山", "Γ", "م", "🚀"] {
        assert!(uni.contains(s), "unicode.csv should contain {s}");
    }
    let (_, _, lossy) = encoding_rs::WINDOWS_1252.encode(&uni);
    assert!(lossy, "unicode.csv must not fit in Windows-1252");
}

#[test]
fn numbers_table_matches_manifest() {
    let t = TempDir::new("numbers");
    let m = variants::generate(t.root(), 42).unwrap();
    let recs = load(
        t.root(),
        m.files.iter().find(|v| v.file == "numbers.csv").unwrap(),
    );
    let raw: Vec<&str> = recs[1..].iter().map(|r| r[1].as_str()).collect();
    let expected: Vec<&str> = m.numbers.iter().map(|c| c.raw.as_str()).collect();
    assert_eq!(raw, expected);
    for c in &m.numbers {
        match c.kind.as_str() {
            "number" => {
                dec(c.value.as_deref().unwrap());
            }
            "text" => assert!(c.value.is_none() && !c.raw.is_empty()),
            "empty" => assert!(c.value.is_none() && c.raw.is_empty()),
            k => panic!("unknown kind {k}"),
        }
    }
}

#[test]
fn health_file_is_what_its_manifest_says() {
    let t = TempDir::new("health");
    let m = variants::generate(t.root(), 42).unwrap();
    let v = m.files.iter().find(|v| v.file == "health.csv").unwrap();
    let c = v.checks.as_ref().unwrap();
    let bytes = std::fs::read(t.root().join(&v.file)).unwrap();
    let mut rd = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(&bytes[..]);
    let recs: Vec<csv::ByteRecord> = rd.byte_records().map(Result::unwrap).collect();
    assert_eq!(recs.len() as u64, v.rows + 1);
    assert!(recs.iter().all(|r| r.len() as u64 == v.columns));
    let header: Vec<&[u8]> = recs[0].iter().collect();
    for d in &c.duplicate_names {
        for &col in &d.columns {
            assert_eq!(header[col as usize], d.name.as_bytes());
        }
    }
    for &col in &c.empty_names {
        assert!(header[col as usize].is_empty());
    }
    let data = &recs[1..];
    let bad: Vec<u64> = (0..v.rows)
        .filter(|&i| {
            data[i as usize]
                .iter()
                .any(|f| std::str::from_utf8(f).is_err())
        })
        .collect();
    assert_eq!(bad, c.invalid_utf8_rows);
    let empty: Vec<u64> = (0..v.rows)
        .filter(|&i| data[i as usize].iter().all(<[u8]>::is_empty))
        .collect();
    assert_eq!(empty, c.empty_rows);
    for col in &c.columns {
        let cells = data.iter().map(|r| &r[col.column as usize]);
        assert_eq!(
            cells.clone().filter(|f| f.is_empty()).count() as u64,
            col.empty
        );
        let unique: std::collections::HashSet<&[u8]> = cells.filter(|f| !f.is_empty()).collect();
        assert_eq!(unique.len() as u64, col.unique, "column {}", col.column);
    }
    assert!(!c.space_rows.is_empty() && c.space_cells >= c.space_rows.len() as u64);
    assert_eq!(c.blank_lines, 3);
    assert_eq!(
        bytes.windows(2).filter(|w| w == b"\r\n").count(),
        c.other_line_end_rows.len()
    );
    assert!(bytes.windows(3).filter(|w| w == b"\n\n\n").count() == 1);
    // The bad bytes lie outside the three 64 KiB samples encoding detection reads.
    const SAMPLE: usize = 64 << 10;
    let mid = bytes.len() / 2 - SAMPLE / 2;
    for (at, _) in bytes
        .windows(2)
        .enumerate()
        .filter(|(_, w)| *w == b"\xFF\xFE")
    {
        assert!(at >= SAMPLE, "{at}");
        assert!(at + 2 <= mid || at >= mid + SAMPLE, "{at}");
        assert!(at + 2 <= bytes.len() - SAMPLE, "{at}");
    }
}
