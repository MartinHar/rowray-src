//! UI tests of the Native Calm layout (DECISIONS 025): switching layout from Settings, the
//! sidebar, the mode switch, the column inspector, the start screen and the side-by-side
//! compare results. Clicks go through the real widgets.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use rowray_app::compare::KeyState;
use rowray_app::grid::search::Phase;
use rowray_app::grid::{Page, TotalsStatus};
use rowray_app::open_file::FileState;
use rowray_app::settings::LayoutChoice;
use rowray_app::ui::calm::{
    CHECKS_MODE, COMPARE_MODE, COMPARE_TWO, EXPORT_BUTTON, GROUP_MODE, RULES_MODE, START_HEADING,
    VIEW_MODE,
};
use rowray_app::ui::compare::{COMPARE_BUTTON, ONE_TABLE, SIDE_BY_SIDE};
use rowray_app::ui::grid::{CLOSE_INSPECTOR, INSPECTOR_LABEL, PICK_A_COLUMN, SORT_LARGEST};
use rowray_app::{Action, AppConfig, RowrayApp};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("rowray-calm-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(p.join("conv")).unwrap();
        TempDir(p)
    }

    fn file(&self, name: &str, text: &str) -> PathBuf {
        let p = self.0.join(name);
        std::fs::write(&p, text).unwrap();
        p
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const SMALL: &str = "id,amount,name\n1,10.50,a\n2,-3.25,b\n3,7.00,c\n";

/// An app in Native Calm (set in its settings file, as a saved choice would be).
fn harness(dir: &TempDir, files: Vec<PathBuf>) -> Harness<'static, RowrayApp> {
    let settings = dir.0.join("config/settings.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(&settings, r#"{"layout":"native_calm"}"#).unwrap();
    let config = AppConfig {
        settings_path: Some(settings),
        temp_dir: Some(dir.0.join("conv")),
        files,
        ..AppConfig::default()
    };
    let mut h = Harness::builder()
        .with_size(egui::vec2(1400.0, 860.0))
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(config),
        );
    h.run_steps(2);
    h
}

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
    h.run_steps(3);
}

fn all_ready(app: &RowrayApp) -> bool {
    !app.files.is_empty()
        && app
            .files
            .iter()
            .all(|f| matches!(f.state, FileState::Ready { .. }))
}

fn shown(h: &Harness<'_, RowrayApp>, text: &str) -> bool {
    // A label's text is its value or its name, depending on the widget.
    h.query_all_by(|n| {
        n.label().is_some_and(|l| l.contains(text)) || n.value().is_some_and(|v| v.contains(text))
    })
    .next()
    .is_some()
}

/// Clicks the segment (a tab for screen readers) named `label`.
fn click_tab(h: &mut Harness<'_, RowrayApp>, label: &str) {
    let rect = h.get_by_role_and_label(egui::Role::Tab, label).rect();
    click(h, rect);
}

fn click(h: &mut Harness<'_, RowrayApp>, rect: egui::Rect) {
    let pos = rect.center();
    h.event(egui::Event::PointerMoved(pos));
    h.run();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    }
    h.run_steps(2);
}

#[test]
fn settings_switch_the_layout_and_keep_what_is_open() {
    let dir = TempDir::new("switch");
    let a = dir.file("a.csv", SMALL);
    let mut h = harness(&dir, vec![a]);
    wait(&mut h, "file ready", all_ready);
    assert_eq!(h.state().settings.window_layout, LayoutChoice::NativeCalm);
    // Native Calm has no tab bar: no Home tab.
    assert!(!shown(&h, rowray_app::ui::HOME_TAB));
    let file_id = h.state().files[0].id;
    // Settings (the gear) → Layout → Split Desk.
    h.get_by_label(rowray_app::ui::SETTINGS_LABEL).click();
    h.run_steps(2);
    h.get_by_label("Split Desk").click();
    h.run_steps(3);
    assert_eq!(h.state().settings.window_layout, LayoutChoice::SplitDesk);
    assert_eq!(h.state().active, Some(file_id), "the file stays shown");
    assert!(shown(&h, rowray_app::ui::HOME_TAB), "tabs are back");
    // And back, from Split Desk's Settings menu.
    h.get_by_label(rowray_app::ui::SETTINGS_LABEL).click();
    h.run_steps(2);
    h.get_by_label("Native Calm").click();
    h.run_steps(3);
    assert_eq!(h.state().settings.window_layout, LayoutChoice::NativeCalm);
    assert_eq!(h.state().files.len(), 1);
    h.state().store().flush();
    let saved = std::fs::read_to_string(dir.0.join("config/settings.json")).unwrap();
    assert!(saved.contains("\"native_calm\""), "{saved}");
}

