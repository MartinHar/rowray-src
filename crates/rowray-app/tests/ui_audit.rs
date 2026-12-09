//! Renders every dialog, panel and page of both layouts for a design review (spacing,
//! alignment), on generated data only. Not pass/fail.
//!
//! `cargo test -p rowray-app --test ui_audit -- --ignored --test-threads 2`; the PNGs go to
//! `$ROWRAY_SCREENS` (default `target/ui-audit`).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use eframe::egui::{self, Event, Modifiers, PointerButton};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::compare::KeyState;
use rowray_app::grid::{HealthStatus, TotalsStatus};
use rowray_app::open_file::FileState;
use rowray_app::settings::{LayoutChoice, ThemeChoice};
use rowray_app::ui::{compare as cmp, grid};
use rowray_app::{Action, AppConfig, RowrayApp};

const SIZE: egui::Vec2 = egui::vec2(1280.0, 800.0);
const SCALE: f32 = 1.5;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("rowray-audit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(p.join("conv")).unwrap();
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
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-audit"),
        PathBuf::from,
    );
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn harness(
    dir: &TempDir,
    files: Vec<PathBuf>,
    layout: LayoutChoice,
) -> Harness<'static, RowrayApp> {
    harness_held(dir, files, layout, None)
}

/// [`harness`] with row counting held (to see the loading state).
fn harness_held(
    dir: &TempDir,
    files: Vec<PathBuf>,
    layout: LayoutChoice,
    hold: Option<Arc<AtomicBool>>,
) -> Harness<'static, RowrayApp> {
    harness_sized(dir, files, layout, hold, SIZE)
}

/// [`harness_held`] in a window of `size`.
fn harness_sized(
    dir: &TempDir,
    files: Vec<PathBuf>,
    layout: LayoutChoice,
    hold: Option<Arc<AtomicBool>>,
    size: egui::Vec2,
) -> Harness<'static, RowrayApp> {
    let mut config = AppConfig {
        files,
        fonts: Some(rowray_app::fonts::system()),
        settings_path: Some(dir.0.join("config/settings.json")),
        temp_dir: Some(dir.0.join("conv")),
        ..AppConfig::default()
    };
    config.hold_indexing = hold;
    let mut h = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(SCALE)
        .with_theme(egui::Theme::Light)
        .with_os(egui::os::OperatingSystem::Mac)
        .with_render_cursor(false)
        .wgpu()
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(config),
        );
    let ctx = h.ctx.clone();
    h.state_mut()
        .apply(&ctx, Action::SetTheme(ThemeChoice::Light));
    h.state_mut().apply(&ctx, Action::SetLayout(layout));
    h.run_steps(3);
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
    h.run_steps(6);
    let path = out_dir().join(name);
    h.render().unwrap().save(&path).unwrap();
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
    h.event(Event::PointerGone);
}

fn click(h: &mut Harness<'_, RowrayApp>, label: &str) {
    let r = h
        .get_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label}"))
        .rect();
    click_at(h, r.center());
}

fn transactions(dir: &TempDir) -> PathBuf {
    let path = dir.0.join("transactions.csv");
    gen_fixtures::transactions::generate(&path, 2 << 20, gen_fixtures::DEFAULT_SEED).unwrap();
    path
}

fn select_amount(h: &mut Harness<'_, RowrayApp>) {
    // The fourth column, or the last one shown in a narrow window.
    let header = h
        .get_all_by_role(egui::Role::ColumnHeader)
        .take(4)
        .last()
        .expect("a column")
        .rect()
        .center();
    click_at(h, header);
    wait(h, "totals", |a| {
        matches!(a.files[0].grid.totals.status(), TotalsStatus::Done(..))
    });
}

/// Opens the toolbar's More menu when the toolbar is too narrow for every button.
fn open_more(h: &mut Harness<'_, RowrayApp>) {
    if h.query_by_label(grid::MORE_LABEL).is_some() {
        click(h, grid::MORE_LABEL);
    }
}

fn prefix(layout: LayoutChoice) -> &'static str {
    match layout {
        LayoutChoice::SplitDesk => "desk",
        LayoutChoice::NativeCalm => "calm",
    }
}

/// The file view, the Export and Copy dialogs, the filter panel, cell details, go to row.
fn file_screens(layout: LayoutChoice) {
    let p = prefix(layout);
    let dir = TempDir::new(p);
    let mut h = harness(&dir, vec![transactions(&dir)], layout);
    wait(&mut h, "file ready", ready);
    save(&mut h, &format!("{p}-01-file.png"));
    select_amount(&mut h);
    save(&mut h, &format!("{p}-02-selected.png"));
    if layout == LayoutChoice::SplitDesk {
        click(&mut h, grid::COPY_BUTTON);
        save(&mut h, &format!("{p}-03-copy-dialog.png"));
        click(&mut h, grid::EXPORT_TAB);
        save(&mut h, &format!("{p}-04-export-dialog.png"));
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        click(&mut h, grid::FILTER_LABEL);
        // A condition row, to see the value field's padding.
        click(&mut h, grid::ADD_CONDITION);
        save(&mut h, &format!("{p}-05-filter.png"));
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        open_more(&mut h);
        click(&mut h, grid::DETAILS_LABEL);
        save(&mut h, &format!("{p}-06-details.png"));
        open_more(&mut h);
        click(&mut h, grid::GOTO_LABEL);
        save(&mut h, &format!("{p}-07-goto.png"));
    } else {
        click(&mut h, rowray_app::ui::calm::EXPORT_BUTTON);
        save(&mut h, &format!("{p}-03-export-dialog.png"));
    }
}

