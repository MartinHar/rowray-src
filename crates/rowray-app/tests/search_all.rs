//! UI tests of the search in all open files window (DECISIONS 036): Cmd/Ctrl+Shift+F and
//! the menu item open it, one search runs in every file tab (the tabs not shown too), the
//! results are grouped by file, a click shows the file and moves to the cell, a bad regex
//! starts nothing, files still being counted are searched once counted, comparison tabs
//! and files that couldn't be opened are named as not searched.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::grid::search::Phase;
use rowray_app::open_file::FileState;
use rowray_app::search_all::FileStatus;
use rowray_app::settings::{LayoutChoice, ThemeChoice};
use rowray_app::ui::grid::calm_search::SEARCH_OPTIONS;
use rowray_app::ui::grid::{HISTORY, SEARCH_ALL_ITEM};
use rowray_app::ui::search_all::FIELD;
use rowray_app::{Action, AppConfig, RowrayApp};
use rowray_core::stats::CellRef;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-search-all-{name}-{}-{nanos}",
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

fn all_ready(app: &RowrayApp) -> bool {
    app.files
        .iter()
        .all(|f| matches!(f.state, FileState::Ready { .. } | FileState::Failed { .. }))
}

fn all_done(app: &RowrayApp) -> bool {
    app.search_all.ran().is_some() && !app.search_all.is_running(&app.files)
}

/// Two files: `needle` twice in the first, three times in the second.
fn two_files(dir: &TempDir) -> Vec<PathBuf> {
    vec![
        dir.file("a.csv", b"id,name\n1,needle\n2,hay\n3,needle\n"),
        dir.file(
            "b.csv",
            b"key,v1,v2\nx,needle,hay\ny,hay,needle\nz,needle,needle x\n",
        ),
    ]
}

/// Opens the window with the shortcut, types `text` and presses Enter.
fn search_all(h: &mut Harness<'_, RowrayApp>, text: &str) {
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::F);
    h.run_steps(2);
    assert!(h.state().search_all.open);
    h.get_by_label(FIELD).type_text(text);
    // Steps, not `run`: a file still being counted keeps the UI repainting.
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(2);
}

#[test]
fn searches_every_tab_and_jumps_to_a_match() {
    let dir = TempDir::new("two");
    let mut h = harness(AppConfig {
        files: two_files(&dir),
        ..AppConfig::default()
    });
    wait(&mut h, "indexed", all_ready);
    // The second file is shown; the first tab is not drawn while the search runs.
    let (a, b) = (h.state().files[0].id, h.state().files[1].id);
    assert_eq!(h.state().active, Some(b));
    search_all(&mut h, "needle");
    wait(&mut h, "search done", all_done);

    let app = h.state();
    assert_eq!(app.search_all.count(&app.files[0]), 2);
    assert_eq!(app.search_all.count(&app.files[1]), 4);
    for f in &app.files {
        assert_eq!(app.search_all.status(f), FileStatus::Done);
        // Each tab holds the search as its own.
        assert_eq!(f.grid.search.text, "needle");
        assert_eq!(f.grid.search.results().map(|r| r.phase), Some(Phase::Done));
    }
    h.get_by_label_contains("6 matching cells in 2 of 2 files");
    h.get_by_label_contains("Fold a.csv");

    // The second match of a.csv: row 3, column name (b.csv folded: it has a row 3 too).
    h.get_by_label_contains("Fold b.csv").click();
    h.run();
    h.get_by_label_contains("Row 3 ").click();
    h.run_steps(4);
    let app = h.state();
    assert_eq!(app.active, Some(a));
    let g = &app.files[0].grid;
    let (row, pos) = g.cursor.expect("cursor on the match");
    assert_eq!(
        CellRef {
            row,
            field: g.layout.visible()[pos]
        },
        CellRef { row: 2, field: 1 }
    );
    assert_eq!(g.search.results().and_then(|r| r.current), Some(1));
    // The window stays open.
    assert!(app.search_all.open);
}

