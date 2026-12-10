//! UI tests of step 22: column actions (insert with the rename window, rename by
//! double-click, delete, undo, saving the column order; Save writes the new columns) and
//! the Review changes window (lists, jumps, puts a cell back), and Compare with the file
//! on disk.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::grid::GridState;
use rowray_app::grid::selection::{Kind, Mode};
use rowray_app::open_file::FileState;
use rowray_app::ui::compare::COMPARE_BUTTON;
use rowray_app::ui::grid::GRID_LABEL;
use rowray_app::ui::grid::columns_edit::{DELETE_COLUMN, INSERT_RIGHT, RENAME};
use rowray_app::ui::grid::edit_bar::REVIEW_LABEL;
use rowray_app::ui::grid::review::COMPARE_DISK;
use rowray_app::ui::grid::review::UNDO_THIS;
use rowray_app::ui::save_prompt::{SAVE, SAVE_ORDER};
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
        // Real frames, so two clicks fall within egui's double-click time.
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(30)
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

fn names(h: &Harness<'_, RowrayApp>) -> Vec<String> {
    let c = grid(h).columns().unwrap();
    (0..c.len()).map(|i| c.name(i).to_owned()).collect()
}

fn header_menu(h: &mut Harness<'_, RowrayApp>, name: &str, item: &str) {
    h.get_by_role_and_label(egui::Role::ColumnHeader, name)
        .click_secondary();
    h.run();
    h.get_by_label(item).click();
    h.run_steps(3);
}

/// Types `name` in the open rename window (all selected, so it replaces) and confirms.
fn rename_to(h: &mut Harness<'_, RowrayApp>, name: &str) {
    assert!(grid(h).edit.rename.is_some(), "the rename window is open");
    h.run_steps(2);
    h.event(egui::Event::Text(name.to_owned()));
    h.run();
    h.get_by_label(RENAME).click();
    h.run_steps(3);
}

#[test]
fn insert_rename_delete_undo_and_save_columns() {
    let dir = TempDir::new("cols");
    let path = dir.file("t.csv", b"id,name,amount\r\n1,a,10\r\n2,b,20\r\n");
    let mut h = harness(path.clone());

    // A new column right of name, named in the window that opens.
    header_menu(&mut h, "name", INSERT_RIGHT);
    rename_to(&mut h, "tag");
    assert_eq!(names(&h), ["id", "name", "tag", "amount"]);

    // Type in the new column: select its first cell and type.
    select(&mut h, 0, 2, 0, 2);
    h.event(egui::Event::Text("x".into()));
    h.run();
    h.key_press(Key::Enter);
    h.run();
    assert_eq!(column(&h, 2, 2), ["x", ""]);

    header_menu(&mut h, "amount", DELETE_COLUMN);
    assert_eq!(names(&h), ["id", "name", "tag"]);
    h.get_by_label_contains("1 cell changed · 1 column added · 1 column deleted");

    // Undo brings the column back with its values; redo deletes it again.
    undo(&mut h);
    assert_eq!(names(&h), ["id", "name", "tag", "amount"]);
    assert_eq!(column(&h, 3, 2), ["10", "20"]);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run();
    assert_eq!(names(&h), ["id", "name", "tag"]);

    // Double-click a header to rename it.
    let at = h
        .get_by_role_and_label(egui::Role::ColumnHeader, "id")
        .rect()
        .center();
    h.event(egui::Event::PointerMoved(at));
    h.step();
    for pressed in [true, false, true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    h.run();
    rename_to(&mut h, "key");
    assert_eq!(names(&h), ["key", "name", "tag"]);

    save(&mut h);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"key,name,tag\r\n1,a,x\r\n2,b,\r\n"
    );
    h.get_by_label_contains("Saved t.csv · 1 cell changed · 1 column added");
    h.get_by_label_contains("original kept as t.csv.bak");
    assert_eq!(names(&h), ["key", "name", "tag"]);
}

