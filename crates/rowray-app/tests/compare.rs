//! UI tests of the compare view (step 12): setup (suggested key, mapping, warnings before
//! the run), the run and its counts against the fixture manifest, filters, next / previous
//! difference, row-number matching, two files dropped on Home; and frame times while
//! scrolling the 1 GB pair's results (ignored test).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use gen_fixtures::manifest::CompareManifest;
use rowray_app::compare::{CompareDoc, KeyState, Show};
use rowray_app::ui::compare::{
    ALL_ROWS, BEFORE_YOU_START, BY_ROW, COMPARE_BUTTON, DIFFERENCES_ONLY, HEADER_H,
    NEXT_DIFFERENCE, PREVIOUS_DIFFERENCE, ROW_H, SETUP_HEADING, TABLE_LABEL, status_label,
};
use rowray_app::{Action, AppConfig, RowrayApp};
use rowray_core::compare::Status;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-cmpui-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn harness() -> Harness<'static, RowrayApp> {
    Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(AppConfig::default()),
        )
}

fn doc<'a>(h: &'a Harness<'_, RowrayApp>) -> &'a CompareDoc {
    &h.state().compares[0]
}

fn doc_mut<'a>(h: &'a mut Harness<'_, RowrayApp>) -> &'a mut CompareDoc {
    &mut h.state_mut().compares[0]
}

/// Steps until `done` holds (30 s at most).
fn wait(h: &mut Harness<'_, RowrayApp>, what: &str, done: impl Fn(&RowrayApp) -> bool) {
    let start = Instant::now();
    while !done(h.state()) {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "timed out: {what}"
        );
        h.step();
        std::thread::sleep(Duration::from_millis(2));
    }
    h.run_steps(2);
}

/// `true` if a text on screen (a node's label or value) satisfies `pred`.
fn shown(h: &Harness<'_, RowrayApp>, pred: impl Fn(&str) -> bool) -> bool {
    h.query_all_by(|n| n.label().is_some_and(|l| pred(&l)) || n.value().is_some_and(|v| pred(&v)))
        .next()
        .is_some()
}

fn key_checked(app: &RowrayApp) -> bool {
    matches!(app.compares[0].key, Some((_, KeyState::Done(_))))
}

/// A comparison of `a` and `b`, both files ready and the key checked.
fn compare_tab(a: &Path, b: &Path) -> Harness<'static, RowrayApp> {
    let mut h = harness();
    let ctx = h.ctx.clone();
    h.state_mut().apply(
        &ctx,
        Action::NewCompare(Some(a.to_path_buf()), Some(b.to_path_buf())),
    );
    wait(&mut h, "files ready", |app| {
        app.compares[0].ready().is_some()
    });
    h
}

fn generated(dir: &TempDir, rows: u64) -> (PathBuf, PathBuf, CompareManifest) {
    let opts = gen_fixtures::compare::Opts {
        rows,
        changes: rows / 20,
        seed: gen_fixtures::DEFAULT_SEED,
    };
    let m = gen_fixtures::compare::generate(&dir.0, opts).unwrap();
    (dir.0.join("a.csv"), dir.0.join("b.csv"), m)
}

/// Maps the manifest's renamed columns, as the user would in the columns table.
fn map_renames(h: &mut Harness<'_, RowrayApp>, m: &CompareManifest) {
    let s = &mut doc_mut(h).setup;
    for r in &m.column_mapping {
        let f = s.names_a.iter().position(|n| *n == r.a).unwrap();
        s.set_rename(f, Some(&r.b));
    }
    h.run_steps(2);
}

fn run(h: &mut Harness<'_, RowrayApp>) {
    h.get_by_role_and_label(egui::accesskit::Role::Button, COMPARE_BUTTON)
        .click();
    h.run_steps(2);
    let start = Instant::now();
    while h.state().compares[0].done.is_none() {
        let d = &h.state().compares[0];
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "no result: error {:?}, running {:?}, options {:?}",
            d.error,
            d.running().is_some(),
            d.setup.options().map(|_| ())
        );
        h.step();
        std::thread::sleep(Duration::from_millis(2));
    }
    h.run_steps(2);
}

