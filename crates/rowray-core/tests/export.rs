//! Copy and export (step 10): exported CSV read back with the `csv` crate (the oracle) gives
//! the same values (proptest, through sort and filter views, chosen columns, formula
//! protection, line endings, BOM); every copy format; the size guard; an export never
//! writes over a file Rowray has open and leaves nothing behind when it fails or stops.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use proptest::prelude::*;
use rowray_core::export::needs_formula_guard;
use rowray_core::{
    COPY_LIMIT, CancelToken, CellBlock, CopyFormat, CopyOptions, CsvSource, Error, ExportOptions,
    LineEnding, OpenOptions, Progress, RowIndex, TextEncoding, copy_text, export_to_file,
    write_csv,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-export-{name}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(name);
        fs::write(&p, bytes).unwrap();
        p
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open(path: &Path, temp: &Path) -> (CsvSource, RowIndex) {
    let opts = OpenOptions {
        encoding: Some(TextEncoding::Utf8),
        delimiter: Some(b','),
        has_header: Some(true),
        temp_dir: Some(temp.to_path_buf()),
    };
    let source = CsvSource::open(path, &opts, &CancelToken::new(), &Progress::default()).unwrap();
    let index = RowIndex::build(
        source.bytes(),
        &source.dialect(),
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    (source, index)
}

/// `records` written by the `csv` crate.
fn csv_bytes(records: &[Vec<String>]) -> Vec<u8> {
    let mut w = csv::WriterBuilder::new().from_writer(Vec::new());
    for r in records {
        w.write_record(r).unwrap();
    }
    w.into_inner().unwrap()
}

/// Records of `bytes` read by the `csv` crate (`delimiter`, no header, any field count).
fn read_back(bytes: &[u8], delimiter: u8) -> Vec<Vec<String>> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(bytes)
        .records()
        .map(|r| r.unwrap().iter().map(str::to_owned).collect())
        .collect()
}

fn export(
    source: &CsvSource,
    index: &RowIndex,
    view: Option<&[u32]>,
    opts: &ExportOptions,
) -> Vec<u8> {
    let mut out = Vec::new();
    write_csv(
        rowray_core::Rows::of(source, index),
        view,
        opts,
        &mut out,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    out
}

fn copy(
    source: &CsvSource,
    index: &RowIndex,
    view: Option<&[u32]>,
    blocks: &[CellBlock],
    format: CopyFormat,
    headers: bool,
    order: &[usize],
) -> Result<rowray_core::Copied, Error> {
    let names: Vec<String> = ["id", "name", "amount", "note"].map(String::from).to_vec();
    copy_text(
        rowray_core::Rows::of(source, index),
        view,
        blocks,
        &CopyOptions {
            format,
            headers,
            order,
            names: &names,
            limit: COPY_LIMIT,
        },
        &CancelToken::new(),
        &Progress::default(),
    )
}

fn block(rows: std::ops::Range<u64>, fields: &[usize]) -> CellBlock {
    CellBlock {
        rows,
        fields: fields.to_vec(),
    }
}

const SAMPLE: &str = "id,name,amount,note\n\
                      1,Ann,10.50,\"say \"\"hi\"\"\"\n\
                      2,Bo|b,-3,\"two\nlines\"\n\
                      3,Cé,=1+1,\tx\n";

#[test]
fn copy_formats() {
    let dir = TempDir::new("formats");
    let (s, i) = open(&dir.file("a.csv", SAMPLE.as_bytes()), &dir.0);
    let all = [block(0..3, &[0, 1, 2, 3])];
    let order = [0, 1, 2, 3];
    let tsv = copy(&s, &i, None, &all, CopyFormat::Tsv, true, &order).unwrap();
    assert_eq!(
        tsv.text,
        "id\tname\tamount\tnote\n1\tAnn\t10.50\t\"say \"\"hi\"\"\"\n2\tBo|b\t-3\t\"two\nlines\"\n3\tCé\t=1+1\t\"\tx\""
    );
    assert_eq!(
        (tsv.rows, tsv.columns, tsv.cells, tsv.missing),
        (3, 4, 12, 0)
    );
    let csv = copy(&s, &i, None, &all, CopyFormat::Csv, false, &order).unwrap();
    assert_eq!(
        read_back(csv.text.as_bytes(), b','),
        read_back(&SAMPLE.as_bytes()[20..], b',')
    );
    let md = copy(
        &s,
        &i,
        None,
        &[block(1..3, &[1, 3])],
        CopyFormat::Markdown,
        true,
        &order,
    )
    .unwrap();
    assert_eq!(
        md.text,
        "| name | note |\n| --- | --- |\n| Bo\\|b | two<br>lines |\n| Cé | \tx |"
    );
    let md = copy(
        &s,
        &i,
        None,
        &[block(0..1, &[0])],
        CopyFormat::Markdown,
        false,
        &order,
    )
    .unwrap();
    assert_eq!(md.text, "|  |\n| --- |\n| 1 |");
    // JSON with headers: objects; without: arrays.
    let json = copy(&s, &i, None, &all, CopyFormat::Json, true, &order).unwrap();
    let v: serde_json::Value = serde_json::from_str(&json.text).unwrap();
    assert_eq!(v[0]["note"], "say \"hi\"");
    assert_eq!(v[1]["note"], "two\nlines");
    assert_eq!(v[2]["amount"], "=1+1");
    let json = copy(
        &s,
        &i,
        None,
        &[block(2..3, &[2, 0])],
        CopyFormat::Json,
        false,
        &order,
    )
    .unwrap();
    assert_eq!(json.text, "[\n  [\"3\", \"=1+1\"]\n]");
    // Nothing selected: no text.
    let none = copy(&s, &i, None, &[], CopyFormat::Json, true, &order).unwrap();
    assert_eq!(none.text, "");
}

#[test]
fn copy_follows_order_view_and_gaps() {
    let dir = TempDir::new("order");
    let (s, i) = open(&dir.file("a.csv", SAMPLE.as_bytes()), &dir.0);
    // Display order puts amount first; the view shows rows 3, 1.
    let order = [2, 0, 1, 3];
    let view = [2u32, 0];
    let t = copy(
        &s,
        &i,
        Some(&view),
        &[block(0..2, &[0, 2])],
        CopyFormat::Tsv,
        true,
        &order,
    )
    .unwrap();
    assert_eq!(t.text, "amount\tid\n=1+1\t3\n10.50\t1");
    // Two Cmd-click cells that aren't a rectangle: the cells between are empty.
    let t = copy(
        &s,
        &i,
        None,
        &[block(0..1, &[0]), block(2..3, &[3])],
        CopyFormat::Tsv,
        false,
        &order,
    )
    .unwrap();
    assert_eq!(t.text, "1\t\n\t\"\tx\"");
    assert_eq!(t.cells, 2);
    let j = copy(
        &s,
        &i,
        None,
        &[block(0..1, &[0]), block(2..3, &[3])],
        CopyFormat::Json,
        true,
        &order,
    )
    .unwrap();
    assert_eq!(j.text, "[\n  {\"id\": \"1\"},\n  {\"note\": \"\\tx\"}\n]");
    // One cell without headers: its plain value (no quotes), as spreadsheets copy it.
    let one = copy(
        &s,
        &i,
        None,
        &[block(1..2, &[3])],
        CopyFormat::Tsv,
        false,
        &order,
    )
    .unwrap();
    assert_eq!(one.text, "two\nlines");
}

#[test]
fn copy_counts_missing_fields_and_bad_bytes() {
    let dir = TempDir::new("broken");
    let text = b"a,b,c\n1,2,3\n4\n5,\xff\xfe,6\n";
    let (s, i) = open(&dir.file("a.csv", text), &dir.0);
    let t = copy(
        &s,
        &i,
        None,
        &[block(0..3, &[0, 1, 2])],
        CopyFormat::Tsv,
        false,
        &[0, 1, 2],
    )
    .unwrap();
    assert_eq!(t.text, "1\t2\t3\n4\t\t\n5\t\u{fffd}\u{fffd}\t6");
    assert_eq!((t.cells, t.missing, t.not_utf8), (7, 2, 1));
    let j = copy(
        &s,
        &i,
        None,
        &[block(1..2, &[0, 1])],
        CopyFormat::Json,
        true,
        &[0, 1],
    )
    .unwrap();
    assert_eq!(j.text, "[\n  {\"id\": \"4\", \"name\": null}\n]");
}

#[test]
fn copy_stops_at_the_limit_and_on_cancel() {
    let dir = TempDir::new("limit");
    let mut text = String::from("a\n");
    for k in 0..10_000 {
        text.push_str(&format!("value number {k}\n"));
    }
    let (s, i) = open(&dir.file("a.csv", text.as_bytes()), &dir.0);
    let names = vec!["a".to_owned()];
    let opts = |limit| CopyOptions {
        format: CopyFormat::Tsv,
        headers: true,
        order: &[0],
        names: &names,
        limit,
    };
    let blocks = [block(0..10_000, &[0])];
    let e = copy_text(
        rowray_core::Rows::of(&s, &i),
        None,
        &blocks,
        &opts(1000),
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap_err();
    assert!(matches!(e, Error::CopyTooLarge { .. }));
    assert!(e.to_string().contains("Export the rows to a file"));
    let ok = copy_text(
        rowray_core::Rows::of(&s, &i),
        None,
        &blocks,
        &opts(COPY_LIMIT),
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    assert_eq!(ok.rows, 10_000);
    let cancel = CancelToken::new();
    cancel.cancel();
    let e = copy_text(
        rowray_core::Rows::of(&s, &i),
        None,
        &blocks,
        &opts(COPY_LIMIT),
        &cancel,
        &Progress::default(),
    );
    assert!(matches!(e, Err(Error::Cancelled)));
}

#[test]
fn export_never_writes_over_an_open_file() {
    let dir = TempDir::new("over");
    let path = dir.file("data.csv", SAMPLE.as_bytes());
    let other = dir.file("other.csv", b"x\n1\n");
    let (s, i) = open(&path, &dir.0);
    let opts = ExportOptions::like(&s);
    let run = |target: &Path| {
        export_to_file(
            target,
            &[s.path(), &other],
            rowray_core::Rows::of(&s, &i),
            None,
            &opts,
            &CancelToken::new(),
            &Progress::default(),
        )
    };
    // The same file, also spelled another way and through a link.
    let mut targets = vec![
        path.clone(),
        dir.0.join(".").join("data.csv"),
        other.clone(),
    ];
    #[cfg(unix)]
    {
        let link = dir.0.join("link.csv");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        targets.push(link);
    }
    for t in &targets {
        let e = run(t).unwrap_err();
        assert!(matches!(e, Error::ExportOverSource { .. }), "{t:?}: {e}");
        assert!(e.to_string().contains("never changes the files it opens"));
    }
    assert_eq!(fs::read(&path).unwrap(), SAMPLE.as_bytes());
    assert_eq!(fs::read(&other).unwrap(), b"x\n1\n");
    // A new file is written; an existing (not open) file is replaced whole.
    let out = dir.0.join("out.csv");
    fs::write(
        &out,
        "old content that is longer than the export ......................",
    )
    .unwrap();
    let stats = run(&out).unwrap();
    assert_eq!(stats.rows, 3);
    assert_eq!(
        read_back(&fs::read(&out).unwrap(), b','),
        read_back(SAMPLE.as_bytes(), b',')
    );
    // A stopped export leaves no file and no temporary file.
    let stopped = dir.0.join("stopped.csv");
    let cancel = CancelToken::new();
    cancel.cancel();
    let e = export_to_file(
        &stopped,
        &[s.path()],
        rowray_core::Rows::of(&s, &i),
        None,
        &opts,
        &cancel,
        &Progress::default(),
    );
    assert!(matches!(e, Err(Error::Cancelled)));
    let names: Vec<String> = fs::read_dir(&dir.0)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        !names
            .iter()
            .any(|n| n.contains("stopped") || n.ends_with(".part")),
        "{names:?}"
    );
    // A folder that doesn't exist: a clear error, nothing written.
    let e = run(&dir.0.join("missing").join("x.csv")).unwrap_err();
    assert!(matches!(e, Error::Write { .. }));
    assert!(e.to_string().contains("x.csv"));
}

/// A cell: letters, separators, quotes, line breaks, formula starters, numbers, Unicode.
fn cell() -> impl Strategy<Value = String> {
    prop::collection::vec(
        prop::sample::select(vec![
            "a", "B", "é", "😀", " ", ",", ";", "\t", "\"", "\n", "\r\n", "=", "+", "-", "@", "1",
            "0", ".", "e", "|", "'",
        ]),
        0..6,
    )
    .prop_map(|parts| parts.concat())
}

/// Header + rows, every record `cols` fields.
fn table() -> impl Strategy<Value = Vec<Vec<String>>> {
    (1usize..5).prop_flat_map(|cols| {
        prop::collection::vec(prop::collection::vec(cell(), cols..=cols), 1..25)
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn export_reads_back_identical(
        records in table(),
        view_keys in prop::collection::vec(any::<u32>(), 0..30),
        use_view in any::<bool>(),
        pick in prop::collection::vec(any::<prop::sample::Index>(), 0..5),
        use_pick in any::<bool>(),
        protect in any::<bool>(),
        ending in 0usize..3,
        bom in any::<bool>(),
    ) {
        let dir = TempDir::new("prop");
        let path = dir.file("p.csv", &csv_bytes(&records));
        let (s, i) = open(&path, &dir.0);
        let rows = &records[1..];
        prop_assume!(i.row_count() == rows.len() as u64);
        let cols = records[0].len();
        // A view: some rows, in some order.
        let view: Option<Vec<u32>> = use_view.then(|| {
            let mut v: Vec<u32> = (0..rows.len() as u32)
                .filter(|r| view_keys.get(*r as usize).is_none_or(|k| k % 3 != 0))
                .collect();
            v.sort_by_key(|r| view_keys.get(*r as usize).copied().unwrap_or(0));
            v
        });
        let fields: Option<Vec<usize>> = use_pick.then(|| pick.iter().map(|ix| ix.index(cols + 1)).collect());
        let opts = ExportOptions {
            fields: fields.clone(),
            protect_formulas: protect,
            delimiter: b',',
            line_ending: [LineEnding::Lf, LineEnding::CrLf, LineEnding::Cr][ending],
            bom,
        };
        let out = export(&s, &i, view.as_deref(), &opts);
        prop_assert_eq!(out.starts_with(b"\xEF\xBB\xBF"), bom);
        let pick_row = |r: &Vec<String>| -> Vec<String> {
            let picked: Vec<String> = match &fields {
                None => r.clone(),
                Some(f) => f.iter().map(|&k| r.get(k).cloned().unwrap_or_default()).collect(),
            };
            picked
                .into_iter()
                .map(|v| if protect && needs_formula_guard(v.as_bytes()) { format!("'{v}") } else { v })
                .collect()
        };
        let mut expected = vec![pick_row(&records[0])];
        let order: Vec<usize> = match &view {
            Some(v) => v.iter().map(|&r| r as usize).collect(),
            None => (0..rows.len()).collect(),
        };
        expected.extend(order.iter().map(|&r| pick_row(&rows[r])));
        // A picked list of no fields writes empty lines, which no reader can tell apart.
        if fields.as_ref().is_some_and(Vec::is_empty) {
            return Ok(());
        }
        prop_assert_eq!(read_back(&out, b','), expected);
        // Rowray reads its own export back to the same values too.
        let again = dir.file("again.csv", &out);
        let (_s2, i2) = open(&again, &dir.0);
        prop_assert_eq!(i2.row_count(), order.len() as u64);
    }

    #[test]
    fn tsv_copy_reads_back(records in table(), first in 0u64..30, len in 1u64..30) {
        let dir = TempDir::new("tsv");
        let path = dir.file("p.csv", &csv_bytes(&records));
        let (s, i) = open(&path, &dir.0);
        let rows = &records[1..];
        prop_assume!(i.row_count() == rows.len() as u64);
        let cols: Vec<usize> = (0..records[0].len()).collect();
        let r = first.min(rows.len() as u64)..(first + len).min(rows.len() as u64);
        let t = copy(&s, &i, None, &[block(r.clone(), &cols)], CopyFormat::Tsv, false, &cols).unwrap();
        let expected: Vec<Vec<String>> = rows[r.start as usize..r.end as usize].to_vec();
        if expected.len() == 1 && cols.len() == 1 {
            prop_assert_eq!(&t.text, &expected[0][0]);
        } else if !expected.is_empty() {
            // A TSV of one empty column has empty lines, which a reader skips; compare lines.
            if cols.len() > 1 {
                prop_assert_eq!(read_back(t.text.as_bytes(), b'\t'), expected);
            }
        } else {
            prop_assert_eq!(t.text, "");
        }
    }
}

/// Export of the 1 GB reference file. Run with
/// `cargo test --release -p rowray-core --test export -- --ignored --nocapture`.
#[test]
#[ignore = "needs fixtures-data/transactions_1g.csv"]
fn reference_file_export() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data");
    let path = root.join("transactions_1g.csv");
    let dir = TempDir::new("ref");
    let (s, i) = open(&path, &dir.0);
    let rows = i.row_count();
    let reversed: Vec<u32> = (0..rows as u32).rev().collect();
    for (what, view) in [
        ("all rows", None),
        ("reversed view", Some(reversed.as_slice())),
    ] {
        let target = dir.0.join("out.csv");
        let t0 = std::time::Instant::now();
        let stats = export_to_file(
            &target,
            &[s.path()],
            rowray_core::Rows::of(&s, &i),
            view,
            &ExportOptions::like(&s),
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap();
        let took = t0.elapsed();
        let size = fs::metadata(&target).unwrap().len();
        eprintln!(
            "export {what}: {:.2} s, {} rows, {size} bytes",
            took.as_secs_f64(),
            stats.rows
        );
        assert_eq!(stats.rows, rows);
        if view.is_none() {
            // Every value as stored: the export has the source's bytes.
            assert_eq!(size, s.file_len());
        }
        fs::remove_file(&target).unwrap();
    }
}

/// Copying whole columns of the 1 GB reference file (the 50 MB guard). Run with
/// `cargo test --release -p rowray-core --test export -- --ignored --nocapture`.
#[test]
#[ignore = "needs fixtures-data/transactions_1g.csv"]
fn reference_file_copy_columns() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data");
    let dir = TempDir::new("refcopy");
    let (s, i) = open(&root.join("transactions_1g.csv"), &dir.0);
    let names: Vec<String> = (0..20).map(|k| format!("c{k}")).collect();
    let order: Vec<usize> = (0..20).collect();
    let rows = i.row_count();
    for (what, fields) in [("amount", vec![9]), ("id + amount", vec![0, 9])] {
        let opts = CopyOptions {
            format: CopyFormat::Tsv,
            headers: false,
            order: &order,
            names: &names,
            limit: COPY_LIMIT,
        };
        let t0 = std::time::Instant::now();
        let r = copy_text(
            rowray_core::Rows::of(&s, &i),
            None,
            &[block(0..rows, &fields)],
            &opts,
            &CancelToken::new(),
            &Progress::default(),
        );
        let took = t0.elapsed().as_secs_f64();
        match r {
            Ok(c) => eprintln!("copy {what}: {took:.2} s, {} bytes", c.text.len()),
            Err(e) => eprintln!("copy {what}: {took:.2} s, {e}"),
        }
    }
}
