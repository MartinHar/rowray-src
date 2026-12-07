//! Screenshots for the public README, rendered offscreen (wgpu) from the real app on
//! generated data only: never a capture of the desktop, never a user's file.
//!
//! `cargo test -p rowray-app --test readme_screens -- --ignored`; the PNGs go to
//! `$ROWRAY_SCREENS` (default `target/readme-screens`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Event, Key, Modifiers, PointerButton};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::compare::KeyState;
use rowray_app::grid::search::Phase;
use rowray_app::grid::{HealthStatus, TotalsStatus};
use rowray_app::open_file::FileState;
use rowray_app::settings::ThemeChoice;
use rowray_app::ui::grid::{HEALTH_VIEW, RESULTS, SEARCH_HINT};
use rowray_app::{Action, AppConfig, RowrayApp};

/// Logical size of the window, and pixels per point (sharp on HiDPI screens).
const SIZE: egui::Vec2 = egui::vec2(1400.0, 860.0);
const SCALE: f32 = 2.0;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("rowray-screens-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn out_dir() -> PathBuf {
    let d = std::env::var_os("ROWRAY_SCREENS").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/readme-screens"),
        PathBuf::from,
    );
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn harness(files: Vec<PathBuf>, theme: egui::Theme) -> Harness<'static, RowrayApp> {
    let config = AppConfig {
        files,
        fonts: Some(rowray_app::fonts::system()),
        ..AppConfig::default()
    };
    let mut h = Harness::builder()
        .with_size(SIZE)
        .with_pixels_per_point(SCALE)
        .with_theme(theme)
        .with_os(egui::os::OperatingSystem::Mac)
        .with_render_cursor(false)
        .wgpu()
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(config),
        );
    // The app follows its own Theme setting (System by default), not the harness's.
    let choice = match theme {
        egui::Theme::Light => ThemeChoice::Light,
        egui::Theme::Dark => ThemeChoice::Dark,
    };
    let ctx = h.ctx.clone();
    h.state_mut().apply(&ctx, Action::SetTheme(choice));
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
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_steps(4);
}

fn ready(app: &RowrayApp) -> bool {
    app.files
        .first()
        .is_some_and(|f| matches!(f.state, FileState::Ready { .. }))
}

fn save(h: &mut Harness<'_, RowrayApp>, name: &str) {
    // A few quiet frames: hover effects and animations settle.
    h.event(Event::PointerGone);
    h.run_steps(6);
    let path = out_dir().join(name);
    // The harness draws an 8-point margin around the app: cut it off.
    let img = h.render().unwrap();
    let m = (8.0 * SCALE) as u32;
    let (w, ht) = img.dimensions();
    image::imageops::crop_imm(&img, m, m, w - 2 * m, ht - 2 * m)
        .to_image()
        .save(&path)
        .unwrap();
    eprintln!("wrote {}", path.display());
}

fn click_at(h: &mut Harness<'_, RowrayApp>, pos: egui::Pos2) {
    h.event(Event::PointerMoved(pos));
    // Fixed steps: a background check (file changed on disk) may ask for a repaint at
    // any moment, and `run` fails if the UI hasn't settled within its few steps.
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    h.run_steps(2);
}

fn transactions(dir: &TempDir) -> PathBuf {
    let path = dir.0.join("transactions.csv");
    gen_fixtures::transactions::generate(&path, 8 << 20, gen_fixtures::DEFAULT_SEED).unwrap();
    path
}

/// The grid with a column selected and its exact totals in the status bar.
fn grid_and_totals(theme: egui::Theme, name: &str) {
    let dir = TempDir::new(name);
    let mut h = harness(vec![transactions(&dir)], theme);
    wait(&mut h, "file ready", ready);
    // Room for the money column next to the IDs and dates.
    for c in ["txn_ref", "settle_time"] {
        h.get_by_label(&format!("Hide {c}")).click();
        h.run_steps(2);
    }
    let header = h
        .get_by_role_and_label(egui::Role::ColumnHeader, "amount")
        .rect()
        .center();
    click_at(&mut h, header);
    wait(&mut h, "totals", |a| {
        matches!(a.files[0].grid.totals.status(), TotalsStatus::Done(..))
    });
    save(&mut h, name);
}

#[test]
#[ignore = "writes the README screenshots; run on demand"]
fn grid_light() {
    grid_and_totals(egui::Theme::Light, "grid.png");
}

#[test]
#[ignore = "writes the README screenshots; run on demand"]
fn grid_dark() {
    grid_and_totals(egui::Theme::Dark, "grid-dark.png");
}

#[test]
#[ignore = "writes the README screenshots; run on demand"]
fn search_results() {
    let dir = TempDir::new("search");
    let mut h = harness(vec![transactions(&dir)], egui::Theme::Light);
    wait(&mut h, "file ready", ready);
    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run_steps(2);
    h.get_by_label(SEARCH_HINT).type_text("settlement");
    h.run();
    h.key_press(Key::Enter);
    h.run();
    wait(&mut h, "search done", |a| {
        a.files[0]
            .grid
            .search
            .results()
            .is_some_and(|r| r.phase == Phase::Done)
    });
    h.get_by_label(RESULTS).click();
    h.run_steps(3);
    save(&mut h, "search.png");
}

#[test]
#[ignore = "writes the README screenshots; run on demand"]
fn health_page() {
    let dir = TempDir::new("health");
    gen_fixtures::variants::generate(&dir.0, gen_fixtures::DEFAULT_SEED).unwrap();
    let mut h = harness(vec![dir.0.join("health.csv")], egui::Theme::Light);
    wait(&mut h, "file ready", ready);
    h.get_by_role_and_label(egui::Role::Tab, HEALTH_VIEW)
        .click();
    wait(&mut h, "check done", |a| {
        matches!(a.files[0].grid.health.status(), HealthStatus::Done(..))
    });
    save(&mut h, "health.png");
}