#[test]
fn setup_suggests_the_key_and_warns_before_the_run() {
    let dir = TempDir::new("setup");
    let (a, b, m) = generated(&dir, 2000);
    let mut h = compare_tab(&a, &b);
    wait(&mut h, "key check", key_checked);
    assert!(shown(&h, |t| t == SETUP_HEADING));
    // The status bar names both files, not "No file open".
    assert!(shown(&h, |t| t.starts_with("A: a.csv · ")
        && t.contains("B: b.csv · ")));
    // `id` is suggested (mostly unique in A's first rows).
    let s = &doc(&h).setup;
    assert_eq!(s.keys, [0]);
    assert_eq!(s.names_a[0], "id");
    // Duplicate and empty keys are shown before anything runs.
    assert!(shown(&h, |t| t == BEFORE_YOU_START));
    let n_dups = m.duplicate_keys_a.len();
    let dup_line = format!("A has {n_dups} duplicate keys");
    assert!(shown(&h, |t| t.starts_with(&dup_line)));
    assert!(shown(&h, |t| t.contains("an empty key")));
    // Without the mapping the renamed columns are listed as in one file only.
    assert!(shown(&h, |t| t.contains("only in A (")));
    assert!(doc(&h).done.is_none());
}

#[test]
fn counts_equal_the_manifest_and_filters_and_navigation_work() {
    let dir = TempDir::new("run");
    let (a, b, m) = generated(&dir, 2000);
    let mut h = compare_tab(&a, &b);
    map_renames(&mut h, &m);
    wait(&mut h, "key check", key_checked);
    run(&mut h);
    let done = doc(&h).done.as_ref().unwrap();
    let c = done.comparison.counts;
    assert_eq!(c.changed, m.changed.len() as u64);
    assert_eq!(c.added, m.added.len() as u64);
    assert_eq!(c.removed, m.removed.len() as u64);
    assert_eq!(c.unchanged, m.unchanged_rows);
    // The counts are on screen, each with its symbol and word.
    for (s, n) in [
        (Status::Changed, c.changed),
        (Status::Added, c.added),
        (Status::Removed, c.removed),
    ] {
        let want = format!("{} {n}", status_label(s));
        assert!(shown(&h, |t| t == want), "{want}");
    }
    h.get_by_label(TABLE_LABEL);
    assert_eq!(done.view.len(), c.changed + c.added + c.removed);

    // Filters.
    h.get_by_label(status_label(Status::Added)).click();
    h.run_steps(2);
    let v = &doc(&h).done.as_ref().unwrap().view;
    assert_eq!(v.show, Show::Only(Status::Added));
    assert_eq!(v.len(), c.added);
    h.get_by_label(ALL_ROWS).click();
    h.run_steps(2);
    let total = c.changed + c.added + c.removed + c.unchanged;
    assert_eq!(doc(&h).done.as_ref().unwrap().view.len(), total);

    // Next / previous difference skip the unchanged rows.
    let first_diff = doc(&h)
        .done
        .as_ref()
        .unwrap()
        .view
        .next_difference(true)
        .unwrap();
    h.key_press(Key::F7);
    h.run_steps(2);
    assert_eq!(doc(&h).done.as_ref().unwrap().view.cursor, Some(first_diff));
    h.get_by_label(NEXT_DIFFERENCE).click();
    h.run_steps(2);
    let second = doc(&h).done.as_ref().unwrap().view.cursor.unwrap();
    assert!(second > first_diff);
    let d = doc(&h).done.as_ref().unwrap();
    let row = d.view.row(&d.comparison, second).unwrap();
    assert_ne!(row.status(), Status::Unchanged);
    h.event(egui::Event::Key {
        key: Key::F7,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::SHIFT,
    });
    h.run_steps(2);
    assert_eq!(doc(&h).done.as_ref().unwrap().view.cursor, Some(first_diff));
    // Option (Alt) + Down / Up do the same, without the Fn key on a Mac.
    let alt = |h: &mut Harness<'_, RowrayApp>, key| {
        h.event(egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::ALT,
        });
        h.run_steps(2);
        doc(h).done.as_ref().unwrap().view.cursor
    };
    assert_eq!(alt(&mut h, Key::ArrowDown), Some(second));
    assert_eq!(alt(&mut h, Key::ArrowUp), Some(first_diff));
    h.get_by_label(PREVIOUS_DIFFERENCE).click();
    h.run_steps(2);
    // Wraps around to the last difference.
    let last = doc(&h).done.as_ref().unwrap().view.cursor.unwrap();
    assert!(last > second);

    // Changed in one column only.
    let k = done_pair(&h, "status");
    let want = d_changed(&h, k);
    {
        let app = h.state_mut();
        let done = app.compares[0].done.as_mut().unwrap();
        let c = std::sync::Arc::clone(&done.comparison);
        done.view.set_filter(&c, Show::Differences, vec![k]);
    }
    h.run_steps(2);
    assert_eq!(doc(&h).done.as_ref().unwrap().view.len(), want);
    h.get_by_label(DIFFERENCES_ONLY);
}

