//! UI tests of copy and export (step 10): Cmd/Ctrl+C (TSV, one cell as its value) and
//! Cmd/Ctrl+Shift+C (Markdown), through sort, filter and hidden columns; the "Copy and
//! export" dialog (formats, headers, preview); a large copy on a worker; export of the
//! rows shown that reads back identical; formula protection; never over an open file.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Event, Key, Modifiers, PointerButton};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use rowray_app::grid::GridState;
use rowray_app::grid::selection::{Kind, Mode};
use rowray_app::open_file::FileState;
use rowray_app::ui::grid::{
    COPY_BUTTON, COPY_TAB, EVERY_COLUMN, EXPORT_BUTTON, EXPORT_GO, OUT_TITLE, PROTECT,
    SHOWN_COLUMNS, WITH_HEADERS,
};
use rowray_app::{AppConfig, RowrayApp};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let p =
            std::env::temp_dir().join(format!("rowray-out-{name}-{}-{nanos}", std::process::id()));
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

/// The app with `path` open and fully indexed.
fn open(path: PathBuf) -> Harness<'static, RowrayApp> {
    let config = AppConfig {
        files: vec![path],
        ..AppConfig::default()
    };
    let mut h = Harness::builder()
        .with_size(egui::vec2(1400.0, 800.0))
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(config),
        );
    let start = Instant::now();
    while !h
        .state()
        .files
        .first()
        .is_some_and(|f| matches!(f.state, FileState::Ready { .. }))
    {
        assert!(start.elapsed() < Duration::from_secs(30), "not indexed");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    grid_mut(&mut h).record_cells = true;
    h.run_steps(3);
    h
}

fn grid<'a>(h: &'a Harness<'_, RowrayApp>) -> &'a GridState {
    &h.state().files[0].grid
}

fn grid_mut<'a>(h: &'a mut Harness<'_, RowrayApp>) -> &'a mut GridState {
    &mut h.state_mut().files[0].grid
}

/// Clicks the drawn cell (row position, column id).
fn click_cell(h: &mut Harness<'_, RowrayApp>, row: u64, column: usize) {
    let c = grid(h)
        .drawn
        .iter()
        .find(|c| c.row == row && c.column == column)
        .unwrap_or_else(|| panic!("cell ({row}, {column}) not on screen"));
    let pos = egui::pos2(c.x + 10.0, c.y + 11.0);
    h.event(Event::PointerMoved(pos));
    h.run();
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.run();
    }
    h.run_steps(2);
}