/// The file while its rows are still being counted.
#[test]
#[ignore = "renders PNGs for a design review"]
fn desk_loading() {
    let dir = TempDir::new("desk-loading");
    let hold = Arc::new(AtomicBool::new(true));
    let mut h = harness_held(
        &dir,
        vec![transactions(&dir)],
        LayoutChoice::SplitDesk,
        Some(hold),
    );
    wait(&mut h, "counting", |a| {
        matches!(
            a.active_file().map(|f| &f.state),
            Some(FileState::Indexing { .. })
        )
    });
    save(&mut h, "desk-30-loading.png");
}

/// The pointer over an inactive tab (its hover fill has faded in).
#[test]
#[ignore = "renders PNGs for a design review"]
fn desk_tab_hover() {
    let dir = TempDir::new("desk-tab-hover");
    let mut h = harness(&dir, vec![transactions(&dir)], LayoutChoice::SplitDesk);
    wait(&mut h, "file ready", ready);
    let home = h
        .get_by_role_and_label(egui::Role::Tab, rowray_app::ui::HOME_TAB)
        .rect()
        .center();
    h.event(Event::PointerMoved(home));
    for _ in 0..30 {
        h.step();
    }
    save(&mut h, "desk-31-tab-hover.png");
}

#[test]
#[ignore = "renders PNGs for a design review"]
fn desk_file() {
    file_screens(LayoutChoice::SplitDesk);
}

#[test]
#[ignore = "renders PNGs for a design review"]
fn calm_file() {
    file_screens(LayoutChoice::NativeCalm);
}

fn home(layout: LayoutChoice) {
    let p = prefix(layout);
    let dir = TempDir::new(&format!("{p}-home"));
    let mut h = harness(&dir, Vec::new(), layout);
    save(&mut h, &format!("{p}-00-home.png"));
    let r = h.get_by_label(rowray_app::ui::SETTINGS_LABEL).rect();
    click_at(&mut h, r.center());
    click(&mut h, rowray_app::ui::about::TITLE);
    save(&mut h, &format!("{p}-08-about.png"));
}

#[test]
#[ignore = "renders PNGs for a design review"]
fn desk_home() {
    home(LayoutChoice::SplitDesk);
}

#[test]
#[ignore = "renders PNGs for a design review"]
fn calm_home() {
    home(LayoutChoice::NativeCalm);
}

fn checks(layout: LayoutChoice) {
    let p = prefix(layout);
    let dir = TempDir::new(&format!("{p}-checks"));
    gen_fixtures::variants::generate(&dir.0, gen_fixtures::DEFAULT_SEED).unwrap();
    let mut h = harness(&dir, vec![dir.0.join("health.csv")], layout);
    wait(&mut h, "file ready", ready);
    let label = match layout {
        LayoutChoice::SplitDesk => grid::HEALTH_VIEW,
        LayoutChoice::NativeCalm => rowray_app::ui::calm::CHECKS_MODE,
    };
    let r = h.get_by_role_and_label(egui::Role::Tab, label).rect();
    click_at(&mut h, r.center());
    wait(&mut h, "check done", |a| {
        matches!(a.files[0].grid.health.status(), HealthStatus::Done(..))
    });
    save(&mut h, &format!("{p}-09-checks.png"));
}

#[test]
#[ignore = "renders PNGs for a design review"]
fn desk_checks() {
    checks(LayoutChoice::SplitDesk);
}

#[test]
#[ignore = "renders PNGs for a design review"]
fn calm_checks() {
    checks(LayoutChoice::NativeCalm);
}

fn compare(layout: LayoutChoice) {
    let p = prefix(layout);
    let dir = TempDir::new(&format!("{p}-compare"));
    let rows = 20_000;
    let opts = gen_fixtures::compare::Opts {
        rows,
        changes: rows / 100,
        seed: gen_fixtures::DEFAULT_SEED,
    };
    gen_fixtures::compare::generate(&dir.0, opts).unwrap();
    let mut h = harness(&dir, Vec::new(), layout);
    let ctx = h.ctx.clone();
    h.state_mut().apply(
        &ctx,
        Action::NewCompare(Some(dir.0.join("a.csv")), Some(dir.0.join("b.csv"))),
    );
    wait(&mut h, "key check", |a| {
        matches!(a.compares[0].key, Some((_, KeyState::Done(_))))
    });
    save(&mut h, &format!("{p}-10-compare-setup.png"));
    h.get_by_role_and_label(egui::Role::Button, cmp::COMPARE_BUTTON)
        .click();
    wait(&mut h, "compared", |a| a.compares[0].done.is_some());
    save(&mut h, &format!("{p}-11-compare-results.png"));
    click(&mut h, cmp::REPORT_BUTTON);
    save(&mut h, &format!("{p}-12-report-dialog.png"));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    click(&mut h, cmp::SAVE_PROFILE);
    save(&mut h, &format!("{p}-13-save-profile.png"));
}

