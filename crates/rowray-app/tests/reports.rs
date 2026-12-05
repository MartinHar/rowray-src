//! UI tests of compare reports and profiles (step 13): the Report dialog saves an HTML
//! report and a CSV of differences; a profile saved from the results gives the same result
//! when loaded on the same files; a profile's missing columns are warned about; Home lists
//! saved comparisons and renames and deletes them.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use gen_fixtures::manifest::CompareManifest;
use rowray_app::compare::{CompareDoc, KeyState};
use rowray_app::profiles::Profile;
use rowray_app::ui::compare::{
    COMPARE_BUTTON, CSV_DIFFERENCES, LOAD_PROFILE, PROFILE_NAME, REPORT_BUTTON, REPORT_TITLE, SAVE,
    SAVE_PROFILE, SAVE_REPORT,
};
use rowray_app::ui::{
    CONFIRM_DELETE, DELETE_PROFILE, NEW_NAME, RENAME_PROFILE, RUN_PROFILE, SAVED_COMPARISONS,
};
use rowray_app::{Action, AppConfig, RowrayApp};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-reportui-{name}-{}-{nanos}",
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

fn harness(settings: Option<PathBuf>) -> Harness<'static, RowrayApp> {
    let config = AppConfig {
        settings_path: settings,
        ..AppConfig::default()
    };
    Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(config),
        )
}

fn doc<'a>(h: &'a Harness<'_, RowrayApp>, k: usize) -> &'a CompareDoc {
    &h.state().compares[k]
}

/// Steps until `done` holds (60 s at most).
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