#[test]
fn moved_columns_are_saved_only_when_asked() {
    let dir = TempDir::new("order");
    let path = dir.file("t.csv", b"a,b,c\n1,2,3\n");
    let mut h = harness(path.clone());
    // Drag c to the front (as the header drag does).
    grid_mut(&mut h).layout.move_before(2, Some(0));
    h.run();
    // No edits, but the order can be saved.
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    h.get_by_label(SAVE_ORDER).click();
    h.run();
    h.get_all_by_label(SAVE).last().unwrap().click();
    h.step();
    wait_until(&mut h, ready);
    assert_eq!(std::fs::read(&path).unwrap(), b"c,a,b\n3,1,2\n");
    assert_eq!(names(&h), ["c", "a", "b"]);
    assert!(
        !grid(&h).columns_moved(),
        "the grid now shows the file's order"
    );
}

#[test]
fn review_lists_changes_jumps_and_undoes_one() {
    let dir = TempDir::new("review");
    let path = dir.file("t.csv", b"id,name\n1,a\n2,b\n3,c\n");
    let mut h = harness(path);
    {
        let f = &mut h.state_mut().files[0];
        let FileState::Ready { source, index, .. } = &f.state else {
            panic!("ready");
        };
        let (s, i) = (source.clone(), index.clone());
        assert!(f.grid.edit.set_cells(&s, &i, [(2, 1, b"zed".to_vec())]));
        f.grid.share_edits();
    }
    select(&mut h, 0, 0, 0, 0);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Minus); // delete row 1
    h.run();
    // The toolbar may show the button as an icon, labelled with the window's title.
    match h.query_by_label(REVIEW_LABEL) {
        Some(b) => b.click(),
        None => h.get_by_label(rowray_app::ui::grid::review::TITLE).click(),
    }
    let start = Instant::now();
    while grid(&h).edit.review.items().is_none_or(|l| l.len() < 2) {
        assert!(start.elapsed() < Duration::from_secs(10), "listed");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_steps(3);
    h.get_by_label("Row 1 of the file deleted");
    // File row 3 is now row 2.
    h.get_by_label("Row 2 · name").click();
    h.run_steps(3);
    assert_eq!(grid(&h).cursor, Some((1, 1)), "jumped to the cell");
    h.get_by_label(UNDO_THIS).click();
    h.run_steps(3);
    assert_eq!(column(&h, 1, 2), ["b", "c"], "the cell is back");
    assert_eq!(grid(&h).edit.edits().cell_count(), 0);
}

#[test]
fn compare_with_the_file_on_disk_shows_the_edits() {
    let dir = TempDir::new("disk");
    let path = dir.file("t.csv", b"id,name\n1,a\n2,b\n3,c\n");
    let mut h = harness(path);
    {
        let f = &mut h.state_mut().files[0];
        let FileState::Ready { source, index, .. } = &f.state else {
            panic!("ready");
        };
        let (s, i) = (source.clone(), index.clone());
        // 2,b → 2,zed (changed); a new row 9,new (added); row 1,a deleted (removed).
        assert!(f.grid.edit.set_cells(&s, &i, [(1, 1, b"zed".to_vec())]));
        let line = rowray_core::edit::encode_fields([&b"9"[..], b"new"].into_iter(), b',');
        let change = rowray_app::grid::edit::Change {
            insert: Some((3, vec![line])),
            cells: Vec::new(),
        };
        assert!(f.grid.edit.apply(&s, &i, change).is_some());
        assert!(f.grid.edit.delete_rows(&i, &[0]).is_some());
        f.grid.share_edits();
        f.grid.edit.review.open = true;
    }
    h.run_steps(3);
    h.get_by_label(COMPARE_DISK).click();
    h.run_steps(2);
    assert_eq!(h.state().compares.len(), 1, "a comparison tab opened");
    let start = Instant::now();
    while h.state().compares[0].ready().is_none() {
        assert!(start.elapsed() < Duration::from_secs(20), "files ready");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    h.state_mut().compares[0].setup.keys = vec![0];
    h.run_steps(3);
    h.get_by_role_and_label(egui::Role::Button, COMPARE_BUTTON)
        .click();
    let start = Instant::now();
    while h.state().compares[0].done.is_none() {
        assert!(start.elapsed() < Duration::from_secs(20), "compared");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    let done = h.state().compares[0].done.as_ref().unwrap();
    let c = &done.comparison.counts;
    assert_eq!((c.changed, c.removed, c.added, c.unchanged), (1, 1, 1, 1));
    assert!(h.state().compares[0].error.is_none());
}