#[test]
#[ignore = "renders PNGs for a design review"]
fn desk_compare() {
    compare(LayoutChoice::SplitDesk);
}

#[test]
#[ignore = "renders PNGs for a design review"]
fn calm_compare() {
    compare(LayoutChoice::NativeCalm);
}

/// Split Desk at narrow widths with a numeric column selected: the toolbar stays on one
/// line (More menu) and Sum and Count stay in the status bar.
#[test]
#[ignore = "renders PNGs for a design review"]
fn desk_narrow() {
    for width in [1280.0, 1000.0, 820.0] {
        let dir = TempDir::new(&format!("narrow-{width}"));
        let config = AppConfig {
            files: vec![transactions(&dir)],
            fonts: Some(rowray_app::fonts::system()),
            settings_path: Some(dir.0.join("config/settings.json")),
            temp_dir: Some(dir.0.join("conv")),
            ..AppConfig::default()
        };
        let mut h = Harness::builder()
            .with_size(egui::vec2(width, 600.0))
            .with_pixels_per_point(SCALE)
            .with_theme(egui::Theme::Light)
            .with_os(egui::os::OperatingSystem::Mac)
            .with_render_cursor(false)
            .wgpu()
            .build_ui_state(
                |ui, app: &mut RowrayApp| app.show(ui),
                RowrayApp::new(config),
            );
        let ctx = h.ctx.clone();
        h.state_mut()
            .apply(&ctx, Action::SetTheme(ThemeChoice::Light));
        h.run_steps(3);
        wait(&mut h, "file ready", ready);
        let header = h
            .get_all_by_role(egui::Role::ColumnHeader)
            .next()
            .expect("a column")
            .rect()
            .center();
        click_at(&mut h, header);
        wait(&mut h, "totals", |a| {
            matches!(a.files[0].grid.totals.status(), TotalsStatus::Done(..))
        });
        save(&mut h, &format!("desk-20-narrow-{width}.png"));
        if let Some(more) = h.query_by_label(rowray_app::ui::grid::MORE_LABEL) {
            let r = more.rect();
            click_at(&mut h, r.center());
            save(&mut h, &format!("desk-21-more-{width}.png"));
        }
    }
}

/// Both layouts at narrow widths with the widest states open: Go to row with an error,
/// a filter condition with two values, compare setup and results. Nothing may overlap.
fn narrow(layout: LayoutChoice) {
    let p = prefix(layout);
    for width in [1000.0, 820.0] {
        let size = egui::vec2(width, 640.0);
        let dir = TempDir::new(&format!("{p}-narrow-views-{width}"));
        let mut h = harness_sized(&dir, vec![transactions(&dir)], layout, None, size);
        wait(&mut h, "file ready", ready);
        select_amount(&mut h);
        h.key_press_modifiers(Modifiers::COMMAND, egui::Key::G);
        h.run_steps(3);
        if let Some(field) = h.query_by_label(grid::GOTO_HINT) {
            field.type_text("99999999");
            h.run_steps(2);
            h.key_press(egui::Key::Enter);
            h.run_steps(4);
        }
        save(&mut h, &format!("{p}-40-goto-{width}.png"));
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        if h.query_by_label(grid::FILTER_LABEL).is_some() {
            click(&mut h, grid::FILTER_LABEL);
            click(&mut h, grid::ADD_CONDITION);
            click(&mut h, grid::ADD_CONDITION);
            save(&mut h, &format!("{p}-41-filter-{width}.png"));
        }

        let opts = gen_fixtures::compare::Opts {
            rows: 2_000,
            changes: 20,
            seed: gen_fixtures::DEFAULT_SEED,
        };
        gen_fixtures::compare::generate(&dir.0, opts).unwrap();
        let mut h = harness_sized(&dir, Vec::new(), layout, None, size);
        let ctx = h.ctx.clone();
        h.state_mut().apply(
            &ctx,
            Action::NewCompare(Some(dir.0.join("a.csv")), Some(dir.0.join("b.csv"))),
        );
        wait(&mut h, "key check", |a| {
            matches!(a.compares[0].key, Some((_, KeyState::Done(_))))
        });
        save(&mut h, &format!("{p}-42-compare-setup-{width}.png"));
        h.get_by_role_and_label(egui::Role::Button, cmp::COMPARE_BUTTON)
            .click();
        wait(&mut h, "compared", |a| a.compares[0].done.is_some());
        save(&mut h, &format!("{p}-43-compare-results-{width}.png"));
    }
}

#[test]
#[ignore = "renders PNGs for a design review"]
fn desk_narrow_views() {
    narrow(LayoutChoice::SplitDesk);
}

#[test]
#[ignore = "renders PNGs for a design review"]
fn calm_narrow_views() {
    narrow(LayoutChoice::NativeCalm);
}
