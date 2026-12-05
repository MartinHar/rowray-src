//! UI tests of search (step 08): type and Enter, counts equal the manifest, F3 / Shift+F3
//! and wrapping, highlights, the results list, the options, an invalid regex, Stop,
//! search while rows are still counted, and the history.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::grid::GridState;
use rowray_app::grid::search::{Mark, Phase};
use rowray_app::open_file::FileState;
use rowray_app::ui::grid::{
    CLEAR_HISTORY, HISTORY, MATCH_CASE, NEXT, PREVIOUS, REGEX, RESULTS, SEARCH_HINT, STOP_SEARCH,
    WHOLE_WORD,
};
use rowray_app::{AppConfig, RowrayApp};
use rowray_core::stats::CellRef;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-search-ui-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn harness(config: AppConfig) -> Harness<'static, RowrayApp> {
    Harness::builder()
        .with_size(egui::vec2(1400.0, 800.0))
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(config),
        )
}

fn wait(h: &mut Harness<'_, RowrayApp>, what: &str, done: impl Fn(&RowrayApp) -> bool) {
    let start = Instant::now();
    while !done(h.state()) {
        assert!(start.elapsed() < Duration::from_secs(60), "{what}");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_steps(2);
}

fn ready(app: &RowrayApp) -> bool {
    app.files
        .first()
        .is_some_and(|f| matches!(f.state, FileState::Ready { .. }))
}

/// The app with `path` open and fully indexed.
fn open(path: PathBuf) -> Harness<'static, RowrayApp> {
    let mut h = harness(AppConfig {
        files: vec![path],
        ..AppConfig::default()
    });
    wait(&mut h, "indexed", ready);
    h
}

fn grid<'a>(h: &'a Harness<'_, RowrayApp>) -> &'a GridState {
    &h.state().files[0].grid
}

fn search_done(app: &RowrayApp) -> bool {
    app.files[0]
        .grid
        .search
        .results()
        .is_some_and(|r| r.phase == Phase::Done)
}

/// Types `text` in the search field and presses Enter; waits for the whole search.
fn search_for(h: &mut Harness<'_, RowrayApp>, text: &str) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run_steps(2);
    h.get_by_label(SEARCH_HINT).type_text(text);
    h.run();
    h.key_press(Key::Enter);
    h.run();
    wait(h, "search done", search_done);
}

fn count(h: &Harness<'_, RowrayApp>) -> u64 {
    grid(h).search.results().map_or(0, |r| r.count)
}

fn hits(h: &Harness<'_, RowrayApp>) -> Vec<CellRef> {
    grid(h)
        .search
        .results()
        .map(|r| r.hits.clone())
        .unwrap_or_default()
}

/// The cursor as (row, field).
fn at(h: &Harness<'_, RowrayApp>) -> CellRef {
    let g = grid(h);
    let (row, pos) = g.cursor.unwrap();
    CellRef {
        row,
        field: g.layout.visible()[pos],
    }
}

#[test]
fn counts_equal_the_manifest_and_moves_wrap() {
    let dir = TempDir::new("tx");
    let path = dir.0.join("tx.csv");
    let m =
        gen_fixtures::transactions::generate(&path, 2 << 20, gen_fixtures::DEFAULT_SEED).unwrap();
    let common = m
        .needles
        .iter()
        .find(|n| n.needle == "needle_common")
        .unwrap();
    let mut h = open(path);
    search_for(&mut h, "needle_common");
    assert_eq!(count(&h), common.cells_case_insensitive);
    h.get_by_label_contains(&format!(
        "1 of {} matching cells",
        common.cells_case_insensitive
    ));
    let all = hits(&h);
    // The first match is current, under the cursor, highlighted.
    assert_eq!(at(&h), all[0]);
    assert_eq!(
        grid(&h).search.mark(all[0].row, all[0].field),
        Mark::Current
    );
    assert_eq!(grid(&h).search.mark(all[1].row, all[1].field), Mark::Hit);
    // F3, Enter in the field, the Next button: forward; Shift+F3 back.
    h.key_press(Key::F3);
    h.run_steps(2);
    assert_eq!(at(&h), all[1]);
    h.get_by_label(NEXT).click();
    h.run_steps(2);
    assert_eq!(at(&h), all[2]);
    h.key_press_modifiers(Modifiers::SHIFT, Key::F3);
    h.run_steps(2);
    assert_eq!(at(&h), all[1]);
    h.get_by_label(PREVIOUS).click();
    h.run_steps(2);
    h.get_by_label(PREVIOUS).click();
    h.run_steps(2);
    // Past the first: the last, with a note.
    assert_eq!(at(&h), *all.last().unwrap());
    h.get_by_label_contains("Continued from the bottom");
    h.key_press(Key::F3);
    h.run_steps(2);
    assert_eq!(at(&h), all[0]);
    h.get_by_label_contains("Continued from the top");
    // Enter in the field (the search unchanged): next; Shift+Enter: back.
    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert_eq!(at(&h), all[1]);
    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::SHIFT, Key::Enter);
    h.run_steps(2);
    assert_eq!(at(&h), all[0]);

    // Match case: fewer; whole word: the same (the needle is a word of its own).
    h.get_by_label(MATCH_CASE).click();
    h.run();
    wait(&mut h, "case search", search_done);
    assert_eq!(count(&h), common.cells);
    h.get_by_label(WHOLE_WORD).click();
    h.run();
    wait(&mut h, "word search", search_done);
    assert_eq!(count(&h), common.cells);

    // One column: the note column has them all; another has none.
    let note = m.columns.iter().position(|c| c == "note").unwrap();
    for (column, want) in [(note, common.cells), (0, 0)] {
        h.state_mut().files[0].grid.search.column = Some(column);
        h.key_press_modifiers(Modifiers::COMMAND, Key::F);
        h.run_steps(2);
        h.key_press(Key::Enter);
        h.run();
        wait(&mut h, "column search", search_done);
        assert_eq!(count(&h), want, "column {column}");
    }
    let history = h.state().search_history.items();
    assert_eq!(history.first().map(String::as_str), Some("needle_common"));
}