#[test]
fn sidebar_shows_and_closes_open_files() {
    let dir = TempDir::new("sidebar");
    let a = dir.file("a.csv", SMALL);
    let b = dir.file("b.csv", SMALL);
    let mut h = harness(&dir, vec![a, b]);
    wait(&mut h, "files ready", |app| {
        all_ready(app) && app.files.len() == 2
    });
    let (ida, idb) = (h.state().files[0].id, h.state().files[1].id);
    assert_eq!(h.state().active, Some(idb), "the last opened is shown");
    h.get_by_role_and_label(egui::Role::Button, "a.csv").click();
    h.run_steps(2);
    assert_eq!(h.state().active, Some(ida));
    // The shown file has its ×.
    h.get_by_label("Close a.csv").click();
    h.run_steps(2);
    assert_eq!(h.state().files.len(), 1);
    assert_eq!(h.state().active, Some(idb));
}

#[test]
fn mode_switch_shows_rows_checks_and_compare() {
    let dir = TempDir::new("modes");
    let a = dir.file("a.csv", SMALL);
    let mut h = harness(&dir, vec![a.clone()]);
    wait(&mut h, "file ready", all_ready);
    click_tab(&mut h, CHECKS_MODE);
    assert_eq!(h.state().files[0].grid.page, Page::Health);
    click_tab(&mut h, VIEW_MODE);
    assert_eq!(h.state().files[0].grid.page, Page::Data);
    // A comparison (made here: a new one with one file asks for the other in a dialog).
    let b = dir.file("b.csv", SMALL);
    let ctx = h.ctx.clone();
    h.state_mut()
        .apply(&ctx, Action::NewCompare(Some(a), Some(b)));
    h.run_steps(2);
    let doc = h.state().compares[0].id;
    // View goes back to the file, Compare to the comparison.
    click_tab(&mut h, VIEW_MODE);
    assert_eq!(h.state().active, Some(h.state().files[0].id));
    click_tab(&mut h, COMPARE_MODE);
    assert_eq!(h.state().active, Some(doc));
    assert_eq!(h.state().compares.len(), 1, "no second comparison");
}

#[test]
fn inspector_shows_the_column_totals_and_sorts() {
    let dir = TempDir::new("inspector");
    let a = dir.file("a.csv", SMALL);
    let mut h = harness(&dir, vec![a]);
    wait(&mut h, "file ready", all_ready);
    assert!(shown(&h, INSPECTOR_LABEL));
    assert!(shown(&h, PICK_A_COLUMN), "no column yet");
    let header = h
        .get_by_role_and_label(egui::Role::ColumnHeader, "amount")
        .rect();
    click(&mut h, header);
    wait(&mut h, "totals", |app| {
        matches!(app.files[0].grid.totals.status(), TotalsStatus::Done(..))
    });
    // 10.50 - 3.25 + 7.00, exact, shown and clickable to copy.
    assert!(shown(&h, "Sum 14.25"), "the sum is in the inspector");
    assert!(shown(&h, "Column 2 of 3"));
    h.get_by_label(SORT_LARGEST).click();
    h.run_steps(3);
    let sort = h.state().files[0].grid.view.sort().to_vec();
    assert_eq!(sort.len(), 1);
    assert_eq!(sort[0].column, 1);
    assert!(sort[0].descending);
    // Its × hides it (Settings → Inspector brings it back).
    h.get_by_label(CLOSE_INSPECTOR).click();
    h.run_steps(3);
    assert!(!h.state().settings.inspector_visible);
    assert!(!shown(&h, INSPECTOR_LABEL));
}