#[test]
#[ignore = "writes the README screenshots; run on demand"]
fn compare_setup() {
    let dir = TempDir::new("compare");
    let rows = 200_000;
    let opts = gen_fixtures::compare::Opts {
        rows,
        changes: rows / 100,
        seed: gen_fixtures::DEFAULT_SEED,
    };
    gen_fixtures::compare::generate(&dir.0, opts).unwrap();
    let mut h = harness(Vec::new(), egui::Theme::Light);
    let ctx = h.ctx.clone();
    h.state_mut().apply(
        &ctx,
        Action::NewCompare(Some(dir.0.join("a.csv")), Some(dir.0.join("b.csv"))),
    );
    wait(&mut h, "files ready", |a| a.compares[0].ready().is_some());
    wait(&mut h, "key check", |a| {
        matches!(a.compares[0].key, Some((_, KeyState::Done(_))))
    });
    save(&mut h, "compare-setup.png");
}

#[test]
#[ignore = "writes the README screenshots; run on demand"]
fn home_light() {
    let mut h = harness(Vec::new(), egui::Theme::Light);
    save(&mut h, "home.png");
}

#[test]
#[ignore = "writes the README screenshots; run on demand"]
fn home_dark() {
    let mut h = harness(Vec::new(), egui::Theme::Dark);
    save(&mut h, "home-dark.png");
}

/// Switches the harness's app to the Native Calm layout (DECISIONS 025).
fn native_calm(h: &mut Harness<'_, RowrayApp>) {
    let ctx = h.ctx.clone();
    h.state_mut().apply(
        &ctx,
        Action::SetLayout(rowray_app::settings::LayoutChoice::NativeCalm),
    );
    h.run_steps(3);
}

#[test]
#[ignore = "writes the README screenshots; run on demand"]
fn calm_start() {
    let mut h = harness(Vec::new(), egui::Theme::Light);
    native_calm(&mut h);
    save(&mut h, "calm-start.png");
}

/// Native Calm: the grid with a column selected, its totals in the inspector.
fn calm_grid(theme: egui::Theme, name: &str) {
    let dir = TempDir::new(name);
    let mut h = harness(vec![transactions(&dir)], theme);
    native_calm(&mut h);
    wait(&mut h, "file ready", ready);
    // The columns list is a closed section of the sidebar in Native Calm.
    h.get_by_label(rowray_app::ui::calm::COLUMNS_SECTION)
        .click();
    h.run_steps(2);
    for c in ["txn_ref", "settle_time", "trade_date", "account"] {
        h.get_by_label(&format!("Hide {c}")).click();
        h.run_steps(2);
    }
    h.get_by_label(rowray_app::ui::calm::COLUMNS_SECTION)
        .click();
    h.run_steps(2);
    let header = h
        .get_by_role_and_label(egui::Role::ColumnHeader, "amount")
        .rect()
        .center();
    click_at(&mut h, header);
    wait(&mut h, "totals", |a| {
        matches!(a.files[0].grid.totals.status(), TotalsStatus::Done(..))
    });
    save(&mut h, name);
}

#[test]
#[ignore = "writes the README screenshots; run on demand"]
fn calm_grid_light() {
    calm_grid(egui::Theme::Light, "calm-grid.png");
}

#[test]
#[ignore = "writes the README screenshots; run on demand"]
fn calm_grid_dark() {
    calm_grid(egui::Theme::Dark, "calm-grid-dark.png");
}

/// Native Calm: the results of a comparison, side by side.
#[test]
#[ignore = "writes the README screenshots; run on demand"]
fn calm_compare() {
    let dir = TempDir::new("calm-compare");
    let rows = 20_000;
    let opts = gen_fixtures::compare::Opts {
        rows,
        changes: rows / 100,
        seed: gen_fixtures::DEFAULT_SEED,
    };
    gen_fixtures::compare::generate(&dir.0, opts).unwrap();
    let mut h = harness(Vec::new(), egui::Theme::Light);
    native_calm(&mut h);
    let ctx = h.ctx.clone();
    h.state_mut().apply(
        &ctx,
        Action::NewCompare(Some(dir.0.join("a.csv")), Some(dir.0.join("b.csv"))),
    );
    wait(&mut h, "key check", |a| {
        matches!(a.compares[0].key, Some((_, KeyState::Done(_))))
    });
    h.get_by_role_and_label(egui::Role::Button, rowray_app::ui::compare::COMPARE_BUTTON)
        .click();
    wait(&mut h, "compared", |a| a.compares[0].done.is_some());
    save(&mut h, "calm-compare.png");
}

/// Native Calm: the Checks mode (the Health page).
#[test]
#[ignore = "writes the README screenshots; run on demand"]
fn calm_checks() {
    let dir = TempDir::new("calm-checks");
    gen_fixtures::variants::generate(&dir.0, gen_fixtures::DEFAULT_SEED).unwrap();
    let mut h = harness(vec![dir.0.join("health.csv")], egui::Theme::Light);
    native_calm(&mut h);
    wait(&mut h, "file ready", ready);
    let r = h
        .get_by_role_and_label(egui::Role::Tab, rowray_app::ui::calm::CHECKS_MODE)
        .rect();
    click_at(&mut h, r.center());
    wait(&mut h, "check done", |a| {
        matches!(a.files[0].grid.health.status(), HealthStatus::Done(..))
    });
    save(&mut h, "calm-checks.png");
}
