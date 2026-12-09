//! Compare reports (step 13): the CSV of differences reads back to the stored values, the
//! HTML report escapes every value, needs nothing from outside and states its cap.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rowray_core::compare::report::{
    REPORT_ROWS, ReportInput, utc_stamp, write_diff_csv, write_html_report,
};
use rowray_core::compare::{
    ColumnPlan, CompareKey, CompareOptions, Comparison, Rename, Side, column_names, compare,
};
use rowray_core::export::write_new_file;
use rowray_core::{CancelToken, CsvSource, Error, OpenOptions, Progress, RowIndex};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-report-{name}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Opened {
    source: CsvSource,
    index: RowIndex,
}

impl Opened {
    fn write(dir: &TempDir, name: &str, text: &[u8]) -> Self {
        let path = dir.0.join(name);
        fs::write(&path, text).unwrap();
        let (c, p) = (CancelToken::new(), Progress::default());
        let source = CsvSource::open(&path, &OpenOptions::default(), &c, &p).unwrap();
        let index = RowIndex::build(source.bytes(), &source.dialect(), &c, &p).unwrap();
        Opened { source, index }
    }

    fn side(&self) -> Side<'_> {
        Side {
            source: &self.source,
            index: &self.index,
            edits: &rowray_core::edit::NO_EDITS,
        }
    }

    fn names(&self) -> Vec<String> {
        column_names(
            self.source.bytes(),
            &self.index,
            self.source.dialect().delimiter,
        )
    }
}

