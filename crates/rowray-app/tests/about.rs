//! UI test of the About Rowray window (step 15): opened from the Settings menu, shows the
//! version, the license line and the third-party licenses.

use std::path::PathBuf;

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::ui::SETTINGS_LABEL;
use rowray_app::ui::about::{LICENSES, LICENSES_LIST, TITLE, license_lines};
use rowray_app::{AppConfig, RowrayApp};

fn config() -> (AppConfig, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rowray-about-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("conv")).unwrap();
    let config = AppConfig {
        settings_path: Some(dir.join("config/settings.json")),
        temp_dir: Some(dir.join("conv")),
        ..AppConfig::default()
    };
    (config, dir)
}

#[test]
fn about_opens_from_settings_and_lists_licenses() {
    let (config, dir) = config();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(config),
        );
    h.run_steps(2);
    h.get_by_label(SETTINGS_LABEL).click();
    h.run_steps(2);
    h.get_by_label(TITLE).click();
    h.run_steps(3);
    assert!(h.state().about.open);
    let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
    assert!(h.query_by_label(&version).is_some(), "version shown");
    assert!(
        h.query_by_label("Freeware · © 2026 Martin Harutyunyan")
            .is_some()
    );
    assert!(h.query_by_label(LICENSES_LIST).is_none());
    h.get_by_label(LICENSES).click();
    h.run_steps(3);
    assert!(
        h.query_by_label(LICENSES_LIST).is_some(),
        "license list shown"
    );
    // The bundled list names the crates, e.g. the UI toolkit.
    assert!(license_lines().len() > 1000);
    assert!(license_lines().iter().any(|l| l.contains("egui")));
    let _ = std::fs::remove_dir_all(dir);
}
