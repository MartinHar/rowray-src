//! UI tests of the grid (step 06): virtualization, values as stored, frozen columns, column
//! actions (hide, show, move, resize, auto-fit), Go to row, keyboard, broken rows and the
//! cell detail pane. The grid paints its cells, so tests read what it drew from
//! `GridState::drawn` (recorded on request) and its state.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::grid::GridState;
use rowray_app::open_file::FileState;
use rowray_app::ui::grid::{
    AUTO_FIT, FREEZE, GOTO_HINT, GRID_LABEL, HIDE, NEXT_BROKEN, SHOW_ALL_COLUMNS,
};
use rowray_app::{AppConfig, RowrayApp};

/// A folder removed at the end of the test.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let p =
            std::env::temp_dir().join(format!("rowray-grid-{name}-{}-{nanos}", std::process::id()));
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

/// The app with `path` open, fully indexed, recording what the grid draws.
fn open(path: PathBuf) -> Harness<'static, RowrayApp> {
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
    let start = Instant::now();
    while !h
        .state()
        .files
        .first()
        .is_some_and(|f| matches!(f.state, FileState::Ready { .. }))
    {
        assert!(start.elapsed() < Duration::from_secs(20), "not indexed");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    grid_mut(&mut h).record_cells = true;
    // Columns are fitted on the first frame with rows; let it settle.
    h.run_steps(3);
    h
}

fn grid<'a>(h: &'a Harness<'_, RowrayApp>) -> &'a GridState {
    &h.state().files[0].grid
}

fn grid_mut<'a>(h: &'a mut Harness<'_, RowrayApp>) -> &'a mut GridState {
    &mut h.state_mut().files[0].grid
}

/// Text drawn in (row, column id), if that cell is on screen.
fn drawn(h: &Harness<'_, RowrayApp>, row: u64, column: usize) -> Option<String> {
    grid(h)
        .drawn
        .iter()
        .find(|c| c.row == row && c.column == column)
        .map(|c| c.text.clone())
}

fn drawn_x(h: &Harness<'_, RowrayApp>, row: u64, column: usize) -> Option<f32> {
    grid(h)
        .drawn
        .iter()
        .find(|c| c.row == row && c.column == column)
        .map(|c| c.x)
}

fn rows_on_screen(h: &Harness<'_, RowrayApp>) -> Vec<u64> {
    let mut r: Vec<u64> = grid(h).drawn.iter().map(|c| c.row).collect();
    r.dedup();
    r
}

/// `n` rows of `id,name,amount` with ids `000000`…
fn numbered(n: usize) -> Vec<u8> {
    let mut s = String::from("id,name,amount\n");
    for i in 0..n {
        s.push_str(&format!("{i:06},name {i},{}.50\n", i * 3));
    }
    s.into_bytes()
}

/// `cols` columns `c0…`, 20 rows of `r{row}c{col}`.
fn wide(cols: usize) -> Vec<u8> {
    let header: Vec<String> = (0..cols).map(|c| format!("c{c}")).collect();
    let mut s = header.join(",") + "\n";
    for r in 0..20 {
        let row: Vec<String> = (0..cols).map(|c| format!("r{r}c{c}")).collect();
        s.push_str(&(row.join(",") + "\n"));
    }
    s.into_bytes()
}

#[test]
fn only_the_rows_and_columns_on_screen_are_read() {
    let dir = TempDir::new("virtual");
    let mut h = open(dir.file("big.csv", &numbered(100_000)));
    let on_screen = rows_on_screen(&h);
    assert_eq!(on_screen.first(), Some(&0));
    assert!(on_screen.len() < 40, "{} rows drawn", on_screen.len());
    assert!(grid(&h).stats.rows_parsed <= on_screen.len() + 1);
    assert_eq!(drawn(&h, 0, 0).as_deref(), Some("000000"));

    // The middle, set directly, and the end, by keyboard.
    grid_mut(&mut h).scroll = 50_000.0;
    h.run_steps(2);
    assert_eq!(rows_on_screen(&h).first(), Some(&50_000));
    assert_eq!(drawn(&h, 50_000, 0).as_deref(), Some("050000"));
    assert!(grid(&h).stats.rows_parsed < 40);
    h.key_press_modifiers(Modifiers::COMMAND, Key::End);
    h.run_steps(2);
    assert_eq!(rows_on_screen(&h).last(), Some(&99_999));
    assert_eq!(drawn(&h, 99_999, 0).as_deref(), Some("099999"));
    assert_eq!(grid(&h).cursor, Some((99_999, 0)));
    h.get_by_label("Row 100\u{202f}000 of 100\u{202f}000");

    // 300 columns: only those on screen are drawn.
    let h = open(dir.file("wide.csv", &wide(300)));
    let cols = grid(&h).stats.columns_drawn;
    assert!(cols > 3 && cols < 60, "{cols} columns drawn");
}

