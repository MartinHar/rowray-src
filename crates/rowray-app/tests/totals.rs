//! UI tests of selection and status bar totals (step 07): cells, ranges, rows, columns,
//! Cmd/Ctrl-click overlaps counted once, the status bar, copy on click, the skipped list,
//! mixed currencies, the per-column number format, and large selections on a worker with
//! Cancel while the UI keeps drawing.

use std::path::PathBuf;
use std::str::FromStr;
use std::time::{Duration, Instant};

use eframe::egui::{self, Event, Key, Modifiers, PointerButton};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::grid::{GridState, TotalsStatus};
use rowray_app::open_file::FileState;
use rowray_app::ui::grid::{FORMAT_COMMA, SKIPPED_TITLE};
use rowray_app::ui::{HEADER_LABEL, MIXED_CURRENCIES, SKIPPED_LABEL, SUM_LABEL, TOTALS_CANCEL};
use rowray_app::{AppConfig, RowrayApp};
use rowray_core::{Decimal, Totals};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-totals-{name}-{}-{nanos}",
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

/// The app with `path` open and fully indexed, recording what the grid draws.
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

/// Centre of the drawn cell (row, column id).
fn cell_pos(h: &Harness<'_, RowrayApp>, row: u64, column: usize) -> egui::Pos2 {
    let c = grid(h)
        .drawn
        .iter()
        .find(|c| c.row == row && c.column == column)
        .unwrap_or_else(|| panic!("cell ({row}, {column}) not on screen"));
    egui::pos2(c.x + 10.0, c.y + 11.0)
}

/// A click at `pos` with `modifiers` held.
fn click_at(h: &mut Harness<'_, RowrayApp>, pos: egui::Pos2, modifiers: Modifiers) {
    h.event(Event::ModifiersChanged(modifiers));
    h.event(Event::PointerMoved(pos));
    h.run();
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers,
    };
    h.event(button(true));
    h.run();
    h.event(button(false));
    // One frame, not `run()`: the release may start a totals worker, which repaints until
    // it is done (longer than `run()` allows on a busy machine); callers wait for it.
    h.step();
    h.event(Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(2);
}

fn click_cell(h: &mut Harness<'_, RowrayApp>, row: u64, column: usize, modifiers: Modifiers) {
    let p = cell_pos(h, row, column);
    click_at(h, p, modifiers);
}

