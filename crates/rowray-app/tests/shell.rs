//! UI tests of the app shell (step 05): open, switch, close (no leaks), recent files, drag
//! and drop, overrides, cancel, the Reload banner and the theme.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::open_file::FileState;
use rowray_app::settings::{SettingsStore, ThemeChoice};
use rowray_app::ui::{CANCEL_LABEL, DELIMITER_LABEL, HOME_TAB, RECENT_HEADING, RELOAD_LABEL};
use rowray_app::{Action, AppConfig, EMPTY_HINT, MIN_WINDOW_SIZE, RowrayApp};
use rowray_core::{CsvSource, OpenOptions};

/// A folder removed at the end of the test.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-shell-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(p.join("conv")).unwrap();
        TempDir(p)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn config(&self, files: Vec<PathBuf>) -> AppConfig {
        AppConfig {
            settings_path: Some(self.settings()),
            temp_dir: Some(self.conv()),
            files,
            ..AppConfig::default()
        }
    }

    fn settings(&self) -> PathBuf {
        self.0.join("config/settings.json")
    }

    fn conv(&self) -> PathBuf {
        self.0.join("conv")
    }

    /// Converted copies (and their lock files) in the temp folder.
    fn copies(&self) -> usize {
        std::fs::read_dir(self.conv())
            .map(|d| d.count())
            .unwrap_or(0)
    }

    /// Waits until every converted copy is removed. The last `Arc` is gone before the
    /// copy's `Drop` has finished deleting, so this polls (10 s at most).
    fn wait_no_copies(&self) {
        let start = Instant::now();
        while self.copies() > 0 {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "converted copies left"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn harness(app: RowrayApp) -> Harness<'static, RowrayApp> {
    Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .build_ui_state(|ui, app: &mut RowrayApp| app.show(ui), app)
}

/// Runs frames until `done` holds (10 s at most).
fn wait(h: &mut Harness<'static, RowrayApp>, what: &str, done: impl Fn(&RowrayApp) -> bool) {
    let start = Instant::now();
    loop {
        h.step();
        if done(h.state()) {
            h.step();
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out: {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Waits until nothing holds the source any more (the worker let go).
fn wait_dropped(weak: &Weak<CsvSource>) {
    let start = Instant::now();
    while weak.upgrade().is_some() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "source still alive"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn all_ready(app: &RowrayApp) -> bool {
    !app.files.is_empty()
        && app
            .files
            .iter()
            .all(|f| matches!(f.state, FileState::Ready { .. }))
}

fn rows(app: &RowrayApp) -> Option<u64> {
    match &app.active_file()?.state {
        FileState::Ready { index, .. } => Some(index.row_count()),
        _ => None,
    }
}

fn csv(rows: usize) -> Vec<u8> {
    let mut s = String::from("id,name,amount\n");
    for i in 0..rows {
        s.push_str(&format!("{i:05},name {i},{}.50\n", i * 3));
    }
    s.into_bytes()
}

fn utf16le(text: &[u8]) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE];
    for u in std::str::from_utf8(text).unwrap().encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

fn apply(h: &mut Harness<'static, RowrayApp>, action: Action) {
    let ctx = h.ctx.clone();
    h.state_mut().apply(&ctx, action);
    h.step();
}

#[test]
fn empty_window_shows_drop_hint() {
    let dir = TempDir::new("empty");
    let mut h = harness(RowrayApp::new(dir.config(vec![])));
    h.run_steps(3);
    h.get_by_label(EMPTY_HINT);
    assert_eq!(MIN_WINDOW_SIZE, [900.0, 600.0]);
}

#[test]
fn open_switch_and_close() {
    let dir = TempDir::new("switch");
    let a = dir.file("a.csv", &csv(10));
    let b = dir.file("b.csv", &csv(25));
    let mut h = harness(RowrayApp::new(dir.config(vec![a.clone(), b.clone()])));
    wait(&mut h, "both indexed", all_ready);
    assert_eq!(h.state().files.len(), 2);
    assert_eq!(rows(h.state()), Some(25), "the last opened file is shown");

    // Switch by clicking the file in the sidebar.
    h.get_by_label("a.csv").click();
    h.run_steps(2);
    assert_eq!(rows(h.state()), Some(10));

    // Opening a file that is open switches to it.
    apply(&mut h, Action::Open(b.clone()));
    assert_eq!(h.state().files.len(), 2);
    assert_eq!(rows(h.state()), Some(25));

    // Cmd/Ctrl+W closes the shown file; the other one is shown.
    let weak_b = Arc::downgrade(h.state().active_file().unwrap().state.source().unwrap());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::W);
    h.run_steps(2);
    assert_eq!(h.state().files.len(), 1);
    assert_eq!(rows(h.state()), Some(10));
    wait_dropped(&weak_b);

    let weak_a = Arc::downgrade(h.state().active_file().unwrap().state.source().unwrap());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::W);
    h.run_steps(2);
    assert!(h.state().files.is_empty());
    assert!(h.state().active.is_none());
    wait_dropped(&weak_a);
    h.get_by_label(EMPTY_HINT);
}

/// Acceptance: several files open and close without leaks: every mapping is released and
/// every converted copy removed, also when closed while indexing.
#[test]
fn many_files_open_and_close_without_leaks() {
    let dir = TempDir::new("leaks");
    let hold = Arc::new(AtomicBool::new(false));
    let mut config = dir.config(vec![]);
    config.hold_indexing = Some(Arc::clone(&hold));
    let mut h = harness(RowrayApp::new(config));
    let paths: Vec<PathBuf> = (0..6)
        .map(|i| {
            let text = csv(50 + i);
            if i % 2 == 0 {
                dir.file(&format!("f{i}.csv"), &utf16le(&text))
            } else {
                dir.file(&format!("f{i}.csv"), &text)
            }
        })
        .collect();
    for round in 0..3 {
        // Odd rounds close while the jobs are held mid-way (Indexing).
        let mid_way = round % 2 == 1;
        hold.store(mid_way, Ordering::Relaxed);
        for p in &paths {
            apply(&mut h, Action::Open(p.clone()));
        }
        wait(&mut h, "all opened", |app| {
            app.files.len() == paths.len()
                && app.files.iter().all(|f| {
                    if mid_way {
                        matches!(f.state, FileState::Indexing { .. })
                    } else {
                        matches!(f.state, FileState::Ready { .. })
                    }
                })
        });
        assert_eq!(dir.copies(), 3 * 2, "3 converted copies + their lock files");
        let weak: Vec<_> = h
            .state()
            .files
            .iter()
            .map(|f| Arc::downgrade(f.state.source().unwrap()))
            .collect();
        let ids: Vec<u64> = h.state().files.iter().map(|f| f.id).collect();
        for id in ids {
            apply(&mut h, Action::Close(id));
        }
        assert!(h.state().files.is_empty());
        weak.iter().for_each(wait_dropped);
        dir.wait_no_copies();
    }
}

/// Acceptance: the UI stays responsive while a file indexes, and Cancel stops the job.
#[test]
fn ui_stays_responsive_and_cancel_works() {
    let dir = TempDir::new("cancel");
    let path = dir.file("big.csv", &utf16le(&csv(2000)));
    let hold = Arc::new(AtomicBool::new(true));
    let mut config = dir.config(vec![path]);
    config.hold_indexing = Some(Arc::clone(&hold));
    let mut h = harness(RowrayApp::new(config));
    wait(&mut h, "first rows", |app| {
        matches!(
            app.active_file().map(|f| &f.state),
            Some(FileState::Indexing { .. })
        )
    });
    // Frames keep coming while the job runs; the summary of the first rows shows.
    let mut slowest = Duration::ZERO;
    for _ in 0..20 {
        let t = Instant::now();
        h.step();
        slowest = slowest.max(t.elapsed());
    }
    assert!(
        slowest < Duration::from_millis(250),
        "slowest frame {slowest:?}"
    );
    h.get_by_label_contains("Counting rows");

    let weak = Arc::downgrade(h.state().active_file().unwrap().state.source().unwrap());
    h.get_by_label(CANCEL_LABEL).click();
    h.run_steps(2);
    assert!(matches!(
        h.state().active_file().unwrap().state,
        FileState::Cancelled
    ));
    wait_dropped(&weak);
    dir.wait_no_copies();

    // Open again finishes once the hold is released.
    hold.store(false, Ordering::Relaxed);
    h.get_by_label("Open again").click();
    wait(&mut h, "indexed", all_ready);
    assert_eq!(rows(h.state()), Some(2000));
}

#[test]
fn recent_files_survive_a_restart() {
    let dir = TempDir::new("recent");
    let a = dir.file("alpha.csv", &csv(3));
    let b = dir.file("beta.csv", &csv(4));
    let missing = dir.0.join("nothing.csv");
    {
        let mut h = harness(RowrayApp::new(dir.config(vec![
            a.clone(),
            b.clone(),
            missing,
        ])));
        wait(&mut h, "opened", |app| {
            app.files
                .iter()
                .filter(|f| matches!(f.state, FileState::Ready { .. }))
                .count()
                == 2
        });
        let failed = h.state().active_file().unwrap();
        assert!(
            matches!(&failed.state, FileState::Failed { message } if message.contains("was not found"))
        );
        h.get_by_label_contains("was not found");
        assert_eq!(h.state().settings.recent_files, vec![b.clone(), a.clone()]);
        h.state().store().flush();
    }

    // Restart: Recent lists both, newest first; a click opens.
    let mut h = harness(RowrayApp::new(dir.config(vec![])));
    h.run_steps(3);
    h.get_by_label(RECENT_HEADING);
    assert!(h.state().files.is_empty());
    h.get_by_label("alpha.csv").click();
    wait(&mut h, "alpha open", all_ready);
    assert_eq!(rows(h.state()), Some(3));
    assert_eq!(h.state().settings.recent_files[0], a);

    // A recent file that went missing: clear message, then remove it from Recent (Recent
    // is on the Home tab).
    std::fs::remove_file(&b).unwrap();
    h.get_by_label(HOME_TAB).click();
    h.run_steps(2);
    h.get_by_label("beta.csv").click();
    wait(&mut h, "beta failed", |app| {
        matches!(
            app.active_file().map(|f| &f.state),
            Some(FileState::Failed { .. })
        )
    });
    h.get_by_label("Remove from Recent").click();
    h.run_steps(2);
    assert_eq!(h.state().settings.recent_files, vec![a.clone()]);
    assert_eq!(h.state().files.len(), 1);

    apply(&mut h, Action::ClearRecent);
    h.state().store().flush();
    let saved = SettingsStore::new(Some(dir.settings())).load();
    assert!(saved.recent_files.is_empty());
}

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
fn dropped_files_open() {
    let dir = TempDir::new("drop");
    let a = dir.file("dropped.csv", &csv(7));
    let mut h = harness(RowrayApp::new(dir.config(vec![])));
    h.run_steps(2);
    h.input_mut()
        .dropped_files
        .push(Arc::new(Dropped(a.clone())));
    wait(&mut h, "dropped file indexed", all_ready);
    assert_eq!(rows(h.state()), Some(7));
    // In Recent, by its full path; shown in the sidebar.
    assert_eq!(h.state().settings.recent_files, vec![a]);
    h.get_by_label("dropped.csv");
}

#[test]
fn overrides_reopen_the_file() {
    let dir = TempDir::new("override");
    let p = dir.file("semi.csv", b"name;city\nAnn;Paris\nBo;Rome\n");
    let mut h = harness(RowrayApp::new(dir.config(vec![p])));
    wait(&mut h, "indexed", all_ready);
    let columns = |app: &RowrayApp| match &app.active_file().unwrap().state {
        FileState::Ready { index, .. } => index.expected_fields(),
        _ => 0,
    };
    assert_eq!(columns(h.state()), 2);
    // The status bar shows the detected delimiter in a combo box named by its label.
    let delimiter = |h: &Harness<'static, RowrayApp>| {
        h.get_by_role_and_label(egui::Role::ComboBox, DELIMITER_LABEL)
            .value()
            .unwrap_or_default()
    };
    assert_eq!(delimiter(&h), "Semicolon (auto)");

    let id = h.state().active.unwrap();
    let comma = OpenOptions {
        delimiter: Some(b','),
        ..OpenOptions::default()
    };
    apply(&mut h, Action::SetOptions(id, comma.clone()));
    wait(&mut h, "re-indexed", all_ready);
    assert_eq!(columns(h.state()), 1);
    assert_eq!(delimiter(&h), "Comma");
    assert_eq!(
        h.state().active_file().unwrap().options.delimiter,
        Some(b',')
    );

    let no_header = OpenOptions {
        has_header: Some(false),
        ..comma
    };
    apply(&mut h, Action::SetOptions(id, no_header));
    wait(&mut h, "re-indexed", all_ready);
    assert_eq!(rows(h.state()), Some(3), "the header row became a data row");
}

#[test]
fn changed_file_shows_reload_banner() {
    let dir = TempDir::new("changed");
    let p = dir.file("live.csv", &csv(5));
    let mut h = harness(RowrayApp::new(dir.config(vec![p.clone()])));
    wait(&mut h, "indexed", all_ready);
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&p, csv(9)).unwrap();
    // Checked every 2 s.
    wait(&mut h, "banner", |app| {
        app.active_file().unwrap().change.is_some()
    });
    h.get_by_label_contains("changed on disk");
    h.get_by_label(RELOAD_LABEL).click();
    wait(&mut h, "reloaded", all_ready);
    assert_eq!(rows(h.state()), Some(9));
    assert!(h.state().active_file().unwrap().change.is_none());
}

#[test]
fn theme_choice_is_applied_and_saved() {
    let dir = TempDir::new("theme");
    let mut h = harness(RowrayApp::new(dir.config(vec![])));
    h.run_steps(2);
    apply(&mut h, Action::SetTheme(ThemeChoice::Dark));
    assert_eq!(
        h.ctx.options(|o| o.theme_preference),
        egui::ThemePreference::Dark
    );
    assert!((h.ctx.theme() == egui::Theme::Dark));
    apply(&mut h, Action::SetTheme(ThemeChoice::Light));
    assert!(!(h.ctx.theme() == egui::Theme::Dark));
    h.state().store().flush();
    assert_eq!(
        SettingsStore::new(Some(dir.settings())).load().theme,
        ThemeChoice::Light
    );
    // A restart starts in the saved theme.
    let mut h = harness(RowrayApp::new(dir.config(vec![])));
    h.run_steps(2);
    assert_eq!(
        h.ctx.options(|o| o.theme_preference),
        egui::ThemePreference::Light
    );
}