#[test]
fn values_appear_exactly_as_stored() {
    let values = [
        "007",
        "00012345678901234567890",
        "1.50",
        "\"1,234.50\"",
        "2024-01-31",
        "31/01/2024",
        "\" padded \"",
        "-0",
        "1e3",
        "",
        "TRUE",
        "\"say \"\"hi\"\"\"",
    ];
    let expected = [
        "007",
        "00012345678901234567890",
        "1.50",
        "1,234.50",
        "2024-01-31",
        "31/01/2024",
        " padded ",
        "-0",
        "1e3",
        "",
        "TRUE",
        "say \"hi\"",
    ];
    // Two columns: a one-column row with an empty value would be a blank line (skipped).
    let mut text = String::from("v,end\n");
    for v in values {
        text.push_str(v);
        text.push_str(",end\n");
    }
    let dir = TempDir::new("asis");
    let h = open(dir.file("values.csv", text.as_bytes()));
    for (row, want) in expected.iter().enumerate() {
        assert_eq!(
            drawn(&h, row as u64, 0).as_deref(),
            Some(*want),
            "row {row}"
        );
    }
}

#[test]
fn frozen_columns_stay_while_the_rest_scroll() {
    let dir = TempDir::new("freeze");
    let mut h = open(dir.file("wide.csv", &wide(40)));
    h.get_by_role_and_label(egui::Role::ColumnHeader, "c1")
        .click_secondary();
    h.run();
    h.get_by_label(FREEZE).click();
    h.run();
    assert_eq!(grid(&h).layout.frozen(), 2);
    h.get_by_label_contains("2 columns frozen");
    let (x0, x1, x2) = (
        drawn_x(&h, 0, 0).unwrap(),
        drawn_x(&h, 0, 1).unwrap(),
        drawn_x(&h, 0, 2).unwrap(),
    );
    // Sideways to the last column (End).
    grid_mut(&mut h).cursor = Some((0, 0));
    h.key_press(Key::End);
    h.run_steps(2);
    assert!(grid(&h).scroll_x > 0.0);
    assert_eq!(drawn_x(&h, 0, 0), Some(x0), "frozen column moved");
    assert_eq!(drawn_x(&h, 0, 1), Some(x1), "frozen column moved");
    assert_ne!(drawn_x(&h, 0, 2), Some(x2), "column 2 should scroll");
    assert_eq!(drawn(&h, 0, 39).as_deref(), Some("r0c39"));
}