#[test]
fn results_list_jumps_to_a_cell() {
    let dir = TempDir::new("list");
    let mut csv = String::from("id,name,note\n");
    for i in 0..500 {
        let note = if i % 50 == 7 {
            "has the key here"
        } else {
            "plain"
        };
        csv.push_str(&format!("{i},n{i},{note}\n"));
    }
    let mut h = open(dir.file("l.csv", csv.as_bytes()));
    search_for(&mut h, "key");
    assert_eq!(count(&h), 10);
    h.get_by_label(RESULTS).click();
    h.run_steps(2);
    // Lines show the row and the text around the match.
    let line = h.get_by_label_contains("Row 108");
    line.click();
    h.run_steps(2);
    assert_eq!(at(&h), CellRef { row: 107, field: 2 });
    assert_eq!(grid(&h).search.results().unwrap().current, Some(2));
    assert_eq!(grid(&h).scroll_to, None, "scrolled into view");
}

#[test]
fn invalid_regex_shows_a_message() {
    let dir = TempDir::new("regex");
    let mut h = open(dir.file("r.csv", b"a,b\n1,x(y\n2,abc\n"));
    h.get_by_label(REGEX).click();
    h.run();
    search_for_text_only(&mut h, "(abc");
    h.get_by_label_contains("This regular expression isn't valid: unclosed group.");
    assert!(grid(&h).search.results().is_none());
    // Plain text: the same characters are fine.
    h.get_by_label(REGEX).click();
    h.run();
    wait(&mut h, "plain search", search_done);
    assert_eq!(count(&h), 0);
    // A valid regex: the option change searches again.
    h.state_mut().files[0].grid.search.text = r"^x\(y$".into();
    h.get_by_label(REGEX).click();
    h.run();
    wait(&mut h, "regex search", search_done);
    assert_eq!(count(&h), 1);
}

/// Types and presses Enter without waiting for results (there may be none).
fn search_for_text_only(h: &mut Harness<'_, RowrayApp>, text: &str) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run_steps(2);
    h.get_by_label(SEARCH_HINT).type_text(text);
    h.run_steps(1);
    h.key_press(Key::Enter);
    h.run_steps(2);
}

#[test]
fn stop_keeps_what_was_found() {
    let dir = TempDir::new("stop");
    let path = dir.0.join("tx.csv");
    gen_fixtures::transactions::generate(&path, 24 << 20, gen_fixtures::DEFAULT_SEED).unwrap();
    let mut h = open(path);
    h.get_by_label(REGEX).click();
    h.run();
    search_for_text_only(&mut h, r"\w+\s\w+\s\w+");
    assert!(matches!(
        grid(&h).search.results().map(|r| r.phase),
        Some(Phase::Running(_))
    ));
    // Frames keep coming while it runs.
    let t = Instant::now();
    h.run_steps(3);
    assert!(t.elapsed() < Duration::from_secs(2));
    h.get_by_label(STOP_SEARCH).click();
    h.run_steps(2);
    let r = grid(&h).search.results().unwrap();
    assert_eq!(r.phase, Phase::Stopped);
    h.get_by_label_contains("not every row was searched");
}