/// Waits for the totals of the current selection.
fn totals(h: &mut Harness<'_, RowrayApp>) -> Totals {
    let start = Instant::now();
    loop {
        match grid(h).totals.status() {
            TotalsStatus::Done(t) => {
                h.run_steps(2);
                return (*t).clone();
            }
            TotalsStatus::Running(_) | TotalsStatus::Waiting => {}
            other => panic!("no totals: {other:?}"),
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "totals never came"
        );
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn dec(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

/// `n` rows of `id,name,amount`: amount of row `i` is `3i.50`.
fn numbered(n: usize) -> Vec<u8> {
    let mut s = String::from("id,name,amount\n");
    for i in 0..n {
        s.push_str(&format!("{i:06},name {i},{}.50\n", i * 3));
    }
    s.into_bytes()
}

/// Sum of the amounts of rows `rows`.
fn amounts(rows: std::ops::Range<u64>) -> Decimal {
    rows.map(|i| Decimal::new(i as i64 * 300 + 50, 2)).sum()
}

#[test]
fn cells_ranges_rows_and_overlaps() {
    let dir = TempDir::new("cells");
    let mut h = open(dir.file("n.csv", &numbered(30)));
    // One cell: no totals.
    click_cell(&mut h, 0, 2, Modifiers::NONE);
    assert_eq!(grid(&h).totals.status(), TotalsStatus::None);
    // Shift-click: rows 0..=4 of amount.
    click_cell(&mut h, 4, 2, Modifiers::SHIFT);
    let t = totals(&mut h);
    assert_eq!(t.sum, amounts(0..5));
    assert_eq!((t.count, t.numeric, t.skipped), (5, 5, 0));
    h.get_by_label_contains(&format!("{SUM_LABEL} 32.50"));
    // Cmd-click adds rows 2..=6 of amount: the overlap counts once.
    click_cell(&mut h, 2, 2, Modifiers::COMMAND);
    click_cell(&mut h, 6, 2, Modifiers::SHIFT);
    assert_eq!(grid(&h).selection.ranges().len(), 2);
    let t = totals(&mut h);
    assert_eq!(t.sum, amounts(0..7));
    assert_eq!(t.numeric, 7);
    // Cmd-click the header: the whole column, still each cell once.
    let header = h
        .get_by_role_and_label(egui::Role::ColumnHeader, "amount")
        .rect()
        .center();
    click_at(&mut h, header, Modifiers::COMMAND);
    let t = totals(&mut h);
    assert_eq!(t.sum, amounts(0..30));
    assert_eq!(t.numeric, 30);
    // A row number: the whole row (id 000003 is text: a leading-zero ID).
    let p = cell_pos(&h, 3, 0);
    click_at(&mut h, egui::pos2(p.x - 30.0, p.y), Modifiers::NONE);
    assert!(grid(&h).selection.row_selected(3));
    let t = totals(&mut h);
    assert_eq!((t.count, t.numeric, t.skipped), (3, 1, 2));
    assert_eq!(t.sum, dec("9.50"));
    // Drag from (1, id) to (2, amount): a 2 × 3 rectangle.
    let from = cell_pos(&h, 1, 0);
    let to = cell_pos(&h, 2, 2);
    h.drag_at(from);
    h.run();
    for k in 1..=4 {
        h.hover_at(from + (to - from) * (k as f32 / 4.0));
        h.run();
    }
    h.drop_at(to);
    h.run_steps(2);
    let t = totals(&mut h);
    assert_eq!(t.count, 6);
    assert_eq!(t.sum, amounts(1..3));
    // Cmd+A: everything; 90 cells, 30 amounts; ids and names skipped.
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    let t = totals(&mut h);
    assert_eq!((t.count, t.numeric, t.skipped), (90, 30, 60));
    // Esc: back to one cell, no totals.
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert_eq!(grid(&h).totals.status(), TotalsStatus::None);
    // Shift+arrows stretch from the cursor.
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
    h.run_steps(2);
    assert_eq!(totals(&mut h).count, 3);
}

#[test]
fn clicking_a_value_copies_it() {
    let dir = TempDir::new("copy");
    let mut h = open(dir.file("n.csv", &numbered(1200)));
    let header = h
        .get_by_role_and_label(egui::Role::ColumnHeader, "amount")
        .rect()
        .center();
    click_at(&mut h, header, Modifiers::NONE);
    let t = totals(&mut h);
    assert_eq!(t.sum, amounts(0..1200));
    let plain = t.sum.to_string();
    h.get_by_label_contains(&format!("{SUM_LABEL} ")).click();
    // The copy is in the output of the frame that saw the click.
    let mut copied: Vec<String> = Vec::new();
    for _ in 0..3 {
        h.step();
        copied.extend(
            h.output()
                .platform_output
                .commands
                .iter()
                .filter_map(|c| match c {
                    egui::OutputCommand::CopyText(t) => Some(t.clone()),
                    _ => None,
                }),
        );
    }
    assert_eq!(copied, [plain]);
    h.run_steps(2);
    h.get_by_label("Copied");
}

#[test]
fn skipped_cells_mixed_currencies_and_percent() {
    let dir = TempDir::new("mixed");
    let text = "case,value\n1,$10\n2,€5\n3,(50)\n4,abc\n5,\n6,12%\n7,007\n";
    let mut h = open(dir.file("m.csv", text.as_bytes()));
    let header = h
        .get_by_role_and_label(egui::Role::ColumnHeader, "value")
        .rect()
        .center();
    click_at(&mut h, header, Modifiers::NONE);
    let t = totals(&mut h);
    assert_eq!(t.sum, dec("-34.88"));
    assert_eq!((t.count, t.numeric, t.skipped, t.empty), (6, 4, 2, 1));
    assert_eq!(t.percent, 1);
    h.get_by_label(&format!("{MIXED_CURRENCIES}: EUR, USD"));
    // The list of skipped cells, and a jump to one.
    h.get_by_label(&format!("{SKIPPED_LABEL} 2")).click();
    h.run_steps(2);
    h.get_by_label(SKIPPED_TITLE);
    h.get_by_label("abc");
    h.get_by_label("007");
    h.get_by_label("Row 7").click();
    h.run_steps(2);
    assert_eq!(grid(&h).cursor, Some((6, 1)));
    // The selection (and its totals) stay.
    assert!(matches!(grid(&h).totals.status(), TotalsStatus::Done(_)));
}

#[test]
fn number_format_can_be_set_per_column() {
    let dir = TempDir::new("format");
    let text = "a,b\n1.234,x\n2.000,y\n";
    let mut h = open(dir.file("f.csv", text.as_bytes()));
    let header = h
        .get_by_role_and_label(egui::Role::ColumnHeader, "a")
        .rect()
        .center();
    click_at(&mut h, header, Modifiers::NONE);
    assert_eq!(totals(&mut h).sum, dec("3.234"));
    h.get_by_role_and_label(egui::Role::ColumnHeader, "a")
        .click_secondary();
    h.run();
    h.get_by_label(FORMAT_COMMA).click();
    h.run_steps(2);
    assert_eq!(grid(&h).formats[0], Some(rowray_core::NumberFormat::Comma));
    assert_eq!(totals(&mut h).sum, dec("3234"));
}

#[test]
fn large_selections_run_on_a_worker_and_can_be_cancelled() {
    let dir = TempDir::new("large");
    let path = dir.0.join("tx.csv");
    let m = gen_fixtures::transactions::generate(&path, 16 << 20, 7).unwrap();
    let mut h = open(path);
    // The whole amount column: on a worker; frames keep coming meanwhile.
    let header = h
        .get_by_role_and_label(egui::Role::ColumnHeader, "amount")
        .rect()
        .center();
    click_at(&mut h, header, Modifiers::NONE);
    let mut slowest = Duration::ZERO;
    let start = Instant::now();
    while !matches!(grid(&h).totals.status(), TotalsStatus::Done(_)) {
        let t = Instant::now();
        h.step();
        slowest = slowest.max(t.elapsed());
        assert!(start.elapsed() < Duration::from_secs(60));
    }
    assert_eq!(grid(&h).totals.jobs_started, 1);
    let want = m.sums.iter().find(|s| s.column == "amount").unwrap();
    let t = totals(&mut h);
    assert_eq!(t.sum, dec(&want.sum));
    assert_eq!(t.numeric, want.numeric_count);
    // Debug build, test harness: far above the release frame time, far below a freeze.
    assert!(
        slowest < Duration::from_millis(250),
        "slowest frame {slowest:?}"
    );

    // Everything, then Cancel from the status bar.
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    assert!(matches!(grid(&h).totals.status(), TotalsStatus::Running(_)));
    h.get_by_label(TOTALS_CANCEL).click();
    h.run_steps(2);
    assert_eq!(grid(&h).totals.status(), TotalsStatus::Cancelled);
    // A new selection while a job runs replaces it.
    h.get_by_label("Add up again").click();
    h.run_steps(2);
    assert!(matches!(grid(&h).totals.status(), TotalsStatus::Running(_)));
    // fee is off screen: the columns panel scrolls the grid to it.
    h.get_by_role_and_label(egui::Role::Button, "fee").click();
    h.run_steps(2);
    let header = h
        .get_by_role_and_label(egui::Role::ColumnHeader, "fee")
        .rect()
        .center();
    click_at(&mut h, header, Modifiers::NONE);
    let t = totals(&mut h);
    let fee = m.sums.iter().find(|s| s.column == "fee").unwrap();
    assert_eq!(t.sum, dec(&fee.sum));
}

/// Whole-column totals of the 1 GB reference file in the app, timing every frame. Run with
/// `cargo test --release -p rowray-app --test totals -- --ignored --nocapture`.
#[test]
#[ignore = "needs the 1 GB fixture; timing"]
fn reference_file_column_total_keeps_frames_short() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data");
    let manifest: gen_fixtures::manifest::TransactionsManifest = serde_json::from_slice(
        &std::fs::read(root.join("transactions_1g.csv.manifest.json")).unwrap(),
    )
    .unwrap();
    let mut h = open(root.join("transactions_1g.csv"));
    for column in ["amount", "price"] {
        let header = h
            .get_by_role_and_label(egui::Role::ColumnHeader, column)
            .rect()
            .center();
        let t0 = Instant::now();
        click_at(&mut h, header, Modifiers::NONE);
        let mut frames = Vec::new();
        while !matches!(grid(&h).totals.status(), TotalsStatus::Done(_)) {
            let t = Instant::now();
            h.step();
            frames.push(t.elapsed());
            std::thread::sleep(Duration::from_millis(2));
        }
        let took = t0.elapsed();
        frames.sort();
        let max = frames.last().copied().unwrap_or_default();
        let t = totals(&mut h);
        let want = manifest.sums.iter().find(|s| s.column == column).unwrap();
        println!(
            "{column}: sum {} in {took:?}, {} frames meanwhile, slowest {max:?}",
            t.sum,
            frames.len()
        );
        assert_eq!(t.sum, dec(&want.sum));
        assert!(max < Duration::from_millis(16), "{max:?}");
    }
}

/// Rects of the header chip and the sum in the status bar.
fn header_and_sum(h: &Harness<'_, RowrayApp>) -> (egui::Rect, egui::Rect) {
    let header = h.get_by_label(HEADER_LABEL).rect();
    let sum = h.get_by_label_contains(&format!("{SUM_LABEL} ")).rect();
    (header, sum)
}

#[test]
fn sum_and_count_stay_on_the_line_when_narrow() {
    let dir = TempDir::new("narrow");
    let mut h = open(dir.file("n.csv", &numbered(30)));
    click_cell(&mut h, 0, 2, Modifiers::NONE);
    click_cell(&mut h, 9, 2, Modifiers::SHIFT);
    totals(&mut h);
    h.run_steps(3);
    // Wide: one line, the totals right of the chips.
    let (header, sum) = header_and_sum(&h);
    assert!(
        (header.center().y - sum.center().y).abs() < 2.0,
        "{header:?} {sum:?}"
    );
    assert!(sum.left() > header.right());
    // Narrow: Sum and Count keep their line, inside the window; the chips give way
    // rather than being drawn under them.
    for width in [900.0, 640.0, 520.0] {
        h.set_size(egui::vec2(width, 800.0));
        h.run_steps(4);
        let sum = h.get_by_label_contains(&format!("{SUM_LABEL} ")).rect();
        let count = h.get_by_label_contains("Count ").rect();
        assert!(
            (sum.center().y - count.center().y).abs() < 2.0,
            "{sum:?} {count:?}"
        );
        assert!(
            count.right() <= width + 1.0,
            "Count inside at {width}: {count:?}"
        );
        if let Some(header) = h.query_by_label(HEADER_LABEL) {
            let header = header.rect();
            assert!(
                header.right() <= sum.left(),
                "chips left of the totals at {width}: {header:?} {sum:?}"
            );
        }
    }
    // Wide again: the chips are back.
    h.set_size(egui::vec2(1400.0, 800.0));
    h.run_steps(4);
    let (header, sum) = header_and_sum(&h);
    assert!(
        (header.center().y - sum.center().y).abs() < 2.0,
        "{header:?} {sum:?}"
    );
}

#[test]
fn sum_shows_a_dash_when_nothing_is_numeric() {
    let dir = TempDir::new("text-sum");
    let mut h = open(dir.file("t.csv", &numbered(10)));
    // Column 1 is `name`: text only.
    click_cell(&mut h, 0, 1, Modifiers::NONE);
    click_cell(&mut h, 4, 1, Modifiers::SHIFT);
    let t = totals(&mut h);
    assert_eq!(t.numeric, 0);
    h.run_steps(3);
    h.get_by_label(&format!("{SUM_LABEL} —"));
    h.get_by_label_contains("Count ");
}

#[test]
fn narrow_toolbar_keeps_one_line_with_a_more_menu() {
    let dir = TempDir::new("more");
    let mut h = open(dir.file("m.csv", &numbered(10)));
    h.set_size(egui::vec2(1000.0, 800.0));
    h.run_steps(6);
    // Go to row, Show spaces and Cell details moved into More.
    assert!(h.query_by_label(rowray_app::ui::grid::GOTO_LABEL).is_none());
    let more = h.get_by_label(rowray_app::ui::grid::MORE_LABEL).rect();
    let filter = h.get_by_label(rowray_app::ui::grid::FILTER_LABEL).rect();
    assert!(
        (more.center().y - filter.center().y).abs() < 2.0,
        "one line"
    );
    h.get_by_label(rowray_app::ui::grid::MORE_LABEL).click();
    h.run_steps(2);
    h.get_by_label(rowray_app::ui::grid::DETAILS_LABEL).click();
    h.run_steps(2);
    assert!(h.state().files[0].grid.detail_open);
    // Wide: the buttons are back in the bar.
    h.set_size(egui::vec2(1700.0, 800.0));
    h.run_steps(6);
    assert!(h.query_by_label(rowray_app::ui::grid::MORE_LABEL).is_none());
    h.get_by_label(rowray_app::ui::grid::GOTO_LABEL);
}
