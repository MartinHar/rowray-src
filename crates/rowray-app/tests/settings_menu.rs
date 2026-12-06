//! UI test of the Settings menu (DECISIONS 027): Theme and Accent change and are saved,
//! and the accent reaches the theme tokens.
//!
//! `cargo test -p rowray-app --test settings_menu -- --ignored` also renders the open menu
//! to `$ROWRAY_SCREENS` (default `target/readme-screens`) for a look.

use std::path::PathBuf;

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::settings::{AccentChoice, ThemeChoice};
use rowray_app::ui::SETTINGS_LABEL;
use rowray_app::{Action, AppConfig, RowrayApp};

fn config(name: &str) -> (AppConfig, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "rowray-settings-menu-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("conv")).unwrap();
    let config = AppConfig {
        settings_path: Some(dir.join("config/settings.json")),
        temp_dir: Some(dir.join("conv")),
        ..AppConfig::default()
    };
    (config, dir)
}

#[test]
fn accent_and_theme_change_and_are_saved() {
    let (config, dir) = config("accent");
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(config),
        );
    h.run_steps(2);
    let before = h
        .ctx
        .style_of(egui::Theme::Light)
        .visuals
        .selection
        .stroke
        .color;
    h.get_by_label(SETTINGS_LABEL).click();
    h.run_steps(2);
    h.get_by_label("Green").click();
    h.run_steps(3);
    assert_eq!(h.state().settings.accent, AccentChoice::Green);
    let after = h
        .ctx
        .style_of(egui::Theme::Light)
        .visuals
        .selection
        .stroke
        .color;
    assert_ne!(before, after, "the accent reaches the visuals");
    // The menu stays open while trying accents: pick the theme next.
    h.get_by_label("Dark").click();
    h.run_steps(3);
    assert_eq!(h.state().settings.theme, ThemeChoice::Dark);
    h.get_by_label("Layout default").click();
    h.run_steps(3);
    assert_eq!(h.state().settings.accent, AccentChoice::Default);
    h.get_by_label("Pink").click();
    h.run_steps(3);
    h.state().store().flush();
    let saved = std::fs::read_to_string(dir.join("config/settings.json")).unwrap();
    assert!(saved.contains("\"accent\": \"pink\""), "{saved}");
    assert!(saved.contains("\"theme\": \"dark\""), "{saved}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn show_spaces_switch_toggles() {
    let (config, dir) = config("spaces");
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(config),
        );
    h.run_steps(2);
    h.get_by_label(SETTINGS_LABEL).click();
    h.run_steps(2);
    h.get_by_label(rowray_app::ui::grid::SHOW_SPACES).click();
    h.run_steps(3);
    assert!(h.state().settings.show_spaces);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Renders the open menu in light and dark for a look (not a pass/fail test).
#[test]
#[ignore = "renders PNGs with wgpu"]
fn render_open_menu() {
    let out = std::env::var_os("ROWRAY_SCREENS").map_or_else(
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/readme-screens"),
        PathBuf::from,
    );
    std::fs::create_dir_all(&out).unwrap();
    for (theme, choice, accent, name) in [
        (
            egui::Theme::Light,
            ThemeChoice::Light,
            AccentChoice::Default,
            "settings-menu.png",
        ),
        (
            egui::Theme::Dark,
            ThemeChoice::Dark,
            AccentChoice::Orange,
            "settings-menu-dark.png",
        ),
    ] {
        let (mut config, dir) = config(name);
        config.fonts = Some(rowray_app::fonts::system());
        let mut h = Harness::builder()
            .with_size(egui::vec2(900.0, 520.0))
            .with_pixels_per_point(2.0)
            .with_theme(theme)
            .with_os(egui::os::OperatingSystem::Mac)
            .wgpu()
            .build_ui_state(
                |ui, app: &mut RowrayApp| app.show(ui),
                RowrayApp::new(config),
            );
        let ctx = h.ctx.clone();
        h.state_mut().apply(&ctx, Action::SetTheme(choice));
        h.state_mut().apply(&ctx, Action::SetAccent(accent));
        h.run_steps(3);
        h.get_by_label(SETTINGS_LABEL).click();
        h.run_steps(10);
        h.render().unwrap().save(out.join(name)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