#[test]
fn search_waits_for_the_row_count() {
    let dir = TempDir::new("wait");
    let mut csv = String::from("id,note\n");
    for i in 0..3000 {
        csv.push_str(&format!(
            "{i},{}\n",
            if i == 2500 { "late one" } else { "x" }
        ));
    }
    let path = dir.file("w.csv", csv.as_bytes());
    let hold = Arc::new(AtomicBool::new(true));
    let mut h = harness(AppConfig {
        files: vec![path],
        hold_indexing: Some(Arc::clone(&hold)),
        ..AppConfig::default()
    });
    wait(&mut h, "first rows", |app| {
        matches!(
            app.files.first().map(|f| &f.state),
            Some(FileState::Indexing { .. })
        )
    });
    search_for_text_only(&mut h, "late");
    assert!(grid(&h).search.pending);
    h.get_by_label_contains("Searching once the rows are counted");
    hold.store(false, Ordering::Relaxed);
    wait(&mut h, "indexed", ready);
    wait(&mut h, "search done", search_done);
    assert_eq!(count(&h), 1);
    assert_eq!(
        at(&h),
        CellRef {
            row: 2500,
            field: 1
        }
    );
}

#[test]
fn history_fills_the_field_and_can_be_cleared() {
    let dir = TempDir::new("history");
    let settings = dir.0.join("settings.json");
    let mut h = harness(AppConfig {
        files: vec![dir.file("h.csv", b"a,b\nred,blue\ngreen,red\n")],
        settings_path: Some(settings.clone()),
        ..AppConfig::default()
    });
    wait(&mut h, "indexed", ready);
    search_for(&mut h, "red");
    // Kept while Rowray runs, never written to the settings file.
    assert_eq!(h.state().search_history.items(), ["red"]);
    h.state().store().flush();
    let saved = std::fs::read_to_string(&settings).unwrap();
    assert!(
        !saved.contains("\"red\"") && !saved.contains("search_history"),
        "{saved}"
    );
    assert_eq!(count(&h), 2);
    h.state_mut().files[0].grid.search.text = "zzz".into();
    h.run();
    h.get_by_label(HISTORY).click();
    h.run();
    h.get_by_label("red").click();
    h.run();
    wait(&mut h, "history search", search_done);
    assert_eq!(grid(&h).search.text, "red");
    assert_eq!(count(&h), 2);
    h.get_by_label(HISTORY).click();
    h.run();
    h.get_by_label(CLEAR_HISTORY).click();
    h.run_steps(2);
    assert!(h.state().search_history.items().is_empty());
}

/// Searches of the 1 GB reference file in the app. Run with
/// `cargo test --release -p rowray-app --test search -- --ignored --nocapture`.
#[test]
#[ignore = "needs the 1 GB fixture; timing"]
fn reference_file_search_keeps_frames_short() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data");
    let manifest: gen_fixtures::manifest::TransactionsManifest = serde_json::from_slice(
        &std::fs::read(root.join("transactions_1g.csv.manifest.json")).unwrap(),
    )
    .unwrap();
    let mut h = open(root.join("transactions_1g.csv"));
    for n in &manifest.needles {
        h.state_mut().files[0].grid.search.text.clear();
        h.key_press_modifiers(Modifiers::COMMAND, Key::F);
        h.run_steps(2);
        h.get_by_label(SEARCH_HINT).type_text(&n.needle);
        h.run_steps(1);
        let t0 = Instant::now();
        h.key_press(Key::Enter);
        let mut frames = Vec::new();
        let this = |app: &RowrayApp| {
            search_done(app) && app.files[0].grid.search.results().unwrap().query.text == n.needle
        };
        while !this(h.state()) {
            let t = Instant::now();
            h.step();
            frames.push(t.elapsed());
            std::thread::sleep(Duration::from_millis(2));
        }
        let took = t0.elapsed();
        let max = frames.iter().max().copied().unwrap_or_default();
        println!(
            "{}: {} cells in {took:?}, {} frames meanwhile, slowest {max:?}",
            n.needle,
            count(&h),
            frames.len()
        );
        assert_eq!(count(&h), n.cells_case_insensitive);
        assert!(took < Duration::from_secs(3), "{took:?}");
        assert!(max < Duration::from_millis(16), "{max:?}");
        // Jumping through the results stays quick too.
        let t = Instant::now();
        for _ in 0..20 {
            h.key_press(Key::F3);
            h.step();
        }
        println!("20 × F3 in {:?}", t.elapsed());
    }
}