#[test]
fn a_file_group_folds() {
    let dir = TempDir::new("fold");
    let mut h = harness(AppConfig {
        files: two_files(&dir),
        ..AppConfig::default()
    });
    wait(&mut h, "indexed", all_ready);
    search_all(&mut h, "needle");
    wait(&mut h, "search done", all_done);
    // Match lines end with the cell; the first file's (never shown) by column name.
    assert_eq!(h.query_all_by_label_contains("needle").count(), 6);
    assert_eq!(h.query_all_by_label_contains("name ").count(), 2);
    h.get_by_label_contains("Fold b.csv").click();
    h.run();
    assert_eq!(h.query_all_by_label_contains("needle").count(), 2);
    h.get_by_label_contains("Unfold b.csv").click();
    h.run();
    assert_eq!(h.query_all_by_label_contains("needle").count(), 6);
}

#[test]
fn an_invalid_regex_starts_nothing() {
    let dir = TempDir::new("regex");
    let mut h = harness(AppConfig {
        files: two_files(&dir),
        ..AppConfig::default()
    });
    wait(&mut h, "indexed", all_ready);
    h.state_mut()
        .apply(&egui::Context::default(), Action::SearchAll);
    h.state_mut().search_all.mode = rowray_core::SearchMode::Regex;
    h.run();
    h.get_by_label(FIELD).type_text("(unclosed");
    h.run();
    h.key_press(Key::Enter);
    h.run();
    let app = h.state();
    assert!(app.search_all.error.is_some());
    assert!(app.search_all.ran().is_none());
    assert!(app.files.iter().all(|f| f.grid.search.jobs_started == 0));
    h.get_by_label_contains("isn't valid");
}

#[test]
fn files_still_counted_are_searched_once_counted() {
    let dir = TempDir::new("wait");
    let mut csv = String::from("id,note\n");
    for i in 0..3000 {
        csv.push_str(&format!(
            "{i},{}\n",
            if i == 2500 { "late one" } else { "x" }
        ));
    }
    let hold = Arc::new(AtomicBool::new(true));
    let mut h = harness(AppConfig {
        files: vec![dir.file("w.csv", csv.as_bytes())],
        hold_indexing: Some(Arc::clone(&hold)),
        ..AppConfig::default()
    });
    wait(&mut h, "first rows", |app| {
        matches!(
            app.files.first().map(|f| &f.state),
            Some(FileState::Indexing { .. })
        )
    });
    search_all(&mut h, "late");
    assert_eq!(
        h.state().search_all.status(&h.state().files[0]),
        FileStatus::Waiting
    );
    h.get_by_label_contains("searching once the rows are counted");
    hold.store(false, Ordering::Relaxed);
    wait(&mut h, "search done", |app| {
        app.search_all.status(&app.files[0]) == FileStatus::Done
    });
    assert_eq!(h.state().search_all.count(&h.state().files[0]), 1);
}

#[test]
fn what_is_not_searched_is_named() {
    let dir = TempDir::new("named");
    let mut files = two_files(&dir);
    files.push(dir.0.join("missing.csv"));
    let mut h = harness(AppConfig {
        files: files.clone(),
        ..AppConfig::default()
    });
    wait(&mut h, "opened", all_ready);
    h.state_mut().apply(
        &egui::Context::default(),
        Action::NewCompare(Some(files[0].clone()), Some(files[1].clone())),
    );
    h.run();
    search_all(&mut h, "needle");
    wait(&mut h, "search done", all_done);
    let app = h.state();
    assert_eq!(app.search_all.status(&app.files[2]), FileStatus::NotOpened);
    h.get_by_label_contains("6 matching cells in 2 of 3 files");
    h.get_by_label_contains("couldn't be opened: not searched");
    h.get_by_label_contains("Comparison tabs aren't searched.");
}

