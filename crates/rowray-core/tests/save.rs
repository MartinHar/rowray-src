//! Saving through the edit layer: every `gen-fixtures` variant saved with no edits is
//! byte-identical, and random edits read back with the `csv` crate equal a simple model
//! while every unedited line keeps its bytes.

use std::fs;
use std::path::PathBuf;

use rowray_core::edit::{CellAt, Edits, Rows};
use rowray_core::save::{SaveFormat, check_save, write_rows, write_temp};
use rowray_core::{CancelToken, CsvSource, OpenOptions, Progress, RowIndex};

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!(
            "rowray-save-it-{name}-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
        ));
        fs::create_dir_all(&p).unwrap();
        Dir(p)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open(path: &std::path::Path, temp: &std::path::Path) -> (CsvSource, RowIndex) {
    let opts = OpenOptions {
        temp_dir: Some(temp.to_path_buf()),
        ..OpenOptions::default()
    };
    let s = CsvSource::open(path, &opts, &CancelToken::new(), &Progress::default()).unwrap();
    let i = RowIndex::build(
        s.bytes(),
        &s.dialect(),
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    (s, i)
}

#[test]
fn every_variant_saves_byte_identical_without_edits() {
    let dir = Dir::new("variants");
    let temp = Dir::new("variants-tmp");
    let m = gen_fixtures::variants::generate(&dir.0, gen_fixtures::DEFAULT_SEED).unwrap();
    let mut saved = 0;
    for v in &m.files {
        if matches!(v.encoding.as_str(), "empty" | "binary") {
            continue;
        }
        let path = dir.0.join(&v.file);
        let original = fs::read(&path).unwrap();
        let (s, i) = open(&path, &temp.0);
        let rows = Rows::of(&s, &i);
        let format = SaveFormat::like(&s);
        check_save(&s, &rows, format).unwrap_or_else(|e| panic!("{}: {e}", v.file));
        let mut out = Vec::new();
        write_rows(
            rows,
            format,
            &mut out,
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap();
        assert!(
            out == original,
            "{} differs after a save with no edits",
            v.file
        );
        saved += 1;
    }
    assert!(saved >= 17, "{saved}");
}

#[test]
fn a_save_over_the_file_keeps_a_bak() {
    let dir = Dir::new("bak");
    let path = dir.0.join("t.csv");
    fs::write(&path, b"id,v\n1,a\n2,b\n").unwrap();
    let (s, i) = open(&path, &dir.0);
    let mut e = Edits::new();
    let rows = Rows::of(&s, &i);
    e.set(rows.original(1), b',', CellAt { row: 1, field: 1 }, b"x");
    let rows = rows.with_edits(&e);
    let (temp, stats) = write_temp(
        &path,
        rows,
        SaveFormat::like(&s),
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    assert_eq!((stats.rows_changed, stats.cells_changed), (1, 1));
    temp.backup().unwrap();
    drop(s);
    temp.commit().unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"id,v\n1,a\n2,x\n");
    assert_eq!(
        fs::read(dir.0.join("t.csv.bak")).unwrap(),
        b"id,v\n1,a\n2,b\n"
    );
}

/// Values the property test types.
const VALUE: &str = "[a;,\"\n\r é]{0,5}";

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]
    #[test]
    fn random_edits_read_back_equal_the_model(
        crlf in proptest::bool::ANY,
        ops in proptest::collection::vec((0u32..6, 0usize..3, VALUE), 0..20)
    ) {
        let le = if crlf { "\r\n" } else { "\n" };
        let lines = ["id,name,note", "1,\"Doe, J\",x", "2,,\"q\"\"\"", "3,\"l\nm\",z",
                     "4,plain,y", "5,\"\",\"\"", "6,e,f"];
        let text = lines.join(le) + le;
        let index = RowIndex::build(
            text.as_bytes(), &rowray_core::detect_dialect(text.as_bytes()),
            &CancelToken::new(), &Progress::default()).unwrap();
        let base = Rows::new(text.as_bytes(), &index, b',');
        let read = |bytes: &[u8]| -> Vec<Vec<String>> {
            csv::ReaderBuilder::new().has_headers(false).flexible(true)
                .from_reader(bytes).records()
                .map(|r| r.unwrap().iter().map(str::to_owned).collect()).collect()
        };
        let mut model = read(text.as_bytes());
        let mut e = Edits::new();
        for (row, field, value) in &ops {
            e.set(base.original(u64::from(*row)), b',', CellAt { row: *row, field: *field },
                  value.as_bytes());
            model[*row as usize + 1][*field].clone_from(value);
        }
        let mut out = Vec::new();
        write_rows(base.with_edits(&e), SaveFormat::utf8(false), &mut out,
                   &CancelToken::new(), &Progress::default()).unwrap();
        proptest::prop_assert_eq!(read(&out), model);
        // Every unedited record keeps its bytes (records are split on the original's
        // line ends; edited ones are replaced in place).
        let mut want = Vec::new();
        for (k, line) in lines.iter().enumerate() {
            let edited = k > 0 && e.row(k as u64 - 1).is_some();
            if edited {
                want.extend_from_slice(e.row(k as u64 - 1).unwrap().line());
            } else {
                want.extend_from_slice(line.as_bytes());
            }
            want.extend_from_slice(le.as_bytes());
        }
        proptest::prop_assert_eq!(out, want);
    }
}
