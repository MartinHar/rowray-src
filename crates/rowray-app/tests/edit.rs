//! UI tests of editing (step 20): the Edit switch, the cell editor (Enter, Tab, Esc,
//! typing), Delete on a selection, undo and redo, the ● marks, Save with its confirmation
//! and `.bak`, Save As, a value the encoding can't hold, and the prompt when a tab with
//! unsaved changes closes.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::grid::GridState;
use rowray_app::open_file::FileState;
use rowray_app::ui::grid::GRID_LABEL;
use rowray_app::ui::save_prompt::{CANCEL, DONT_SAVE, SAVE, SAVE_AS_UTF8};
use rowray_app::{AppConfig, RowrayApp};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let p =
            std::env::temp_dir().join(format!("rowray-edit-{name}-{}-{nanos}", std::process::id()));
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
    wait_ready(&mut h);
    grid_mut(&mut h).record_cells = true;
    h.run_steps(3);
    h
}

fn wait_ready(h: &mut Harness<'_, RowrayApp>) {
    let start = Instant::now();
    while !h
        .state()
        .files
        .first()
        .is_some_and(|f| matches!(f.state, FileState::Ready { .. }) && f.save.is_none())
    {
        assert!(start.elapsed() < Duration::from_secs(20), "not ready");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn grid<'a>(h: &'a Harness<'_, RowrayApp>) -> &'a GridState {
    &h.state().files[0].grid
}

fn grid_mut<'a>(h: &'a mut Harness<'_, RowrayApp>) -> &'a mut GridState {
    &mut h.state_mut().files[0].grid
}

fn drawn(h: &Harness<'_, RowrayApp>, row: u64, column: usize) -> Option<String> {
    grid(h)
        .drawn
        .iter()
        .find(|c| c.row == row && c.column == column)
        .map(|c| c.text.clone())
}

/// Puts the cursor on (row, column) and gives the grid the keyboard.
fn cursor(h: &mut Harness<'_, RowrayApp>, row: u64, col: usize) {
    h.get_by_label(GRID_LABEL).click();
    h.run();
    let g = grid_mut(h);
    g.cursor = Some((row, col));
    g.selection.click(
        rowray_app::grid::selection::Kind::Cell,
        row,
        col,
        rowray_app::grid::selection::Mode::Replace,
    );
    h.run();
}

fn type_text(h: &mut Harness<'_, RowrayApp>, text: &str) {
    h.event(egui::Event::Text(text.to_owned()));
    h.run();
}

fn edit_on(h: &mut Harness<'_, RowrayApp>) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::E);
    h.run();
    assert!(grid(h).edit.on, "Cmd/Ctrl+E turns editing on");
}

#[test]
fn edit_a_cell_undo_redo_and_save_over_the_file() {
    let dir = TempDir::new("save");
    let path = dir.file(
        "t.csv",
        b"id,name,note\r\n1,anna,x\r\n2,bob,y\r\n3,carl,z\r\n",
    );
    let mut h = harness(path.clone());
    // Read-only at first: typing doesn't edit.
    cursor(&mut h, 0, 1);
    type_text(&mut h, "q");
    assert!(grid(&h).edit.editor.is_none());

    edit_on(&mut h);
    cursor(&mut h, 0, 1);
    // Enter opens the editor on the value; typing replaces it (all selected).
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(grid(&h).edit.editor.as_ref().unwrap().text, "anna");
    let ed = grid_mut(&mut h).edit.editor.as_mut().unwrap();
    ed.text = "Doe, \"J\"".into();
    h.run();
    h.key_press(Key::Enter);
    h.run();
    assert!(grid(&h).edit.editor.is_none());
    assert_eq!(grid(&h).cursor, Some((1, 1)), "Enter moves down");
    assert_eq!(drawn(&h, 0, 1).as_deref(), Some("Doe, \"J\""));
    assert!(h.state().files[0].title().starts_with('•'));
    h.get_by_label_contains("1 cell changed");

    // Typing a character starts editing with it; Tab commits and moves right.
    type_text(&mut h, "Z");
    assert_eq!(grid(&h).edit.editor.as_ref().unwrap().text, "Z");
    h.key_press(Key::Tab);
    h.run();
    assert_eq!(grid(&h).cursor, Some((1, 2)));
    assert_eq!(drawn(&h, 1, 1).as_deref(), Some("Z"));
    // Esc cancels.
    type_text(&mut h, "nope");
    h.key_press(Key::Escape);
    h.run();
    assert_eq!(drawn(&h, 1, 2).as_deref(), Some("y"));

    // Undo and redo.
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert_eq!(drawn(&h, 1, 1).as_deref(), Some("bob"));
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run();
    assert_eq!(drawn(&h, 1, 1).as_deref(), Some("Z"));

    // Save: asks first, then writes; only the edited lines change; `.bak` is the old file.
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    h.get_by_label_contains("The original is kept as t.csv.bak");
    h.get_all_by_label(SAVE).last().unwrap().click();
    h.step();
    wait_ready(&mut h);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"id,name,note\r\n1,\"Doe, \"\"J\"\"\",x\r\n2,Z,y\r\n3,carl,z\r\n"
    );
    assert_eq!(
        std::fs::read(dir.0.join("t.csv.bak")).unwrap(),
        b"id,name,note\r\n1,anna,x\r\n2,bob,y\r\n3,carl,z\r\n"
    );
    assert!(!h.state().files[0].title().starts_with('•'));
    assert!(grid(&h).edit.on, "editing stays on");
    assert_eq!(
        grid(&h).cursor,
        Some((1, 1)),
        "the cursor is kept (redo put it on its cell)"
    );
    h.run_steps(2);
    assert_eq!(drawn(&h, 1, 1).as_deref(), Some("Z"));
    // No temporary file is left.
    let names: Vec<String> = std::fs::read_dir(&dir.0)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
}

#[test]
fn delete_clears_a_selection_in_one_step() {
    let dir = TempDir::new("delete");
    let path = dir.file("t.csv", b"a,b\n1,2\n3,4\n5,6\n");
    let mut h = harness(path);
    edit_on(&mut h);
    cursor(&mut h, 0, 0);
    let g = grid_mut(&mut h);
    g.selection.click(
        rowray_app::grid::selection::Kind::Cell,
        1,
        1,
        rowray_app::grid::selection::Mode::Extend,
    );
    h.run();
    h.key_press(Key::Delete);
    h.run();
    assert_eq!(grid(&h).edit.edits().cell_count(), 4);
    assert_eq!(drawn(&h, 1, 1).as_deref(), Some(""));
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run();
    assert!(grid(&h).edit.edits().is_empty(), "one undo step");
}

#[test]
fn closing_with_unsaved_changes_asks() {
    let dir = TempDir::new("close");
    let path = dir.file("t.csv", b"a,b\n1,2\n");
    let mut h = harness(path.clone());
    edit_on(&mut h);
    cursor(&mut h, 0, 0);
    type_text(&mut h, "9");
    h.key_press(Key::Enter);
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::W);
    h.run();
    h.get_by_label_contains("before closing it");
    h.get_by_label(CANCEL).click();
    h.run();
    assert_eq!(h.state().files.len(), 1, "Cancel keeps the tab");
    h.key_press_modifiers(Modifiers::COMMAND, Key::W);
    h.run();
    h.get_by_label(DONT_SAVE).click();
    h.run();
    assert!(h.state().files.is_empty(), "Don't save closes it");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"a,b\n1,2\n",
        "file untouched"
    );
}

