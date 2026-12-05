//! UI tests of the Health page (step 14): the check runs on a worker, the findings and the
//! column profile match the fixture manifests, Show rows and an empty count filter the
//! grid, the row-set chip takes the filter off, and frames stay fast while checking.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use gen_fixtures::manifest::Variant;
use rowray_app::grid::view::ViewStatus;
use rowray_app::grid::{GridState, HealthStatus, Page};
use rowray_app::open_file::FileState;
use rowray_app::ui::format_count;
use rowray_app::ui::grid::{
    CHECK_AGAIN, HEALTH_VIEW, REMOVE_ROWS, SHOW_ROWS, STOP_CHECK, empty_link_label, finding_text,
};
use rowray_app::{AppConfig, RowrayApp};
use rowray_core::check::FindingKind;
use rowray_core::view::FilterOp;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-health-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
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
    // Tall enough for the whole column profile of a 20-column file (only rows on screen
    // are drawn).
    Harness::builder()
        .with_size(egui::vec2(1300.0, 1300.0))
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(config),
        )
}

fn wait(h: &mut Harness<'static, RowrayApp>, what: &str, done: impl Fn(&RowrayApp) -> bool) {
    let start = Instant::now();
    loop {
        h.step();
        if done(h.state()) {
            h.run_steps(3);
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "timed out: {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn grid(app: &RowrayApp) -> &GridState {
    &app.active_file().unwrap().grid
}

fn ready(app: &RowrayApp) -> bool {
    app.active_file()
        .is_some_and(|f| matches!(f.state, FileState::Ready { .. }))
}

fn checked(app: &RowrayApp) -> bool {
    matches!(grid(app).health.status(), HealthStatus::Done(..))
}

fn view_idle(app: &RowrayApp) -> bool {
    matches!(grid(app).view.status(), ViewStatus::Idle)
}

fn variant(dir: &Path, file: &str) -> Variant {
    let m = gen_fixtures::variants::generate(dir, gen_fixtures::DEFAULT_SEED).unwrap();
    m.files.into_iter().find(|v| v.file == file).unwrap()
}

/// Opens `file` and its Health page, and waits for the check.
fn open_health(dir: &TempDir, file: &Path) -> Harness<'static, RowrayApp> {
    let mut h = harness(dir.config(vec![file.to_path_buf()]));
    wait(&mut h, "file ready", ready);
    h.get_by_role_and_label(egui::Role::Tab, HEALTH_VIEW)
        .click();
    wait(&mut h, "check done", checked);
    assert_eq!(grid(h.state()).page, Page::Health);
    h
}

#[test]
fn health_page_lists_the_manifest_findings_and_show_rows_filters_to_them() {
    let dir = TempDir::new("page");
    let v = variant(&dir.0, "health.csv");
    let m = v.checks.clone().unwrap();
    let mut h = open_health(&dir, &dir.0.join("health.csv"));
    let check = grid(h.state()).health.result().unwrap();
    assert_eq!(check.findings.len(), 7);
    // Every finding is listed in words; the summary names the rows checked.
    for f in &check.findings {
        h.get_by_label(&finding_text(f));
    }
    h.get_by_label_contains(&format!("Checked {} rows", format_count(2000)));
    h.get_by_label_contains("Nothing breaks rows; 7 things to look at.");
    assert_eq!(grid(h.state()).page, Page::Health);

    // Show rows of the spaces finding: only those rows, in the grid.
    let with_rows: Vec<_> = check
        .findings
        .iter()
        .filter(|f| !f.rows.is_empty())
        .collect();
    let k = with_rows
        .iter()
        .position(|f| f.kind == FindingKind::Spaces)
        .unwrap();
    h.get_all_by_label(SHOW_ROWS).nth(k).unwrap().click();
    h.run_steps(2);
    wait(&mut h, "view of the rows", |a| {
        view_idle(a) && grid(a).view.current().is_some()
    });
    let g = grid(h.state());
    assert_eq!(g.page, Page::Data);
    let rows: Vec<u64> = g
        .view
        .current()
        .unwrap()
        .rows()
        .iter()
        .map(|&r| u64::from(r))
        .collect();
    assert_eq!(rows, m.space_rows);
    h.get_by_label_contains("Health: Values with spaces");

    // × on the chip: every row again.
    h.get_by_label(REMOVE_ROWS).click();
    wait(&mut h, "all rows", |a| {
        view_idle(a) && grid(a).view.current().is_none()
    });
    assert!(grid(h.state()).view.applied().only.is_none());

    // Back to Health (no new check: the result is kept), then an empty count.
    h.get_by_role_and_label(egui::Role::Tab, HEALTH_VIEW)
        .click();
    h.run_steps(3);
    assert_eq!(grid(h.state()).health.jobs_started, 1);
    let fee = m.columns.iter().find(|c| c.column == 11).unwrap();
    assert!(fee.empty > 0);
    h.get_by_label(&empty_link_label("fee")).click();
    h.run_steps(2);
    wait(&mut h, "empty fee rows", |a| {
        view_idle(a) && grid(a).view.current().is_some()
    });
    let g = grid(h.state());
    assert_eq!(g.page, Page::Data);
    let c = &g.view.applied().conditions;
    assert_eq!((c.len(), c[0].column, c[0].op), (1, 11, FilterOp::Empty));
    assert_eq!(g.view.current().unwrap().len(), fee.empty);
}

#[test]
fn broken_rows_are_listed_first_and_show_their_rows() {
    let dir = TempDir::new("broken");
    let v = variant(&dir.0, "broken_rows.csv");
    let mut h = open_health(&dir, &dir.0.join("broken_rows.csv"));
    let check = grid(h.state()).health.result().unwrap();
    // Three field counts and the quote.
    assert_eq!(check.breaking(), 4);
    h.get_by_label_contains("4 problems that break rows.");
    h.get_by_label("Wrong number of fields: 21 instead of 20");
    h.get_by_label("Wrong number of fields: 17 instead of 20");
    h.get_by_label("Wrong number of fields: 22 instead of 20");
    // The unclosed quote: its Show rows is the fourth (field counts come first).
    let k = check
        .findings
        .iter()
        .position(|f| f.kind == FindingKind::UnclosedQuote)
        .unwrap();
    h.get_all_by_label(SHOW_ROWS).nth(k).unwrap().click();
    h.run_steps(2);
    wait(&mut h, "quote rows", |a| {
        view_idle(a) && grid(a).view.current().is_some()
    });
    let want: Vec<u32> = v
        .broken
        .iter()
        .filter(|b| b.kind == "unterminated_quote")
        .map(|b| b.record as u32)
        .collect();
    assert_eq!(grid(h.state()).view.current().unwrap().rows(), &want[..]);
}

#[test]
fn checking_keeps_frames_fast_and_can_be_stopped() {
    let dir = TempDir::new("big");
    let path = dir.0.join("tx.csv");
    gen_fixtures::transactions::generate(&path, 24 << 20, 5).unwrap();
    let mut h = harness(dir.config(vec![path]));
    wait(&mut h, "file ready", ready);
    h.get_by_role_and_label(egui::Role::Tab, HEALTH_VIEW)
        .click();
    h.run_steps(1);
    assert!(matches!(
        grid(h.state()).health.status(),
        HealthStatus::Running(_)
    ));
    // Frames while it runs: the work is on a worker (debug build, generous bound).
    let mut slowest = Duration::ZERO;
    for _ in 0..5 {
        let t = Instant::now();
        h.step();
        slowest = slowest.max(t.elapsed());
    }
    assert!(slowest < Duration::from_millis(250), "{slowest:?}");
    h.get_by_label(STOP_CHECK).click();
    h.run_steps(2);
    assert_eq!(grid(h.state()).health.status(), HealthStatus::Stopped);
    h.get_by_label(CHECK_AGAIN).click();
    wait(&mut h, "check done", checked);
    assert_eq!(grid(h.state()).health.jobs_started, 2);
    let check = grid(h.state()).health.result().unwrap();
    assert_eq!(check.columns.len(), 20);
    h.get_by_label_contains("No problems found.");
}

#[test]
#[ignore = "needs fixtures-data/transactions_1g.csv; run in release"]
fn reference_file_check_never_freezes_the_ui() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data");
    let dir = TempDir::new("1g");
    let mut h = harness(dir.config(vec![root.join("transactions_1g.csv")]));
    let start = Instant::now();
    while !ready(h.state()) {
        h.step();
        assert!(start.elapsed() < Duration::from_secs(60));
    }
    h.get_by_role_and_label(egui::Role::Tab, HEALTH_VIEW)
        .click();
    let start = Instant::now();
    let mut frames = Vec::new();
    while !checked(h.state()) {
        let t = Instant::now();
        h.step();
        frames.push(t.elapsed());
        std::thread::sleep(Duration::from_millis(4));
        assert!(start.elapsed() < Duration::from_secs(60));
    }
    let took = start.elapsed();
    frames.sort();
    let p = |q: f64| frames[((frames.len() - 1) as f64 * q) as usize];
    eprintln!(
        "1 GB check in the app: {took:.2?}; {} frames, p50 {:?} p99 {:?} max {:?}",
        frames.len(),
        p(0.5),
        p(0.99),
        frames.last().unwrap()
    );
    assert!(p(0.99) < Duration::from_millis(16));
    // The profile on screen: scroll frames.
    h.run_steps(3);
}