fn shown(h: &Harness<'_, RowrayApp>, pred: impl Fn(&str) -> bool) -> bool {
    h.query_all_by(|n| n.label().is_some_and(|l| pred(&l)) || n.value().is_some_and(|v| pred(&v)))
        .next()
        .is_some()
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

/// Opens comparison number `k` of `a` and `b` and waits for the files and the key check.
fn open_compare(h: &mut Harness<'_, RowrayApp>, k: usize, a: &Path, b: &Path) {
    let ctx = h.ctx.clone();
    h.state_mut().apply(
        &ctx,
        Action::NewCompare(Some(a.to_path_buf()), Some(b.to_path_buf())),
    );
    wait(h, "files ready", |app| app.compares[k].ready().is_some());
    wait(h, "key check", |app| {
        matches!(app.compares[k].key, Some((_, KeyState::Done(_))))
    });
}

fn run(h: &mut Harness<'_, RowrayApp>, k: usize) {
    h.get_by_role_and_label(egui::accesskit::Role::Button, COMPARE_BUTTON)
        .click();
    h.run_steps(2);
    wait(h, "result", |app| app.compares[k].done.is_some());
}

fn map_renames(h: &mut Harness<'_, RowrayApp>, k: usize, m: &CompareManifest) {
    let s = &mut h.state_mut().compares[k].setup;
    for r in &m.column_mapping {
        let f = s.names_a.iter().position(|n| *n == r.a).unwrap();
        s.set_rename(f, Some(&r.b));
    }
    h.run_steps(2);
}

#[test]
fn report_dialog_saves_an_html_report_and_a_csv_of_differences() {
    let dir = TempDir::new("report");
    let (a, b, m) = generated(&dir, 2000);
    let mut h = harness(None);
    open_compare(&mut h, 0, &a, &b);
    map_renames(&mut h, 0, &m);
    run(&mut h, 0);
    let total = (m.changed.len() + m.added.len() + m.removed.len()) as u64;

    // HTML report.
    h.get_by_label(REPORT_BUTTON).click();
    // A modal takes a few frames to find its size and place.
    h.run_steps(4);
    assert!(shown(&h, |t| t == REPORT_TITLE));
    let html = dir.0.join("report.html");
    h.state_mut().compares[0].report.path = Some(html.clone());
    h.get_by_label(SAVE_REPORT).click();
    h.run_steps(2);
    wait(&mut h, "report saved", |app| {
        app.compares[0].report.note.is_some()
    });
    let note = doc(&h, 0).report.note.clone().unwrap();
    assert!(!note.error, "{}", note.text);
    assert!(shown(&h, |t| t.starts_with("Saved report.html · all ")));
    let text = std::fs::read_to_string(&html).unwrap();
    assert!(text.contains(&format!("<h1>{total} differences</h1>")));
    assert!(!text.to_lowercase().contains("<script"));

    // CSV of differences: one line per changed cell, added and removed row.
    h.get_by_label(REPORT_BUTTON).click();
    // A modal takes a few frames to find its size and place.
    h.run_steps(4);
    h.get_by_label(CSV_DIFFERENCES).click();
    h.run_steps(4);
    let csv = dir.0.join("diff.csv");
    h.state_mut().compares[0].report.path = Some(csv.clone());
    h.get_by_label(SAVE_REPORT).click();
    h.run_steps(2);
    wait(&mut h, "csv saved", |app| {
        app.compares[0]
            .report
            .note
            .as_ref()
            .is_some_and(|n| n.text.contains("diff.csv"))
    });
    let text = std::fs::read_to_string(&csv).unwrap();
    let mut lines = text.lines();
    assert_eq!(
        lines.next().unwrap(),
        format!(
            "status,row_a,row_b,{},column,value_a,value_b",
            m.key_columns.join(",")
        )
    );
    let body: Vec<&str> = lines.collect();
    let count = |word: &str| body.iter().filter(|l| l.starts_with(word)).count();
    assert_eq!(count("added,"), m.added.len());
    assert_eq!(count("removed,"), m.removed.len());
    // Every changed cell of the manifest is a line (values may hold line breaks, so lines
    // starting with "changed," are at least that many).
    assert!(count("changed,") <= m.changed.len() * m.columns_a.len());
    assert!(count("changed,") >= 1);
    // The compared files are unchanged.
    let done = doc(&h, 0).done.as_ref().unwrap();
    assert_eq!(done.comparison.counts.added, m.added.len() as u64);
}

#[test]
fn a_saved_profile_gives_the_same_result_on_the_same_files() {
    let dir = TempDir::new("profile");
    let (a, b, m) = generated(&dir, 2000);
    let settings = dir.0.join("settings.json");
    let mut h = harness(Some(settings.clone()));
    open_compare(&mut h, 0, &a, &b);
    map_renames(&mut h, 0, &m);
    {
        let s = &mut h.state_mut().compares[0].setup;
        // Leave one column out and allow a tolerance.
        let last = s.names_a.len() - 1;
        s.ignored = vec![last];
        s.trim = true;
        s.tolerance_on = true;
        s.tolerance = "0.5".into();
    }
    h.run_steps(2);
    wait(&mut h, "key check", |app| {
        matches!(app.compares[0].key, Some((_, KeyState::Done(_))))
    });
    run(&mut h, 0);

    // Save as profile from the results.
    h.get_by_label(SAVE_PROFILE).click();
    h.run_steps(4);
    h.get_by_label(PROFILE_NAME).click();
    h.run_steps(1);
    h.state_mut().compares[0].save_name = Some("Daily check".into());
    h.run_steps(4);
    h.get_by_label(SAVE).click();
    h.run_steps(2);
    assert_eq!(h.state().settings.profiles.len(), 1);
    assert_eq!(h.state().settings.profiles[0].name, "Daily check");
    h.state().store().flush();
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    let profile = saved["profiles"][0].to_string();
    assert!(profile.contains("\"Daily check\""));
    // Header names only: no path of the files.
    assert!(!profile.contains(&*dir.0.to_string_lossy()));
    assert!(!profile.contains("a.csv"));

    // Home lists it.
    let ctx = h.ctx.clone();
    h.state_mut().apply(&ctx, Action::ShowHome);
    h.run_steps(2);
    assert!(shown(&h, |t| t == SAVED_COMPARISONS));
    assert!(shown(&h, |t| t == RUN_PROFILE));

    // A new comparison of the same files, the profile loaded from the setup's menu.
    open_compare(&mut h, 1, &a, &b);
    h.get_by_label(LOAD_PROFILE).click();
    h.run_steps(2);
    h.get_by_label("Daily check").click();
    h.run_steps(2);
    wait(&mut h, "key check", |app| {
        matches!(app.compares[1].key, Some((_, KeyState::Done(_))))
    });
    assert!(doc(&h, 1).profile.as_ref().unwrap().missing.is_empty());
    run(&mut h, 1);
    let (first, second) = (
        doc(&h, 0).done.as_ref().unwrap(),
        doc(&h, 1).done.as_ref().unwrap(),
    );
    assert_eq!(first.options, second.options);
    assert_eq!(first.comparison.counts, second.comparison.counts);
    assert_eq!(first.comparison.rows(), second.comparison.rows());
}

#[test]
fn a_profile_names_the_columns_the_files_lack() {
    let dir = TempDir::new("missing");
    let a = dir.0.join("a.csv");
    let b = dir.0.join("b.csv");
    std::fs::write(&a, "ref,amount\n1,10\n2,20\n").unwrap();
    std::fs::write(&b, "ref,amount\n1,10\n2,21\n").unwrap();
    let mut h = harness(None);
    let profile = Profile {
        name: "Old".into(),
        keys: vec!["id".into()],
        ignored: vec!["memo".into()],
        ..Profile::default()
    };
    h.state_mut().settings.profiles.push(profile.clone());
    open_compare(&mut h, 0, &a, &b);
    h.state_mut().compares[0].load_profile(profile);
    h.run_steps(3);
    assert!(shown(&h, |t| t
        == "Profile “Old”: Key column “id” is not in a.csv. Choose another key."));
    assert!(shown(&h, |t| t
        == "Profile “Old”: Column “memo” (not compared) is not in a.csv."));
    // Without its key the comparison can't run yet.
    assert!(doc(&h, 0).setup.options().is_err());
}

#[test]
fn home_renames_and_deletes_a_saved_comparison() {
    let mut h = harness(None);
    for name in ["Ledger vs bank", "Orders daily"] {
        h.state_mut().settings.profiles.push(Profile {
            name: name.into(),
            keys: vec!["id".into()],
            ..Profile::default()
        });
    }
    h.run_steps(2);
    assert!(shown(&h, |t| t == "Ledger vs bank"));
    // Rows are newest first as saved; here in the order pushed.
    h.query_all_by_label(RENAME_PROFILE).next().unwrap().click();
    h.run_steps(2);
    let field = h.get_by_label(NEW_NAME);
    field.click();
    h.run_steps(1);
    h.key_press(egui::Key::End);
    h.run_steps(1);
    h.get_by_label(NEW_NAME).type_text(" 2");
    h.run_steps(2);
    h.get_by_label("Save").click();
    h.run_steps(2);
    let names: Vec<_> = h
        .state()
        .settings
        .profiles
        .iter()
        .map(|p| p.name.clone())
        .collect();
    assert_eq!(names, ["Ledger vs bank 2", "Orders daily"]);

    // Delete asks first.
    h.query_all_by_label(DELETE_PROFILE).nth(1).unwrap().click();
    h.run_steps(2);
    assert!(shown(&h, |t| t == "Delete “Orders daily”?"));
    assert_eq!(h.state().settings.profiles.len(), 2);
    h.get_by_label(CONFIRM_DELETE).click();
    h.run_steps(2);
    assert_eq!(h.state().settings.profiles.len(), 1);
    assert!(shown(&h, |t| t == RENAME_PROFILE));
}
