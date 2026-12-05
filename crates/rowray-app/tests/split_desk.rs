//! UI tests of the Split Desk layout (step 09b): tabs and Home, the columns panel, saved
//! column layouts, type badges, Show spaces and the status-bar overrides.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::grid::selection::{Kind, Mode};
use rowray_app::grid::view::ViewStatus;
use rowray_app::grid::{GridState, TotalsStatus};
use rowray_app::open_file::FileState;
use rowray_app::settings::SettingsStore;
use rowray_app::ui::grid::SEARCH_HINT;
use rowray_app::ui::{FIND_COLUMN, HEADER_LABEL, HOME_HEADING, HOME_TAB, PIN_HERE, RECENT_HEADING};
use rowray_app::{Action, AppConfig, RowrayApp};
use rowray_core::ColumnKind;
use rowray_core::view::{Condition, FilterOp};

/// A folder removed at the end of the test.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let p =
            std::env::temp_dir().join(format!("rowray-desk-{name}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }

    fn file(&self, name: &str, text: &str) -> PathBuf {
        let p = self.0.join(name);
        std::fs::write(&p, text).unwrap();
        p
    }

    fn config(&self, files: Vec<PathBuf>) -> AppConfig {
        AppConfig {
            settings_path: Some(self.0.join("config/settings.json")),
            temp_dir: Some(self.0.clone()),
            files,
            ..AppConfig::default()
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn harness(config: AppConfig) -> Harness<'static, RowrayApp> {
    Harness::builder()
        .with_size(egui::vec2(1300.0, 800.0))
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(config),
        )
}

/// Runs frames until `done` holds (20 s at most).
fn wait(h: &mut Harness<'static, RowrayApp>, what: &str, done: impl Fn(&RowrayApp) -> bool) {
    let start = Instant::now();
    loop {
        h.step();
        if done(h.state()) {
            h.run_steps(3);
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "timed out: {what}"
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

fn active(h: &Harness<'static, RowrayApp>) -> Option<String> {
    h.state().active_file().map(|f| f.name.clone())
}

fn grid<'a>(h: &'a Harness<'static, RowrayApp>) -> &'a GridState {
    &h.state().active_file().unwrap().grid
}

fn grid_mut<'a>(h: &'a mut Harness<'static, RowrayApp>) -> &'a mut GridState {
    let id = h.state().active.unwrap();
    &mut h
        .state_mut()
        .files
        .iter_mut()
        .find(|f| f.id == id)
        .unwrap()
        .grid
}

fn apply(h: &mut Harness<'static, RowrayApp>, action: Action) {
    let ctx = h.ctx.clone();
    h.state_mut().apply(&ctx, action);
    h.run_steps(2);
}

/// A plain left click at `pos`.
fn click_at(h: &mut Harness<'static, RowrayApp>, pos: egui::Pos2) {
    h.event(egui::Event::PointerMoved(pos));
    h.run();
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.run();
    }
}

/// `c0..c{n-1}` and three rows.
fn wide(n: usize) -> String {
    let mut s = (0..n)
        .map(|c| format!("c{c}"))
        .collect::<Vec<_>>()
        .join(",");
    s.push('\n');
    for r in 0..3 {
        s.push_str(
            &(0..n)
                .map(|c| format!("r{r}c{c}"))
                .collect::<Vec<_>>()
                .join(","),
        );
        s.push('\n');
    }
    s
}

#[test]
fn tabs_switch_cycle_and_go_home() {
    let dir = TempDir::new("tabs");
    let files: Vec<PathBuf> = ["a.csv", "b.csv", "c.csv"]
        .iter()
        .map(|n| dir.file(n, &wide(3)))
        .collect();
    let mut h = harness(dir.config(files));
    wait(&mut h, "indexed", all_ready);
    assert_eq!(active(&h).as_deref(), Some("c.csv"), "the last opened file");

    // Click a tab; Cmd/Ctrl+1…9 pick a file tab.
    let tab = |h: &Harness<'static, RowrayApp>, name: &str| {
        h.get_by_role_and_label(egui::Role::Tab, name)
            .rect()
            .center()
    };
    let at = tab(&h, "a.csv");
    click_at(&mut h, at);
    h.run_steps(2);
    assert_eq!(active(&h).as_deref(), Some("a.csv"));
    h.key_press_modifiers(Modifiers::COMMAND, Key::Num2);
    h.run_steps(2);
    assert_eq!(active(&h).as_deref(), Some("b.csv"));
    h.key_press_modifiers(Modifiers::COMMAND, Key::Num9);
    h.run_steps(2);
    assert_eq!(
        active(&h).as_deref(),
        Some("b.csv"),
        "no ninth file: nothing"
    );

    // Ctrl+Tab goes round: b → c → Home → a; Ctrl+Shift+Tab goes back.
    for want in [Some("c.csv"), None, Some("a.csv")] {
        h.key_press_modifiers(Modifiers::CTRL, Key::Tab);
        h.run_steps(2);
        assert_eq!(active(&h).as_deref(), want);
    }
    h.key_press_modifiers(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab);
    h.run_steps(2);
    assert_eq!(active(&h), None);

    // Home: the heading and the recent files; the files stay open.
    h.get_by_label(HOME_HEADING);
    h.get_by_label(RECENT_HEADING);
    assert_eq!(h.state().files.len(), 3);
    let at = tab(&h, HOME_TAB);
    click_at(&mut h, at);
    assert_eq!(active(&h), None);

    // Cmd/Ctrl+W on Home closes nothing; on a file it closes that file.
    h.key_press_modifiers(Modifiers::COMMAND, Key::W);
    h.run_steps(2);
    assert_eq!(h.state().files.len(), 3);
    let at = tab(&h, "b.csv");
    click_at(&mut h, at);
    assert_eq!(active(&h).as_deref(), Some("b.csv"));
    h.key_press_modifiers(Modifiers::COMMAND, Key::W);
    h.run_steps(2);
    assert_eq!(h.state().files.len(), 2);
    assert!(
        h.query_by_role_and_label(egui::Role::Tab, "b.csv")
            .is_none()
    );
}

#[test]
fn columns_panel_finds_hides_pins_moves_and_jumps() {
    let dir = TempDir::new("panel");
    let mut h = harness(dir.config(vec![dir.file("wide.csv", &wide(30))]));
    wait(&mut h, "indexed", all_ready);
    let row = |h: &Harness<'static, RowrayApp>, name: &str| {
        h.get_by_role_and_label(egui::Role::Button, name).rect()
    };

    // Find narrows the list.
    h.get_by_label(FIND_COLUMN).click();
    h.run();
    h.get_by_label(FIND_COLUMN).type_text("c2");
    h.run_steps(2);
    for name in ["c2", "c20", "c29"] {
        h.get_by_role_and_label(egui::Role::Button, name);
    }
    assert!(
        h.query_by_role_and_label(egui::Role::Button, "c1")
            .is_none(),
        "c1 doesn't match"
    );
    let find = |h: &mut Harness<'static, RowrayApp>, text: &str| {
        h.get_by_label(FIND_COLUMN).click();
        h.run();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.key_press(Key::Backspace);
        h.run();
        if !text.is_empty() {
            h.get_by_label(FIND_COLUMN).type_text(text);
        }
        h.run_steps(2);
    };

    // Clicking a name scrolls the grid to the column (the list shows only the rows in
    // view, so find c25 first).
    find(&mut h, "c25");
    assert_eq!(grid(&h).scroll_x, 0.0);
    h.get_by_role_and_label(egui::Role::Button, "c25").click();
    h.run_steps(3);
    assert!(grid(&h).scroll_x > 0.0, "scrolled to c25");
    h.get_by_role_and_label(egui::Role::ColumnHeader, "c25");
    find(&mut h, "");
    h.get_by_role_and_label(egui::Role::Button, "c1");

    // Pin up to c2 (right-click).
    h.get_by_role_and_label(egui::Role::Button, "c2")
        .click_secondary();
    h.run();
    h.get_by_label(PIN_HERE).click();
    h.run_steps(2);
    assert_eq!(grid(&h).layout.frozen(), 3);

    // Drag c3 above c0.
    let (from, to) = (
        row(&h, "c3").center(),
        row(&h, "c0").left_top() + egui::vec2(20.0, 4.0),
    );
    h.drag_at(from);
    h.run();
    for k in 1..=5 {
        h.hover_at(from + (to - from) * (k as f32 / 5.0));
        h.run();
    }
    h.drop_at(to);
    h.run_steps(2);
    assert_eq!(&grid(&h).layout.order()[..4], [3, 0, 1, 2]);

    // Hide c1 by ticking its box off (the box is at the row's left).
    let tick = row(&h, "c1").left_center() + egui::vec2(12.0, 0.0);
    click_at(&mut h, tick);
    h.run_steps(2);
    assert!(grid(&h).layout.is_hidden(1));
    assert!(!grid(&h).layout.visible().contains(&1));
}

#[test]
fn column_layout_comes_back_after_a_restart_on_the_same_header_only() {
    let dir = TempDir::new("layout");
    let path = dir.file("data.csv", &wide(6));
    {
        let mut h = harness(dir.config(vec![path.clone()]));
        wait(&mut h, "indexed", all_ready);
        let g = grid_mut(&mut h);
        g.layout.set_hidden(4, true);
        g.layout.move_before(5, Some(0));
        g.layout.set_frozen(2);
        g.layout.set_width(2, 222.0);
        h.run_steps(3);
        let saved = &h.state().settings.layouts;
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].order, [5, 0, 1, 2, 3, 4]);
        h.state().store().flush();
        let text = std::fs::read_to_string(dir.0.join("config/settings.json")).unwrap();
        assert!(
            !text.contains("\"c0\""),
            "no header names in the settings file"
        );
    }
    // Restart: the layout is back.
    {
        let mut h = harness(dir.config(vec![path.clone()]));
        wait(&mut h, "indexed", all_ready);
        let l = &grid(&h).layout;
        assert_eq!(l.visible(), [5, 0, 1, 2, 3]);
        assert!(l.is_hidden(4));
        assert_eq!(l.frozen(), 2);
        assert_eq!(l.width(2), 222.0);
    }
    // Same path, another header: the default layout, never a wrong one.
    std::fs::write(&path, wide(6).replacen("c3", "renamed", 1)).unwrap();
    let mut h = harness(dir.config(vec![path.clone()]));
    wait(&mut h, "indexed", all_ready);
    assert_eq!(grid(&h).layout.visible(), [0, 1, 2, 3, 4, 5]);
    assert_eq!(grid(&h).layout.frozen(), 0);
    let saved = SettingsStore::new(Some(dir.0.join("config/settings.json"))).load();
    assert_eq!(saved.layouts.len(), 1);
}

