//! UI tests of step 21: insert, duplicate and delete rows, paste (one value, a block, a
//! block past the end with its question), and find & replace with its plan. Each change is
//! one undo step, and Save writes the rows in their new order.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::grid::GridState;
use rowray_app::grid::selection::{Kind, Mode};
use rowray_app::open_file::FileState;
use rowray_app::ui::grid::GRID_LABEL;
use rowray_app::ui::grid::replace::{APPLY_ALL, REPLACE_ALL};
use rowray_app::ui::grid::rows_edit::{ADD_AND_PASTE, DUPLICATE};
use rowray_app::ui::save_prompt::SAVE;
use rowray_app::{AppConfig, RowrayApp};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let p =
            std::env::temp_dir().join(format!("rowray-rows-{name}-{}-{nanos}", std::process::id()));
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

fn harness(path: PathBuf) -> Harness<'static, RowrayApp> {
    let config = AppConfig {
        files: vec![path],
        ..AppConfig::default()
    };
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(config),
        );
    wait_until(&mut h, ready);
    grid_mut(&mut h).record_cells = true;
    h.run_steps(3);
    h.key_press_modifiers(Modifiers::COMMAND, Key::E);
    h.run();
    assert!(grid(&h).edit.on);
    h
}

fn ready(h: &Harness<'_, RowrayApp>) -> bool {
    h.state()
        .files
        .first()
        .is_some_and(|f| matches!(f.state, FileState::Ready { .. }) && f.save.is_none())
}

fn wait_until(h: &mut Harness<'_, RowrayApp>, done: impl Fn(&Harness<'_, RowrayApp>) -> bool) {
    let start = Instant::now();
    while !done(h) {
        assert!(start.elapsed() < Duration::from_secs(20), "timed out");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_steps(2);
}

fn grid<'a>(h: &'a Harness<'_, RowrayApp>) -> &'a GridState {
    &h.state().files[0].grid
}

fn grid_mut<'a>(h: &'a mut Harness<'_, RowrayApp>) -> &'a mut GridState {
    &mut h.state_mut().files[0].grid
}

/// The drawn text of column `column`, for the first `rows` rows.
fn column(h: &Harness<'_, RowrayApp>, column: usize, rows: u64) -> Vec<String> {
    (0..rows)
        .map(|r| {
            grid(h)
                .drawn
                .iter()
                .find(|c| c.row == r && c.column == column)
                .map_or_else(|| "?".to_owned(), |c| c.text.clone())
        })
        .collect()
}

/// Selects cells (rows `r0..=r1`, columns `c0..=c1`), cursor on the first.
fn select(h: &mut Harness<'_, RowrayApp>, r0: u64, c0: usize, r1: u64, c1: usize) {
    h.get_by_label(GRID_LABEL).click();
    h.run();
    let g = grid_mut(h);
    g.cursor = Some((r0, c0));
    g.selection.click(Kind::Cell, r0, c0, Mode::Replace);
    if (r1, c1) != (r0, c0) {
        g.selection.drag_to(r1, c1);
    }
    h.run();
}

fn undo(h: &mut Harness<'_, RowrayApp>) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
}

fn save(h: &mut Harness<'_, RowrayApp>) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    h.get_all_by_label(SAVE).last().unwrap().click();
    h.step();
    wait_until(h, ready);
}

#[test]
fn insert_duplicate_delete_undo_and_save() {
    let dir = TempDir::new("rows");
    let path = dir.file("t.csv", b"id,name\r\n1,a\r\n2,b\r\n3,c\r\n");
    let mut h = harness(path.clone());

    // Insert above row 2: an empty row; the status counts it.
    select(&mut h, 1, 0, 1, 0);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Equals);
    h.run();
    assert_eq!(column(&h, 0, 4), ["1", "", "2", "3"]);
    h.get_by_label_contains("1 row added");

    // Duplicate rows 3–4 (2 and 3) from the menu shortcut: copies after the last.
    select(&mut h, 2, 0, 3, 1);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::D);
    h.run();
    assert_eq!(column(&h, 0, 6), ["1", "", "2", "3", "2", "3"]);
    let _ = DUPLICATE;

    // Delete the first row (Cmd+Minus deletes rows, it doesn't zoom here).
    select(&mut h, 0, 1, 0, 1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Minus);
    h.run();
    assert_eq!(column(&h, 0, 5), ["", "2", "3", "2", "3"]);
    h.get_by_label_contains("3 rows added · 1 row deleted");

    // Undo brings the row back; redo deletes it again.
    undo(&mut h);
    assert_eq!(column(&h, 0, 6), ["1", "", "2", "3", "2", "3"]);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run();
    assert_eq!(column(&h, 0, 5), ["", "2", "3", "2", "3"]);

    save(&mut h);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"id,name\r\n,\r\n2,b\r\n3,c\r\n2,b\r\n3,c\r\n"
    );
    h.get_by_label_contains("3 rows added · 1 row deleted");
}