/// Text the app put on the clipboard over the next frames (waits for a worker).
fn copied(h: &mut Harness<'_, RowrayApp>) -> String {
    let start = Instant::now();
    loop {
        h.step();
        let text = h
            .output()
            .platform_output
            .commands
            .iter()
            .find_map(|c| match c {
                egui::OutputCommand::CopyText(t) => Some(t.clone()),
                _ => None,
            });
        if let Some(t) = text {
            h.run_steps(2);
            return t;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "nothing copied");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Cmd/Ctrl+Shift+C as one key-down event (a step runs a frame per queued event, and the
/// copy must be in the frame the test reads).
fn copy_markdown(h: &mut Harness<'_, RowrayApp>) {
    h.event(Event::Key {
        key: Key::C,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND | Modifiers::SHIFT,
    });
}

/// The note at the bottom of the grid, once there is one.
fn note(h: &mut Harness<'_, RowrayApp>) -> String {
    let start = Instant::now();
    loop {
        h.step();
        let g = grid(h);
        if g.out.running().is_none()
            && let Some(n) = &g.out.note
        {
            return n.text.clone();
        }
        assert!(start.elapsed() < Duration::from_secs(60), "no note");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn select(h: &mut Harness<'_, RowrayApp>, from: (u64, usize), to: (u64, usize)) {
    let g = grid_mut(h);
    g.selection.click(Kind::Cell, from.0, from.1, Mode::Replace);
    g.selection.click(Kind::Cell, to.0, to.1, Mode::Extend);
    g.cursor = Some(to);
    h.run_steps(2);
}

const TABLE: &str = "id,name,amount,note\n\
                     1,Ann,10.50,plain\n\
                     2,Bob,=SUM(A1),\"two\nlines\"\n\
                     3,Cy,-3,@team\n\
                     4,Di,7,\"a, b\"\n";

#[test]
fn keys_copy_tsv_and_markdown() {
    let dir = TempDir::new("keys");
    let mut h = open(dir.file("t.csv", TABLE.as_bytes()));
    // One cell: its value as stored, no quotes.
    click_cell(&mut h, 1, 3);
    h.event(Event::Copy);
    assert_eq!(copied(&mut h), "two\nlines");
    assert_eq!(note(&mut h), "Copied 1 cell");
    // A range: TSV without headers, quoted where Excel needs it.
    select(&mut h, (0, 1), (1, 3));
    h.event(Event::Copy);
    assert_eq!(
        copied(&mut h),
        "Ann\t10.50\tplain\nBob\t=SUM(A1)\t\"two\nlines\""
    );
    assert!(note(&mut h).starts_with("Copied 2 rows × 3 columns as TSV"));
    // Cmd+Shift+C: Markdown with the column names.
    copy_markdown(&mut h);
    assert_eq!(
        copied(&mut h),
        "| name | amount | note |\n| --- | --- | --- |\n| Ann | 10.50 | plain |\n| Bob | =SUM(A1) | two<br>lines |"
    );
}

#[test]
fn copy_follows_sort_and_hidden_columns() {
    let dir = TempDir::new("view");
    let mut h = open(dir.file("t.csv", TABLE.as_bytes()));
    // Sort by id descending, hide "name", move "note" first.
    grid_mut(&mut h).view.sort_by(0, true);
    for _ in 0..200 {
        h.step();
        if grid(&h).view.current().is_some_and(|v| v.is_sorted()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    grid_mut(&mut h).layout.set_hidden(1, true);
    grid_mut(&mut h).layout.move_before(3, Some(0));
    h.run_steps(3);
    assert_eq!(grid(&h).layout.visible(), [3, 0, 2]);
    // Rows 0..=1 of the view are ids 4 and 3; every shown column.
    select(&mut h, (0, 0), (1, 2));
    copy_markdown(&mut h);
    assert_eq!(
        copied(&mut h),
        "| note | id | amount |\n| --- | --- | --- |\n| a, b | 4 | 7 |\n| @team | 3 | -3 |"
    );
}

#[test]
fn dialog_copies_in_the_chosen_format() {
    let dir = TempDir::new("dialog");
    let mut h = open(dir.file("t.csv", TABLE.as_bytes()));
    select(&mut h, (0, 0), (1, 1));
    h.get_by_role_and_label(egui::Role::Button, COPY_BUTTON)
        .click();
    h.run_steps(2);
    h.get_by_label_contains(OUT_TITLE);
    h.get_by_label_contains("Selection: 2 rows × 2 columns");
    // The preview shows the TSV with headers (tabs drawn as ⇥).
    h.get_by_label_contains("id  ⇥ name");
    h.get_by_role_and_label(egui::Role::Button, "JSON").click();
    h.run_steps(2);
    h.get_by_role_and_label(egui::Role::Button, "Copy as JSON")
        .click();
    assert_eq!(
        copied(&mut h),
        "[\n  {\"id\": \"1\", \"name\": \"Ann\"},\n  {\"id\": \"2\", \"name\": \"Bob\"}\n]"
    );
    assert!(grid(&h).out.dialog.is_none(), "the dialog closes");
    // Again, CSV without headers; the dialog remembers the format.
    h.get_by_role_and_label(egui::Role::Button, COPY_BUTTON)
        .click();
    h.run_steps(2);
    h.get_by_role_and_label(egui::Role::Button, "CSV").click();
    h.get_by_role_and_label(egui::Role::CheckBox, WITH_HEADERS)
        .click();
    h.run_steps(2);
    h.get_by_role_and_label(egui::Role::Button, "Copy as CSV")
        .click();
    assert_eq!(copied(&mut h), "1,Ann\n2,Bob");
    // Nothing selected: the dialog says so and can't copy.
    grid_mut(&mut h).selection.clear();
    grid_mut(&mut h).cursor = None;
    h.get_by_role_and_label(egui::Role::Button, COPY_BUTTON)
        .click();
    h.run_steps(2);
    h.get_by_label_contains("Select cells in the grid first");
    assert!(
        h.get_by_role_and_label(egui::Role::Button, "Copy as CSV")
            .accesskit_node()
            .is_disabled()
    );
    h.get_by_role_and_label(egui::Role::Button, COPY_TAB);
}

#[test]
fn large_copy_runs_on_a_worker() {
    let dir = TempDir::new("large");
    let mut text = String::from("id,name\n");
    for i in 0..40_000 {
        text.push_str(&format!("{i},name number {i}\n"));
    }
    let mut h = open(dir.file("big.csv", text.as_bytes()));
    grid_mut(&mut h).selection.select_all();
    h.run_steps(2);
    h.event(Event::Copy);
    h.step();
    assert!(
        grid(&h).out.running().is_some(),
        "a large copy runs on a worker"
    );
    let t = copied(&mut h);
    assert_eq!(t.lines().count(), 40_000);
    assert!(t.starts_with("0\tname number 0\n1\t"));
    let n = note(&mut h);
    let want = format!(
        "Copied {} rows × 2 columns as TSV",
        rowray_app::ui::format_count(40_000)
    );
    assert!(n.starts_with(&want), "{n}");
}

fn export_now(h: &mut Harness<'_, RowrayApp>, target: PathBuf) -> String {
    grid_mut(h).out.export_path = Some(target);
    h.get_by_role_and_label(egui::Role::Button, EXPORT_BUTTON)
        .click();
    h.run_steps(2);
    h.get_by_role_and_label(egui::Role::Button, EXPORT_GO)
        .click();
    h.run_steps(1);
    note(h)
}

#[test]
fn export_writes_the_rows_shown() {
    let dir = TempDir::new("export");
    let source = dir.file("t.csv", TABLE.as_bytes());
    let mut h = open(source.clone());
    // Everything: reads back identical to the source.
    let all = dir.0.join("all.csv");
    let n = export_now(&mut h, all.clone());
    assert_eq!(n, "Exported 4 rows to all.csv");
    assert_eq!(std::fs::read_to_string(&all).unwrap(), TABLE);
    // Sorted by id descending, "name" hidden, formula protection on.
    grid_mut(&mut h).view.sort_by(0, true);
    for _ in 0..200 {
        h.step();
        if grid(&h).view.current().is_some_and(|v| v.is_sorted()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    grid_mut(&mut h).layout.set_hidden(1, true);
    h.run_steps(2);
    grid_mut(&mut h).out.export_path = Some(dir.0.join("shown.csv"));
    h.get_by_role_and_label(egui::Role::Button, EXPORT_BUTTON)
        .click();
    h.run_steps(2);
    h.get_by_label_contains("The 4 rows shown, in this order");
    h.get_by_label(EVERY_COLUMN);
    h.get_by_label(SHOWN_COLUMNS).click();
    h.get_by_role_and_label(egui::Role::CheckBox, PROTECT)
        .click();
    h.run_steps(2);
    h.get_by_role_and_label(egui::Role::Button, EXPORT_GO)
        .click();
    h.run_steps(1);
    let n = note(&mut h);
    assert_eq!(
        n,
        "Exported 4 rows to shown.csv · 2 values got ' in front (formula protection)"
    );
    assert_eq!(
        std::fs::read_to_string(dir.0.join("shown.csv")).unwrap(),
        "id,amount,note\n4,7,\"a, b\"\n3,-3,'@team\n2,'=SUM(A1),\"two\nlines\"\n1,10.50,plain\n"
    );
    // Over the open file: refused, the source unchanged.
    let n = export_now(&mut h, source.clone());
    assert!(n.contains("is open in Rowray"), "{n}");
    assert!(grid(&h).out.note.as_ref().is_some_and(|n| n.error));
    assert_eq!(std::fs::read_to_string(&source).unwrap(), TABLE);
}