fn done_pair(h: &Harness<'_, RowrayApp>, name: &str) -> usize {
    let d = doc(h).done.as_ref().unwrap();
    d.options
        .columns
        .pairs
        .iter()
        .position(|p| d.setup.names_a[p.a] == name)
        .unwrap()
}

fn d_changed(h: &Harness<'_, RowrayApp>, k: usize) -> u64 {
    doc(h).done.as_ref().unwrap().comparison.changed_per_pair[k]
}

#[test]
fn ignoring_a_column_and_matching_by_row_number() {
    let dir = TempDir::new("rows");
    let a = dir.0.join("a.csv");
    let b = dir.0.join("b.csv");
    std::fs::write(&a, "id,name,amount\n1,ann,10\n2,bob,20\n3,cy,30\n").unwrap();
    std::fs::write(&b, "id,name,amount\n1,ANN,10\n2,bob,21\n").unwrap();
    let mut h = compare_tab(&a, &b);
    wait(&mut h, "key check", key_checked);
    // Case and the amount column ignored: nothing changed, one row removed.
    h.get_by_label("Compare amount").click();
    h.run_steps(2);
    h.get_by_role_and_label(
        egui::accesskit::Role::CheckBox,
        rowray_app::ui::compare::IGNORE_CASE,
    )
    .click();
    h.run_steps(2);
    run(&mut h);
    let c = doc(&h).done.as_ref().unwrap().comparison.counts;
    assert_eq!((c.changed, c.removed, c.unchanged), (0, 1, 2));
    // Back to the setup; by row number with every column.
    h.get_by_label(rowray_app::ui::compare::CHANGE_SETUP)
        .click();
    h.run_steps(2);
    h.get_by_label(BY_ROW).click();
    h.run_steps(2);
    h.get_by_label("Compare amount").click();
    h.run_steps(2);
    assert!(doc(&h).key.is_none(), "no key check by row number");
    run(&mut h);
    let c = doc(&h).done.as_ref().unwrap().comparison.counts;
    assert_eq!((c.changed, c.removed, c.unchanged), (1, 1, 1));
}

/// A file dropped in a test.
#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

#[test]
fn two_files_dropped_on_home_start_a_comparison() {
    let dir = TempDir::new("drop");
    let a = dir.0.join("a.csv");
    let b = dir.0.join("b.csv");
    std::fs::write(&a, "id,v\n1,x\n").unwrap();
    std::fs::write(&b, "id,v\n1,y\n").unwrap();
    let mut h = harness();
    h.run_steps(2);
    for p in [&a, &b] {
        h.input_mut()
            .dropped_files
            .push(std::sync::Arc::new(Dropped(p.clone())));
    }
    h.run_steps(2);
    assert_eq!(h.state().compares.len(), 1);
    assert!(h.state().files.is_empty());
    assert_eq!(h.state().active, Some(h.state().compares[0].id));
    wait(&mut h, "files ready", |app| {
        app.compares[0].ready().is_some()
    });
    assert_eq!(doc(&h).name(), "a.csv vs b.csv");
}