#[test]
fn paste_a_value_a_block_and_past_the_end() {
    let dir = TempDir::new("paste");
    let path = dir.file("t.csv", b"a,b,c\n1,2,3\n4,5,6\n");
    let mut h = harness(path.clone());

    // One value fills the whole selection.
    select(&mut h, 0, 0, 1, 0);
    h.event(egui::Event::Paste("x".into()));
    h.run();
    assert_eq!(column(&h, 0, 2), ["x", "x"]);
    h.get_by_label_contains("2 cells changed");

    // A block from spreadsheet (tab separated) goes from the cursor; past the last row it
    // asks before adding rows.
    select(&mut h, 1, 1, 1, 1);
    h.event(egui::Event::Paste("p\tq\nr\ts\nt\tu\n".into()));
    h.run();
    assert!(grid(&h).edit.confirm.is_some());
    h.get_by_label(ADD_AND_PASTE).click();
    h.run_steps(3);
    assert_eq!(column(&h, 1, 4), ["2", "p", "r", "t"]);
    assert_eq!(column(&h, 2, 4), ["3", "q", "s", "u"]);

    // The whole paste is one undo step.
    undo(&mut h);
    assert_eq!(column(&h, 1, 2), ["2", "5"]);
    assert_eq!(grid(&h).edit.edits().rows_added(), 0);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run();
    save(&mut h);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"a,b,c\nx,2,3\nx,p,q\n,r,s\n,t,u\n"
    );
}

#[test]
fn find_and_replace_all_plans_then_applies_in_one_step() {
    let dir = TempDir::new("replace");
    let path = dir.file(
        "t.csv",
        b"id,currency,note\n1,USD,usd ok\n2,EUR,x\n3,USD,y\n",
    );
    let mut h = harness(path);
    select(&mut h, 0, 0, 0, 0);
    let shortcut = if cfg!(target_os = "macos") {
        (Modifiers::COMMAND | Modifiers::ALT, Key::F)
    } else {
        (Modifiers::COMMAND, Key::H)
    };
    h.key_press_modifiers(shortcut.0, shortcut.1);
    h.run();
    assert!(grid(&h).edit.replace.open, "the shortcut opens the window");
    grid_mut(&mut h).search.match_case = true;
    grid_mut(&mut h).edit.replace.with = "AMD".into();
    // The Find field has the keyboard.
    h.event(egui::Event::Text("USD".into()));
    h.run();
    wait_until(&mut h, |h| {
        grid(h).search.text == "USD" && grid(h).search.results().is_some_and(|r| r.count == 2)
    });

    h.get_by_label(REPLACE_ALL).click();
    h.run();
    wait_until(&mut h, |h| grid(h).edit.replace.plan.is_some());
    h.get_by_label_contains("2 cells in 2 rows will change");
    h.get_by_label(APPLY_ALL).click();
    h.run_steps(3);
    assert_eq!(column(&h, 1, 3), ["AMD", "EUR", "AMD"]);
    assert_eq!(
        column(&h, 2, 1),
        ["usd ok"],
        "match case kept the lower case"
    );

    undo(&mut h);
    assert_eq!(column(&h, 1, 3), ["USD", "EUR", "USD"], "one undo step");
}