#[test]
fn columns_hide_show_move_resize_and_fit() {
    let dir = TempDir::new("columns");
    let mut h = open(dir.file("wide.csv", &wide(6)));
    // Hide c2, then show all from the strip.
    h.get_by_role_and_label(egui::Role::ColumnHeader, "c2")
        .click_secondary();
    h.run();
    h.get_by_label(HIDE).click();
    h.run_steps(2);
    assert_eq!(grid(&h).layout.visible(), [0, 1, 3, 4, 5]);
    assert_eq!(drawn(&h, 0, 2), None);
    // The strip and the columns panel both offer it.
    h.get_all_by_label(SHOW_ALL_COLUMNS).next().unwrap().click();
    h.run_steps(2);
    assert_eq!(grid(&h).layout.visible(), [0, 1, 2, 3, 4, 5]);
    assert_eq!(drawn(&h, 0, 2).as_deref(), Some("r0c2"));

    // Drag c3's header onto c0's.
    let from = h
        .get_by_role_and_label(egui::Role::ColumnHeader, "c3")
        .rect()
        .center();
    let to = h
        .get_by_role_and_label(egui::Role::ColumnHeader, "c0")
        .rect()
        .center();
    h.drag_at(from);
    h.run();
    for k in 1..=5 {
        h.hover_at(from + (to - from) * (k as f32 / 5.0));
        h.run();
    }
    h.drop_at(to);
    h.run_steps(2);
    assert_eq!(grid(&h).layout.visible(), [3, 0, 1, 2, 4, 5]);

    // Drag c0's right edge 80 points wider, then auto-fit it back.
    let fitted = grid(&h).layout.width(0);
    let edge = h
        .get_by_role_and_label(egui::Role::ColumnHeader, "c0")
        .rect()
        .right_center()
        - egui::vec2(2.0, 0.0);
    h.drag_at(edge);
    h.run();
    for k in 1..=4 {
        h.hover_at(edge + egui::vec2(20.0 * k as f32, 0.0));
        h.run();
    }
    h.drop_at(edge + egui::vec2(80.0, 0.0));
    h.run_steps(2);
    let wider = grid(&h).layout.width(0);
    assert!((wider - fitted - 80.0).abs() < 2.0, "{fitted} → {wider}");
    h.get_by_role_and_label(egui::Role::ColumnHeader, "c0")
        .click_secondary();
    h.run();
    h.get_by_label(AUTO_FIT).click();
    h.run_steps(2);
    assert!((grid(&h).layout.width(0) - fitted).abs() < 0.5);
}

#[test]
fn go_to_row_and_keyboard() {
    let dir = TempDir::new("goto");
    let mut h = open(dir.file("rows.csv", &numbered(5_000)));
    h.key_press_modifiers(Modifiers::COMMAND, Key::G);
    h.run_steps(2);
    h.get_by_label(GOTO_HINT).type_text("1 234");
    h.run();
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert_eq!(grid(&h).cursor, Some((1_233, 0)));
    assert_eq!(drawn(&h, 1_233, 0).as_deref(), Some("001233"));
    assert!(grid(&h).goto.is_none());
    // A bad number keeps the field open with a message.
    h.key_press_modifiers(Modifiers::COMMAND, Key::G);
    h.run_steps(2);
    h.get_by_label(GOTO_HINT).type_text("0");
    h.run();
    h.key_press(Key::Enter);
    h.run_steps(2);
    h.get_by_label_contains("Rows go from 1 to 5");
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(grid(&h).goto.is_none());

    // A click selects a cell; keys move it.
    h.get_by_label(GRID_LABEL).click();
    h.run();
    let (r, _) = grid(&h).cursor.unwrap();
    h.key_press(Key::ArrowDown);
    h.key_press(Key::ArrowRight);
    h.run();
    assert_eq!(grid(&h).cursor, Some((r + 1, 1)));
    h.key_press(Key::PageDown);
    h.run();
    assert!(grid(&h).cursor.unwrap().0 > r + 10);
    h.key_press(Key::End);
    h.run();
    assert_eq!(grid(&h).cursor.unwrap().1, 2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Home);
    h.run_steps(2);
    assert_eq!(grid(&h).cursor, Some((0, 2)));
    assert_eq!(rows_on_screen(&h).first(), Some(&0));
}

#[test]
fn broken_rows_are_marked_and_reachable() {
    let mut text = numbered(200);
    text.extend_from_slice(b"short,row\n");
    text.extend_from_slice(b"long,row,with,two,extra\n");
    let dir = TempDir::new("broken");
    let mut h = open(dir.file("broken.csv", &text));
    h.get_by_label_contains("2 broken rows");
    // Extra fields get their own columns, so nothing is out of sight.
    h.get_by_role_and_label(egui::Role::ColumnHeader, "extra 1");
    h.get_by_role_and_label(egui::Role::ColumnHeader, "extra 2");
    h.get_by_label(NEXT_BROKEN).click();
    h.run_steps(2);
    assert_eq!(grid(&h).cursor.map(|c| c.0), Some(200));
    assert_eq!(drawn(&h, 200, 0).as_deref(), Some("short"));
    assert_eq!(drawn(&h, 200, 2), None, "a missing field draws no text");
    h.get_by_label(NEXT_BROKEN).click();
    h.run_steps(2);
    assert_eq!(grid(&h).cursor.map(|c| c.0), Some(201));
    assert_eq!(drawn(&h, 201, 4).as_deref(), Some("extra"));
}