/// Frame times while scrolling the results of the 1 GB pair (`fixtures-data/compare/1g`)
/// with every row shown. Run in release: `cargo test --release -p rowray-app --test compare
/// -- --ignored --nocapture`.
#[test]
#[ignore = "needs the 1 GB pair; timing"]
fn scrolling_the_reference_results_stays_under_16_ms() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data/compare/1g");
    let m: CompareManifest =
        gen_fixtures::manifest::read_json(&root.join("compare_manifest.json")).unwrap();
    let mut h = compare_tab(&root.join("a.csv"), &root.join("b.csv"));
    map_renames(&mut h, &m);
    wait(&mut h, "key check", key_checked);
    let t = Instant::now();
    run(&mut h);
    println!("compare in the app: {:.2} s", t.elapsed().as_secs_f64());
    let c = doc(&h).done.as_ref().unwrap().comparison.counts;
    assert_eq!(
        (c.changed, c.added, c.removed, c.unchanged),
        (
            m.changed.len() as u64,
            m.added.len() as u64,
            m.removed.len() as u64,
            m.unchanged_rows
        )
    );
    let started = Instant::now();
    {
        let app = h.state_mut();
        let done = app.compares[0].done.as_mut().unwrap();
        let c = Arc::clone(&done.comparison);
        done.view
            .set_filter(&c, Show::Only(Status::Unchanged), vec![]);
    }
    println!(
        "Same filter: {:.1} ms",
        started.elapsed().as_secs_f64() * 1000.0
    );
    let t = Instant::now();
    h.get_by_label(ALL_ROWS).click();
    h.run_steps(1);
    println!(
        "All rows filter: {:.1} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    let total = doc(&h).done.as_ref().unwrap().view.len();
    let mut times = Vec::new();
    let mut step = |h: &mut Harness<'_, RowrayApp>| {
        let t = Instant::now();
        h.step();
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    };
    fn view<'a>(h: &'a mut Harness<'_, RowrayApp>) -> &'a mut rowray_app::compare::DiffView {
        &mut h.state_mut().compares[0].done.as_mut().unwrap().view
    }
    for k in 0..300 {
        view(&mut h).scroll += 3.0 + f64::from(k % 7);
        step(&mut h);
    }
    for k in 0..300u64 {
        view(&mut h).scroll = ((k * 7_919_993) % total) as f64;
        step(&mut h);
    }
    for k in 0..100 {
        view(&mut h).scroll_x = (k * 37) as f32;
        step(&mut h);
    }
    for _ in 0..100 {
        h.key_press(Key::F7);
        step(&mut h);
    }
    times.sort_by(f64::total_cmp);
    let at = |p: f64| times[((times.len() - 1) as f64 * p).round() as usize];
    println!(
        "{} frames: p50 {:.2} · p99 {:.2} · max {:.2} ms",
        times.len(),
        at(0.5),
        at(0.99),
        at(1.0)
    );
    assert!(at(0.99) < 16.0);
}

#[test]
fn hovering_an_added_or_removed_row_says_why() {
    let dir = TempDir::new("why");
    let (a, b) = (dir.0.join("a.csv"), dir.0.join("b.csv"));
    // Key 2 twice in A, once in B: A's second row 2 is left over. Key 3 only in A, 6 only in B.
    std::fs::write(
        &a,
        "id,name,amount\n1,Anna,10\n2,Ben,20\n3,Cara,30\n4,Dan,40\n5,Eve,50\n2,Ben,20\n",
    )
    .unwrap();
    std::fs::write(
        &b,
        "id,amount,name\n1,10,Anna\n2,25,Ben\n4,40,Dan\n5,50,Eve\n6,60,Finn\n",
    )
    .unwrap();
    let mut h = compare_tab(&a, &b);
    doc_mut(&mut h).setup.keys = vec![0];
    h.run_steps(2);
    run(&mut h);
    let table = h.get_by_label(TABLE_LABEL).rect();
    let cases = [
        (
            Status::Removed,
            2,
            "− Removed: only in A\nRow 3 of a.csv\nNo row of b.csv has id = 3.",
        ),
        (
            Status::Removed,
            5,
            "− Removed: left over in A\nRow 6 of a.csv\nid = 2 is on more rows of a.csv than of b.csv.",
        ),
        (
            Status::Added,
            4,
            "+ Added: only in B\nRow 5 of b.csv\nNo row of a.csv has id = 6.",
        ),
    ];
    for (status, row, want) in cases {
        let done = doc(&h).done.as_ref().unwrap();
        let pos = (0..done.view.len())
            .find(|&p| {
                let r = done.view.row(&done.comparison, p).unwrap();
                let at = if status == Status::Added {
                    r.b()
                } else {
                    r.a()
                };
                r.status() == status && at == Some(row)
            })
            .unwrap();
        let y = table.top() + HEADER_H + (pos as f32 + 0.5) * ROW_H;
        h.hover_at(egui::pos2(table.left() + 400.0, y));
        // Tooltips wait for the pointer to rest.
        h.run_steps(60);
        assert!(shown(&h, |t| t.starts_with(want)), "no tooltip: {want}");
    }
}