#[test]
fn the_search_menu_opens_the_window_with_the_tab_search() {
    let dir = TempDir::new("menu");
    let mut h = harness(AppConfig {
        files: two_files(&dir),
        ..AppConfig::default()
    });
    wait(&mut h, "indexed", all_ready);
    h.state_mut().files[1].grid.search.text = "hay".into();
    h.state_mut().files[1].grid.search.match_case = true;
    h.run();
    h.get_by_label(HISTORY).click();
    h.run();
    h.get_by_label_contains(SEARCH_ALL_ITEM).click();
    h.run_steps(3);
    let sa = &h.state().search_all;
    assert!(sa.open);
    assert_eq!(sa.text, "hay");
    assert!(sa.match_case);
}

#[test]
fn native_calm_search_options_open_the_window() {
    let dir = TempDir::new("calm");
    let mut h = harness(AppConfig {
        files: two_files(&dir),
        ..AppConfig::default()
    });
    let ctx = h.ctx.clone();
    h.state_mut()
        .apply(&ctx, Action::SetLayout(LayoutChoice::NativeCalm));
    wait(&mut h, "indexed", all_ready);
    h.get_by_label(SEARCH_OPTIONS).click();
    h.run();
    h.get_by_label_contains(SEARCH_ALL_ITEM).click();
    h.run_steps(3);
    assert!(h.state().search_all.open);
}

/// Renders the window in both layouts, light and dark (`target/ui-audit/search-all-*.png`).
#[test]
#[ignore = "renders PNGs for a design review"]
fn audit_screens() {
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-audit");
    std::fs::create_dir_all(&out).unwrap();
    let dir = TempDir::new("audit");
    let mut files = two_files(&dir);
    let mut big = String::from("order_id,customer,account_id,amount\n");
    for i in 0..400 {
        let acc = if i % 37 == 0 {
            "ACC-10442"
        } else {
            "ACC-20001"
        };
        big.push_str(&format!("{i},Customer {i},{acc},{}.50\n", i * 3));
    }
    files.insert(0, dir.file("orders.csv", big.as_bytes()));
    files.push(dir.0.join("missing.csv"));
    for (layout, name) in [
        (LayoutChoice::SplitDesk, "desk"),
        (LayoutChoice::NativeCalm, "calm"),
    ] {
        for (theme, t) in [(ThemeChoice::Light, "light"), (ThemeChoice::Dark, "dark")] {
            let mut h = Harness::builder()
                .with_size(egui::vec2(1280.0, 800.0))
                .with_pixels_per_point(1.5)
                .with_theme(if t == "light" {
                    egui::Theme::Light
                } else {
                    egui::Theme::Dark
                })
                .with_os(egui::os::OperatingSystem::Mac)
                .with_render_cursor(false)
                .wgpu()
                .build_ui_state(
                    |ui, app: &mut RowrayApp| app.show(ui),
                    RowrayApp::new(AppConfig {
                        files: files.clone(),
                        fonts: Some(rowray_app::fonts::system()),
                        ..AppConfig::default()
                    }),
                );
            let ctx = h.ctx.clone();
            h.state_mut().apply(&ctx, Action::SetTheme(theme));
            h.state_mut().apply(&ctx, Action::SetLayout(layout));
            wait(&mut h, "indexed", all_ready);
            let first = h.state().files[0].id;
            h.state_mut().apply(&ctx, Action::Select(first));
            h.run_steps(3);
            search_all(&mut h, "needle|ACC-10442");
            h.state_mut().search_all.mode = rowray_core::SearchMode::Regex;
            h.key_press(Key::Enter);
            wait(&mut h, "search done", all_done);
            h.get_by_label_contains("Row 38 ").click();
            // The tab's own results list too (same lines).
            h.state_mut().files[0].grid.search.list_open = true;
            h.run_steps(8);
            let path = out.join(format!("search-all-{name}-{t}.png"));
            h.render().unwrap().save(&path).unwrap();
            eprintln!("wrote {}", path.display());
        }
    }
}