#[test]
fn detail_pane_shows_the_exact_value() {
    let dir = TempDir::new("detail");
    let mut h = open(dir.file(
        "notes.csv",
        b"id,note\n1,\"  two\nlines \"\n2,tab\there\x01\n",
    ));
    assert_eq!(drawn(&h, 0, 1).as_deref(), Some("  two\u{21b5}lines "));
    // Marks for a tab and a control character (drawn: the font has them).
    assert_eq!(drawn(&h, 1, 1).as_deref(), Some("tab\u{2192}here\u{25a1}"));
    grid_mut(&mut h).cursor = Some((0, 1));
    h.key_press(Key::Space);
    h.run_steps(2);
    assert!(grid(&h).detail_open);
    h.get_by_label_contains("1 line break(s)");
    h.get_by_label_contains("2 space(s) at the start");
    h.get_by_label_contains("1 space(s) at the end");
    let value = h
        .get_all_by_role(egui::accesskit::Role::MultilineTextInput)
        .find_map(|n| n.value())
        .unwrap_or_default();
    assert_eq!(value, "  two\nlines ");
    h.key_press(Key::Space);
    h.run();
    assert!(!grid(&h).detail_open);
}

#[test]
fn a_header_only_file_shows_no_rows() {
    let dir = TempDir::new("header-only");
    let mut h = open(dir.file("header.csv", b"a,b,c\n"));
    h.get_by_label("No rows");
    h.get_by_role_and_label(egui::Role::ColumnHeader, "c");
    // Keys on an empty grid do nothing (and don't panic).
    h.key_press(Key::ArrowDown);
    h.key_press_modifiers(Modifiers::COMMAND, Key::End);
    h.key_press(Key::Space);
    h.run_steps(2);
    assert!(grid(&h).cursor.is_none());
    assert!(grid(&h).drawn.is_empty());
    // An empty file is refused with a message at opening (step 03), before any grid.
}

/// Frame times while scrolling the 1 GB reference file (`fixtures-data/`, run
/// `gen-fixtures all` first). Run in release: `cargo test --release -p rowray-app --test grid
/// -- --ignored --nocapture`. Measures the app's UI pass (no GPU).
#[test]
#[ignore = "needs the 1 GB fixture; timing"]
fn scrolling_the_reference_file_stays_under_16_ms() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data/transactions_1g.csv");
    assert!(path.exists(), "missing {}", path.display());
    let mut h = open(path);
    grid_mut(&mut h).record_cells = false;
    let total = match &h.state().files[0].state {
        FileState::Ready { index, .. } => index.row_count(),
        _ => unreachable!(),
    };
    let mut times = Vec::new();
    let mut step = |h: &mut Harness<'_, RowrayApp>| {
        let t = Instant::now();
        h.step();
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    };
    // Wheel-like steps, big jumps across the file (cold pages), sideways.
    for k in 0..300 {
        grid_mut(&mut h).scroll += 3.0 + f64::from(k % 7);
        step(&mut h);
    }
    for k in 0..300u64 {
        grid_mut(&mut h).scroll = ((k * 7_919_993) % total) as f64;
        step(&mut h);
    }
    for k in 0..100 {
        grid_mut(&mut h).scroll_x = (k * 37) as f32;
        step(&mut h);
    }
    times.sort_by(f64::total_cmp);
    let at = |p: f64| times[((times.len() - 1) as f64 * p).round() as usize];
    println!(
        "{} frames: p50 {:.2} · p99 {:.2} · max {:.2} ms",
        times.len(),
        at(0.5),
        at(0.99),
        at(1.0)
    );
    assert!(at(0.99) < 16.0);
}