#[test]
fn toolbar_search_finds_and_goes_to_a_row() {
    let dir = TempDir::new("search");
    let a = dir.file("a.csv", SMALL);
    let mut h = harness(&dir, vec![a]);
    wait(&mut h, "file ready", all_ready);
    // No file toolbar row in Native Calm: the search box is in the window toolbar.
    assert!(!shown(&h, rowray_app::ui::grid::SORT_LABEL));
    let field = h.get_by_role(egui::Role::TextInput).rect();
    click(&mut h, field);
    h.event(egui::Event::Text("b".to_owned()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    wait(&mut h, "search", |app| {
        app.files[0]
            .grid
            .search
            .results()
            .is_some_and(|r| !matches!(r.phase, Phase::Running(_)))
    });
    // `b` is in row 2's name only: the cursor goes there, the box says "1 of 1".
    assert_eq!(h.state().files[0].grid.cursor.map(|c| c.0), Some(1));
    assert!(shown(&h, "1 of 1"));
    // `:3` goes to row 3.
    let field = h.get_by_role(egui::Role::TextInput).rect();
    click(&mut h, field);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text(":3".to_owned()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().files[0].grid.cursor.map(|c| c.0), Some(2));
}

#[test]
fn group_and_rules_are_shown_but_not_built_yet() {
    let dir = TempDir::new("later");
    let a = dir.file("a.csv", SMALL);
    let mut h = harness(&dir, vec![a]);
    wait(&mut h, "file ready", all_ready);
    for mode in [GROUP_MODE, RULES_MODE] {
        let tab = h.get_by_role_and_label(egui::Role::Tab, mode);
        assert!(tab.accesskit_node().is_disabled(), "{mode} is greyed");
        let rect = tab.rect();
        click(&mut h, rect);
        assert_eq!(
            h.state().files[0].grid.page,
            Page::Data,
            "{mode} does nothing"
        );
    }
    // Export sits in the toolbar and opens the export dialog of the file shown.
    h.get_by_role_and_label(egui::Role::Button, EXPORT_BUTTON)
        .click();
    h.run_steps(2);
    assert!(h.state().files[0].grid.out.dialog.is_some());
}

#[test]
fn start_screen_offers_open_and_compare() {
    let dir = TempDir::new("start");
    let mut h = harness(&dir, Vec::new());
    h.run_steps(2);
    h.get_by_label(START_HEADING);
    // Both buttons open the system's file dialog (not available in tests): only found.
    h.get_by_role_and_label(egui::Role::Button, rowray_app::ui::OPEN_LABEL);
    h.get_by_role_and_label(egui::Role::Button, COMPARE_TWO);
}

#[test]
fn compare_results_start_side_by_side_and_switch_to_one_table() {
    let dir = TempDir::new("side");
    let a = dir.file("a.csv", "id,v\n1,x\n2,y\n3,z\n");
    let b = dir.file("b.csv", "id,v\n1,x\n2,Y\n4,w\n");
    let mut h = harness(&dir, Vec::new());
    let ctx = h.ctx.clone();
    h.state_mut()
        .apply(&ctx, Action::NewCompare(Some(a), Some(b)));
    wait(&mut h, "key check", |app| {
        matches!(app.compares[0].key, Some((_, KeyState::Done(_))))
    });
    h.get_by_role_and_label(egui::Role::Button, COMPARE_BUTTON)
        .click();
    wait(&mut h, "compared", |app| app.compares[0].done.is_some());
    // Native Calm's default (no choice made yet) is side by side: A and B panes.
    assert_eq!(h.state().compares[0].side_by_side, None);
    click_tab(&mut h, ONE_TABLE);
    assert_eq!(h.state().compares[0].side_by_side, Some(false));
    click_tab(&mut h, SIDE_BY_SIDE);
    assert_eq!(h.state().compares[0].side_by_side, Some(true));
    let c = h.state().compares[0]
        .done
        .as_ref()
        .unwrap()
        .comparison
        .counts;
    assert_eq!((c.changed, c.added, c.removed, c.unchanged), (1, 1, 1, 1));
}