fn run(a: &Opened, b: &Opened, renames: &[Rename]) -> (CompareOptions, Comparison) {
    let plan = ColumnPlan::by_name(&a.names(), &b.names(), renames);
    let options = CompareOptions::new(plan, CompareKey::Columns(vec![0]));
    let c = compare(
        a.side(),
        b.side(),
        &options,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    (options, c)
}

fn html(input: &ReportInput) -> String {
    let mut out = Vec::new();
    let (c, p) = (CancelToken::new(), Progress::default());
    write_html_report(input, "2026-12-05 09:00 UTC", &mut out, &c, &p).unwrap();
    assert_eq!(p.fraction(), 1.0);
    String::from_utf8(out).unwrap()
}

/// A: `id,amount,note`; B renames `amount` to `total`, changes and adds rows.
const A: &[u8] = b"id,amount,note\n1,10,plain\n2,20,\"<script>alert('x')</script>\"\n3,30,gone\n4,40,\"a,b \"\"q\"\"\nline\"\n";
const B: &[u8] = b"id,total,note\n1,10,plain\n2,21,<img src=x onerror=alert(1)>\n4,40,\"a,b \"\"q\"\"\nline2\"\n5,=1+2,new & <b>\n";

#[test]
fn html_report_escapes_values_and_needs_nothing_from_outside() {
    let dir = TempDir::new("html");
    let a = Opened::write(&dir, "a<1>.csv", A);
    let b = Opened::write(&dir, "b.csv", B);
    let rename = Rename {
        a: "amount".into(),
        b: "total".into(),
    };
    let (options, c) = run(&a, &b, &[rename]);
    assert_eq!(
        (c.counts.changed, c.counts.added, c.counts.removed),
        (2, 1, 1)
    );
    let input = ReportInput {
        a: a.side(),
        b: b.side(),
        options: &options,
        comparison: &c,
    };
    let h = html(&input);
    // Values and names from the files are text, never markup.
    assert!(h.contains("&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt;"));
    assert!(h.contains("&lt;img src=x onerror=alert(1)&gt;"));
    assert!(h.contains("new &amp; &lt;b&gt;"));
    assert!(h.contains("a&lt;1&gt;.csv"));
    assert!(h.contains("&quot;q&quot;\nline"));
    let lower = h.to_lowercase();
    for bad in [
        "<script", "<img", "http:", "https:", "src=\"", "url(", "@import", "<link",
    ] {
        assert!(!lower.contains(bad), "report holds {bad}");
    }
    // Headline, options, renamed column, statuses.
    assert!(h.contains("<h1>4 differences</h1>"));
    assert!(h.contains("key column <b>id</b>"));
    assert!(h.contains("<b>amount</b> → <b>total</b>"));
    assert!(h.contains("+ Added") && h.contains("− Removed") && h.contains("~ Changed"));
    assert!(h.contains("All 4 listed."));
    assert!(h.contains(
        "<del><span class=\"v\">20</span></del> → <ins><span class=\"v\">21</span></ins>"
    ));
    assert!(h.starts_with("<!DOCTYPE html>") && h.trim_end().ends_with("</html>"));
}

#[test]
fn html_report_lists_at_most_the_cap_and_states_the_total() {
    let dir = TempDir::new("cap");
    let n = REPORT_ROWS + 37;
    let mut a = String::from("id,v\n");
    let mut b = String::from("id,v\n");
    for i in 0..n {
        a.push_str(&format!("{i},x\n"));
        b.push_str(&format!("{i},y\n"));
    }
    let (fa, fb) = (
        Opened::write(&dir, "a.csv", a.as_bytes()),
        Opened::write(&dir, "b.csv", b.as_bytes()),
    );
    let (options, c) = run(&fa, &fb, &[]);
    let input = ReportInput {
        a: fa.side(),
        b: fb.side(),
        options: &options,
        comparison: &c,
    };
    let h = html(&input);
    assert_eq!(h.matches("<tr class=\"changed\">").count(), REPORT_ROWS);
    assert!(h.contains("The first 10 000 of 10 037 differences."));
}

#[test]
fn csv_of_differences_reads_back_to_the_stored_values() {
    let dir = TempDir::new("csv");
    let a = Opened::write(&dir, "a.csv", A);
    let b = Opened::write(&dir, "b.csv", B);
    let rename = Rename {
        a: "amount".into(),
        b: "total".into(),
    };
    let (options, c) = run(&a, &b, &[rename]);
    let input = ReportInput {
        a: a.side(),
        b: b.side(),
        options: &options,
        comparison: &c,
    };
    let mut out = Vec::new();
    let (cancel, p) = (CancelToken::new(), Progress::default());
    let stats = write_diff_csv(&input, false, &mut out, &cancel, &p).unwrap();
    let rows: Vec<Vec<String>> = ::csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(out.as_slice())
        .records()
        .map(|r| r.unwrap().iter().map(str::to_owned).collect())
        .collect();
    let want: Vec<Vec<&str>> = vec![
        vec![
            "status", "row_a", "row_b", "id", "column", "value_a", "value_b",
        ],
        vec!["changed", "2", "2", "2", "amount", "20", "21"],
        vec![
            "changed",
            "2",
            "2",
            "2",
            "note",
            "<script>alert('x')</script>",
            "<img src=x onerror=alert(1)>",
        ],
        vec!["removed", "3", "", "3", "", "", ""],
        vec![
            "changed",
            "4",
            "3",
            "4",
            "note",
            "a,b \"q\"\nline",
            "a,b \"q\"\nline2",
        ],
        vec!["added", "", "4", "5", "", "", ""],
    ];
    assert_eq!(rows, want);
    assert_eq!(stats.lines, 5);
    assert_eq!(stats.protected, 0);

    // Formula protection is off by default and counted when on (no value here starts with
    // `=` among the written ones, so add a change that does).
    let b2 = Opened::write(&dir, "b2.csv", b"id,amount,note\n1,=SUM(A1),plain\n");
    let a2 = Opened::write(&dir, "a2.csv", b"id,amount,note\n1,-5,plain\n");
    let (options, c) = run(&a2, &b2, &[]);
    let input = ReportInput {
        a: a2.side(),
        b: b2.side(),
        options: &options,
        comparison: &c,
    };
    let mut out = Vec::new();
    let stats = write_diff_csv(&input, true, &mut out, &cancel, &p).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(
        text.ends_with("changed,1,1,1,amount,-5,'=SUM(A1)\n"),
        "{text}"
    );
    assert_eq!(stats.protected, 1);
}

#[test]
fn a_report_never_replaces_a_compared_file_and_stops_when_asked() {
    let dir = TempDir::new("target");
    let a = Opened::write(&dir, "a.csv", A);
    let b = Opened::write(&dir, "b.csv", B);
    let (options, c) = run(&a, &b, &[]);
    let input = ReportInput {
        a: a.side(),
        b: b.side(),
        options: &options,
        comparison: &c,
    };
    let open: [&Path; 2] = [a.source.path(), b.source.path()];
    let (cancel, p) = (CancelToken::new(), Progress::default());
    let r = write_new_file(b.source.path(), &open, |w| {
        write_html_report(&input, "now", w, &cancel, &p)
    });
    assert!(matches!(r, Err(Error::ExportOverSource { .. })));
    assert_eq!(fs::read(b.source.path()).unwrap(), B);

    let target = dir.0.join("report.html");
    cancel.cancel();
    let r = write_new_file(&target, &open, |w| {
        write_html_report(&input, "now", w, &cancel, &p)
    });
    assert!(matches!(r, Err(Error::Cancelled)));
    assert!(!target.exists());
    // No temporary file is left behind either.
    let left: Vec<_> = fs::read_dir(&dir.0).unwrap().collect();
    assert_eq!(left.len(), 2);

    let fresh = CancelToken::new();
    write_new_file(&target, &open, |w| {
        write_html_report(&input, &utc_stamp(SystemTime::now()), w, &fresh, &p)
    })
    .unwrap();
    assert!(
        fs::read_to_string(&target)
            .unwrap()
            .contains("differences</h1>")
    );
}

#[test]
fn bytes_that_are_not_utf8_do_not_break_the_report() {
    let dir = TempDir::new("bytes");
    let a = Opened::write(&dir, "a.csv", b"id,v\n1,caf\xe9\n");
    let b = Opened::write(&dir, "b.csv", b"id,v\n1,cafe\n");
    let (options, c) = run(&a, &b, &[]);
    let input = ReportInput {
        a: a.side(),
        b: b.side(),
        options: &options,
        comparison: &c,
    };
    let h = html(&input);
    assert!(h.contains("<h1>1 difference</h1>"));
}

/// The 1 GB reference pair: the CSV of differences has one line per changed cell of the
/// manifest plus one per added and removed row; time of both reports. Run it in release:
/// `cargo test --release -p rowray-core --test report -- --ignored --nocapture`.
#[test]
#[ignore = "needs fixtures-data/compare/1g"]
fn reports_of_the_1g_pair() {
    use gen_fixtures::manifest::CompareManifest;
    use std::time::Instant;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data/compare/1g");
    let m: CompareManifest =
        gen_fixtures::manifest::read_json(&root.join("compare_manifest.json")).unwrap();
    let open = |name: &str| {
        let path = root.join(name);
        let (c, p) = (CancelToken::new(), Progress::default());
        let source = CsvSource::open(&path, &OpenOptions::default(), &c, &p).unwrap();
        let index = RowIndex::build(source.bytes(), &source.dialect(), &c, &p).unwrap();
        Opened { source, index }
    };
    let (a, b) = (open("a.csv"), open("b.csv"));
    let renames: Vec<Rename> = m
        .column_mapping
        .iter()
        .map(|r| Rename {
            a: r.a.clone(),
            b: r.b.clone(),
        })
        .collect();
    let (options, c) = run(&a, &b, &renames);
    let input = ReportInput {
        a: a.side(),
        b: b.side(),
        options: &options,
        comparison: &c,
    };
    let dir = TempDir::new("1g");
    let open_paths: [&Path; 2] = [a.source.path(), b.source.path()];
    let (cancel, p) = (CancelToken::new(), Progress::default());
    let t = Instant::now();
    let stats = write_new_file(&dir.0.join("diff.csv"), &open_paths, |w| {
        write_diff_csv(&input, false, w, &cancel, &p)
    })
    .unwrap();
    let csv_took = t.elapsed();
    assert_eq!(
        stats.lines,
        (m.changed.len() + m.added.len() + m.removed.len()) as u64
    );
    let t = Instant::now();
    let listed = write_new_file(&dir.0.join("report.html"), &open_paths, |w| {
        write_html_report(&input, "now", w, &cancel, &p)
    })
    .unwrap();
    let html_took = t.elapsed();
    let html_size = fs::metadata(dir.0.join("report.html")).unwrap().len();
    println!(
        "1 GB pair: CSV of {} lines in {:.2} s · HTML of {listed} differences ({} KB) in {:.2} s",
        stats.lines,
        csv_took.as_secs_f64(),
        html_size >> 10,
        html_took.as_secs_f64()
    );

    // Worst case: matched by row number, nearly every row differs.
    let mut by_row = options.clone();
    by_row.key = CompareKey::RowNumber;
    let c = compare(a.side(), b.side(), &by_row, &cancel, &p).unwrap();
    let input = ReportInput {
        a: a.side(),
        b: b.side(),
        options: &by_row,
        comparison: &c,
    };
    let t = Instant::now();
    let stats = write_new_file(&dir.0.join("all.csv"), &open_paths, |w| {
        write_diff_csv(&input, false, w, &cancel, &p)
    })
    .unwrap();
    let size = fs::metadata(dir.0.join("all.csv")).unwrap().len();
    let csv_took = t.elapsed();
    let t = Instant::now();
    write_new_file(&dir.0.join("all.html"), &open_paths, |w| {
        write_html_report(&input, "now", w, &cancel, &p)
    })
    .unwrap();
    println!(
        "1 GB pair by row number ({} changed rows): CSV of {} lines ({} MB) in {:.2} s · HTML (first {REPORT_ROWS}) in {:.2} s",
        c.counts.changed,
        stats.lines,
        size >> 20,
        csv_took.as_secs_f64(),
        t.elapsed().as_secs_f64()
    );
}