#[test]
fn type_badges_follow_the_cells() {
    let dir = TempDir::new("kinds");
    let p = dir.file(
        "kinds.csv",
        "id,when,at,name,amount,code\n1,2026-01-02,09:30,Ann,1.50,007\n2,2026-01-03,10:00,Bo,2,0042\n",
    );
    let mut h = harness(dir.config(vec![p]));
    wait(&mut h, "indexed", all_ready);
    use ColumnKind::*;
    assert_eq!(grid(&h).kinds, [Integer, Date, Time, Text, Decimal, Id]);
}

#[test]
fn show_spaces_marks_the_display_only() {
    let dir = TempDir::new("spaces");
    let p = dir.file("pad.csv", "name,amount\n padded ,  5 \nplain,7\n,1\n");
    let mut h = harness(dir.config(vec![p]));
    wait(&mut h, "indexed", all_ready);
    grid_mut(&mut h).record_cells = true;
    h.run_steps(2);
    let drawn = |h: &Harness<'static, RowrayApp>, row: u64, column: usize| {
        grid(h)
            .drawn
            .iter()
            .find(|c| c.row == row && c.column == column)
            .map(|c| c.text.clone())
    };
    assert_eq!(drawn(&h, 0, 0).as_deref(), Some(" padded "));

    // Cmd/Ctrl+. turns it on (and it is saved).
    h.key_press_modifiers(Modifiers::COMMAND, Key::Period);
    h.run_steps(2);
    assert!(h.state().settings.show_spaces);
    assert_eq!(drawn(&h, 0, 0).as_deref(), Some("·padded·"));
    assert_eq!(drawn(&h, 0, 1).as_deref(), Some("··5·"));
    assert_eq!(drawn(&h, 1, 0).as_deref(), Some("plain"));

    // Totals read the stored value: "  5 " is the number 5.
    let g = grid_mut(&mut h);
    g.selection.click(Kind::Column, 0, 1, Mode::Replace);
    let start = Instant::now();
    let totals = loop {
        h.step();
        if let TotalsStatus::Done(t) = grid(&h).totals.status() {
            break (*t).clone();
        }
        assert!(start.elapsed() < Duration::from_secs(10));
    };
    assert_eq!(totals.numeric, 3);
    assert_eq!(totals.sum.to_string(), "13");

    // Search reads the stored value too: no "·" anywhere, the spaces are found.
    for (text, want) in [("·", 0), (" padded ", 1)] {
        h.key_press_modifiers(Modifiers::COMMAND, Key::F);
        h.run_steps(2);
        let field = h.get_by_label(SEARCH_HINT);
        field.click();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.key_press(Key::Backspace);
        h.get_by_label(SEARCH_HINT).type_text(text);
        h.run();
        h.key_press(Key::Enter);
        let start = Instant::now();
        loop {
            h.step();
            let r = grid(&h).search.results().map(|r| (r.count, r.phase));
            if let Some((n, rowray_app::grid::search::Phase::Done)) = r {
                assert_eq!(n, want, "search for {text:?}");
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(10));
        }
    }

    // Sort and filter read the stored value: " padded " sorts before "plain" (a `·` would
    // sort after it), and no cell contains `·`.
    let view_done = |h: &mut Harness<'static, RowrayApp>, generation: u64| {
        wait(h, "view", |app| {
            let v = &app.files[0].grid.view;
            v.generation() != generation && v.status() == ViewStatus::Idle
        });
    };
    let generation = grid(&h).view.generation();
    grid_mut(&mut h).view.sort_by(0, false);
    view_done(&mut h, generation);
    assert_eq!(grid(&h).file_row(0), 0, "\" padded \" sorts first");
    assert_eq!(grid(&h).file_row(1), 1);
    for (value, want) in [("·", 0), (" padded ", 1)] {
        let generation = grid(&h).view.generation();
        let v = &mut grid_mut(&mut h).view;
        v.draft.conditions = vec![Condition {
            column: 0,
            op: FilterOp::Contains,
            value: value.into(),
            value2: String::new(),
        }];
        v.apply_filter();
        view_done(&mut h, generation);
        assert_eq!(
            grid(&h).view.current().map(|v| v.len()),
            Some(want),
            "filter {value:?}"
        );
    }

    // Off again from the Settings menu's action.
    apply(&mut h, Action::ToggleSpaces);
    assert_eq!(drawn(&h, 0, 0).as_deref(), Some(" padded "));
}

#[test]
fn header_row_checkbox_in_the_status_bar_reopens_the_file() {
    let dir = TempDir::new("header");
    let p = dir.file("h.csv", "a,b\n1,2\n3,4\n");
    let mut h = harness(dir.config(vec![p]));
    wait(&mut h, "indexed", all_ready);
    let rows = |h: &Harness<'static, RowrayApp>| match &h.state().active_file().unwrap().state {
        FileState::Ready { index, .. } => index.row_count(),
        _ => 0,
    };
    assert_eq!(rows(&h), 2);
    h.get_by_label(HEADER_LABEL).click();
    wait(&mut h, "reopened", |app| {
        app.active_file()
            .is_some_and(|f| f.options.has_header == Some(false))
            && all_ready(app)
    });
    assert_eq!(rows(&h), 3, "the header row became a data row");
}
