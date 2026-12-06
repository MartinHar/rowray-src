//! UI tests of sort and filter (step 09): the header menu sorts (file row numbers kept,
//! notes for cells that aren't numbers), the filter bar, totals and search following the
//! view, Go to row of a filtered-out row, a bad value, Clear, and the 1 GB file.

use std::path::PathBuf;
use std::str::FromStr;
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::grid::search::Phase;
use rowray_app::grid::view::ViewStatus;
use rowray_app::grid::{GridState, TotalsStatus};
use rowray_app::open_file::FileState;
use rowray_app::ui::grid::{
    ADD_CONDITION, APPLY_FILTER, CLEAR_VIEW, FILTER_LABEL, GOTO_HINT, SEARCH_HINT, SORT_ASC,
    SORT_DESC,
};
use rowray_app::{AppConfig, RowrayApp};
use rowray_core::view::{Condition, FilterOp};
use rowray_core::{Decimal, Totals};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-view-ui-{name}-{}-{nanos}",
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
    wait(&mut h, "indexed", |app| {
        app.files
            .first()
            .is_some_and(|f| matches!(f.state, FileState::Ready { .. }))
    });
    grid_mut(&mut h).record_cells = true;
    h.run_steps(3);
    h
}

fn wait(h: &mut Harness<'_, RowrayApp>, what: &str, done: impl Fn(&RowrayApp) -> bool) {
    let start = Instant::now();
    while !done(h.state()) {
        assert!(start.elapsed() < Duration::from_secs(60), "{what}");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_steps(3);
}

/// Runs frames until the UI stops asking for repaints (60 s at most). A sort or filter
/// worker repaints until it is done, which on a busy machine takes longer than
/// `Harness::run`'s few frames.
fn settle(h: &mut Harness<'_, RowrayApp>) {
    let start = Instant::now();
    while h.try_run().is_err() {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "UI never settled"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn grid<'a>(h: &'a Harness<'_, RowrayApp>) -> &'a GridState {
    &h.state().files[0].grid
}

fn grid_mut<'a>(h: &'a mut Harness<'_, RowrayApp>) -> &'a mut GridState {
    &mut h.state_mut().files[0].grid
}

/// Waits until the view changed from `generation` and nothing runs.
fn wait_view(h: &mut Harness<'_, RowrayApp>, generation: u64) {
    wait(h, "view", |app| {
        let v = &app.files[0].grid.view;
        v.generation() != generation && v.status() == ViewStatus::Idle
    });
}

/// Right-clicks the header `column` and picks `item`; waits for the new view.
fn header_menu(h: &mut Harness<'_, RowrayApp>, column: &str, item: &str) {
    let generation = grid(h).view.generation();
    h.get_by_role_and_label(egui::Role::ColumnHeader, column)
        .click_secondary();
    settle(h);
    h.get_by_label(item).click();
    settle(h);
    wait_view(h, generation);
}

/// The texts drawn in column `id`, top row first.
fn column_texts(h: &Harness<'_, RowrayApp>, id: usize) -> Vec<String> {
    let mut cells: Vec<_> = grid(h)
        .drawn
        .iter()
        .filter(|c| c.column == id)
        .map(|c| (c.row, c.text.clone()))
        .collect();
    cells.sort();
    cells.into_iter().map(|(_, t)| t).collect()
}

fn totals(h: &mut Harness<'_, RowrayApp>) -> Totals {
    let start = Instant::now();
    loop {
        match grid(h).totals.status() {
            TotalsStatus::Done(t) => return (*t).clone(),
            TotalsStatus::Running(_) | TotalsStatus::Waiting | TotalsStatus::None => {}
            other => panic!("no totals: {other:?}"),
        }
        assert!(start.elapsed() < Duration::from_secs(60), "totals");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn search_for(h: &mut Harness<'_, RowrayApp>, text: &str) -> u64 {
    {
        let s = &mut grid_mut(h).search;
        s.text.clear();
    }
    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run_steps(2);
    h.get_by_label(SEARCH_HINT).type_text(text);
    settle(h);
    h.key_press(Key::Enter);
    settle(h);
    wait(h, "search", |app| {
        app.files[0]
            .grid
            .search
            .results()
            .is_some_and(|r| r.phase == Phase::Done)
    });
    grid(h).search.results().map_or(0, |r| r.count)
}

#[test]
fn header_menu_sorts_and_keeps_file_row_numbers() {
    let dir = TempDir::new("sort");
    let path = dir.file(
        "s.csv",
        b"id,sym,amount\n1,AAPL,10.50\n2,MSFT,(3)\n3,AAPL,n/a\n4,MSFT,\n5,AAPL,100\n6,AAPL,10.5\n",
    );
    let mut h = open(path);
    header_menu(&mut h, "amount", SORT_DESC);
    // Numbers largest first (10.50 and 10.5 are equal: file order), then text, then empty.
    let v = grid(&h).view.current().unwrap().clone();
    assert_eq!(v.rows(), [4, 0, 5, 1, 2, 3]);
    assert_eq!(column_texts(&h, 0), ["5", "1", "6", "2", "3", "4"]);
    // The row-number column shows the file's numbers: Go to row 1 lands on position 1.
    h.get_by_label("sorted by amount (largest first)");
    h.get_by_label("1 cells in \"amount\" aren't numbers: they come after them, sorted as text.");
    h.get_by_label("1 cells in \"amount\" are empty or missing: they come last.");
    // Ascending: numbers smallest first, then the text and the empty cell still last.
    header_menu(&mut h, "amount", SORT_ASC);
    let v = grid(&h).view.current().unwrap().clone();
    assert_eq!(v.rows(), [1, 0, 5, 4, 2, 3]);
    // Clear: back to file order, no view.
    let generation = grid(&h).view.generation();
    h.get_by_label(CLEAR_VIEW).click();
    settle(&mut h);
    wait_view(&mut h, generation);
    assert!(grid(&h).view.current().is_none());
    assert_eq!(column_texts(&h, 0), ["1", "2", "3", "4", "5", "6"]);
}

#[test]
fn filter_bar_with_totals_search_and_go_to_row() {
    let dir = TempDir::new("filter");
    let mut text = String::from("id,sym,amount\n");
    let syms = ["AAPL", "MSFT", "IBM"];
    for i in 0..300 {
        text.push_str(&format!("{i:06},{},{i}.50\n", syms[i % 3]));
    }
    let mut h = open(dir.file("f.csv", text.as_bytes()));

    // Filter sym = AAPL through the bar.
    h.get_by_label(FILTER_LABEL).click();
    settle(&mut h);
    h.get_by_label(ADD_CONDITION).click();
    settle(&mut h);
    grid_mut(&mut h).view.draft.conditions[0] = Condition {
        column: 1,
        op: FilterOp::Equals,
        value: "AAPL".into(),
        value2: String::new(),
    };
    settle(&mut h);
    let generation = grid(&h).view.generation();
    h.get_by_label(APPLY_FILTER).click();
    settle(&mut h);
    wait_view(&mut h, generation);
    assert_eq!(grid(&h).view.current().unwrap().len(), 100);
    h.get_by_label("Showing 100 of 300 rows");
    assert!(column_texts(&h, 1).iter().all(|s| s == "AAPL"));

    // Sorted by amount, largest first; the whole amount column adds up the AAPL rows only.
    header_menu(&mut h, "amount", SORT_DESC);
    h.get_by_label("Showing 100 of 300 rows · sorted by amount (largest first)");
    assert_eq!(column_texts(&h, 2)[0], "297.50");
    h.get_by_role_and_label(egui::Role::ColumnHeader, "amount")
        .click();
    h.run_steps(2);
    let want: Decimal = (0..300)
        .filter(|i| i % 3 == 0)
        .map(|i| Decimal::from_str(&format!("{i}.50")).unwrap())
        .sum();
    let t = totals(&mut h);
    assert_eq!(t.sum, want);
    assert_eq!(t.numeric, 100);

    // Search only looks at the rows shown.
    assert_eq!(search_for(&mut h, "MSFT"), 0);
    assert_eq!(search_for(&mut h, "AAPL"), 100);
    let first = grid(&h).search.results().unwrap().hits[0];
    assert_eq!(first.row, 0, "the first match is the top row shown");

    // Go to a row the filter hides: a clear message; to one it shows: there. At this width
    // the button may be in the toolbar's More menu.
    if let Some(more) = h.query_by_label(rowray_app::ui::grid::MORE_LABEL) {
        more.click();
        h.run_steps(2);
    }
    h.get_by_label(rowray_app::ui::grid::GOTO_LABEL).click();
    h.run_steps(2);
    h.get_by_label(GOTO_HINT).type_text("2");
    settle(&mut h);
    h.key_press(Key::Enter);
    h.run_steps(2);
    h.get_by_label("Row 2 doesn't pass the filter.");
    let edit = h.get_by_label(GOTO_HINT);
    edit.focus();
    settle(&mut h);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.get_by_label(GOTO_HINT).type_text("4");
    settle(&mut h);
    h.key_press(Key::Enter);
    h.run_steps(2);
    // Row 4 is id 000003, amount 3.50: the smallest shown but one (0.50 is last).
    assert_eq!(grid(&h).cursor.map(|(r, _)| r), Some(98));

    // Clear: every row again; the search runs again on them.
    let generation = grid(&h).view.generation();
    h.get_by_label(CLEAR_VIEW).click();
    settle(&mut h);
    wait_view(&mut h, generation);
    wait(&mut h, "search again", |app| {
        app.files[0]
            .grid
            .search
            .results()
            .is_some_and(|r| r.phase == Phase::Done)
    });
    assert!(grid(&h).view.current().is_none());
    assert_eq!(grid(&h).search.results().unwrap().count, 100);
}

#[test]
fn a_bad_number_says_what_is_wrong() {
    let dir = TempDir::new("bad");
    let mut h = open(dir.file("b.csv", b"a,b\n1,2\n3,4\n"));
    {
        let v = &mut grid_mut(&mut h).view;
        v.add_condition(1);
        v.draft.conditions[0].op = FilterOp::AtLeast;
        v.draft.conditions[0].value = "abc".into();
    }
    settle(&mut h);
    h.get_by_label(APPLY_FILTER).click();
    h.run_steps(3);
    h.get_by_label("Type a number for \"number ≥\" (dot decimal (1,234.56) in this column).");
    assert!(grid(&h).view.current().is_none());
    assert_eq!(grid(&h).view.jobs_started, 0);
}

/// Sort the 1 GB reference file from the header in the app. Run with
/// `cargo test --release -p rowray-app --test view -- --ignored --nocapture`.
#[test]
#[ignore = "needs fixtures-data/transactions_1g.csv; timing"]
fn reference_file_sort_in_the_app() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data");
    let mut h = open(root.join("transactions_1g.csv"));
    for (item, label) in [(SORT_DESC, "desc"), (SORT_ASC, "asc")] {
        let generation = grid(&h).view.generation();
        h.get_by_role_and_label(egui::Role::ColumnHeader, "amount")
            .click_secondary();
        settle(&mut h);
        h.get_by_label(item).click();
        let t0 = Instant::now();
        let mut slowest = Duration::ZERO;
        while grid(&h).view.generation() == generation {
            let f = Instant::now();
            h.step();
            slowest = slowest.max(f.elapsed());
            assert!(t0.elapsed() < Duration::from_secs(30), "sort never ended");
            std::thread::sleep(Duration::from_millis(2));
        }
        let took = t0.elapsed();
        println!("sort amount {label}: {took:?}, slowest frame {slowest:?}");
        assert!(took < Duration::from_secs(5), "{took:?}");
        assert!(slowest < Duration::from_millis(50), "{slowest:?}");
        h.run_steps(2);
    }
    let v = grid(&h).view.current().unwrap().clone();
    assert_eq!(v.len(), 5_111_750);
}