#[test]
fn a_character_the_encoding_cant_hold_blocks_the_save() {
    let dir = TempDir::new("enc");
    // Windows-1252: "café" with é as 0xE9.
    let path = dir.file("w.csv", b"name,x\ncaf\xe9,1\n");
    let mut h = harness(path.clone());
    edit_on(&mut h);
    cursor(&mut h, 0, 1);
    type_text(&mut h, "Ω");
    h.key_press(Key::Enter);
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    h.get_all_by_label(SAVE).last().unwrap().click();
    h.run();
    h.get_by_label_contains("1 cell has characters Windows-1252 can't store");
    assert_eq!(std::fs::read(&path).unwrap(), b"name,x\ncaf\xe9,1\n");
    // Save As UTF-8 writes a new file; the tab then shows it.
    let target = dir.0.join("w-utf8.csv");
    grid_mut(&mut h).out.save_as_path = Some(target.clone());
    h.get_by_label(SAVE_AS_UTF8).click();
    h.step();
    wait_ready(&mut h);
    assert_eq!(
        std::fs::read(&target).unwrap(),
        "name,x\ncafé,Ω\n".as_bytes()
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"name,x\ncaf\xe9,1\n");
    assert!(!dir.0.join("w.csv.bak").exists(), "Save As makes no .bak");
    assert_eq!(h.state().files[0].name, "w-utf8.csv");
}
