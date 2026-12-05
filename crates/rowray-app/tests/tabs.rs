//! UI test of the tab bar's close buttons (a real click on ×, not the action).

use std::path::PathBuf;

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::{AppConfig, RowrayApp};

fn setup(name: &str) -> (AppConfig, PathBuf) {
    let dir = std::env::temp_dir().join(format!("rowray-tabs-{name}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("conv")).unwrap();
    let file = dir.join("a.csv");
    std::fs::write(&file, "id,x\n1,2\n").unwrap();
    let config = AppConfig {
        settings_path: Some(dir.join("config/settings.json")),
        temp_dir: Some(dir.join("conv")),
        files: vec![file],
        ..AppConfig::default()
    };
    (config, dir)
}

#[test]
fn clicking_the_close_button_closes_the_file_tab() {
    let (config, dir) = setup("file");
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(config),
        );
    for _ in 0..200 {
        h.step();
        if h.state().files.first().is_some_and(|f| !f.state.is_busy()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    h.run_steps(3);
    assert_eq!(h.state().files.len(), 1);
    h.get_by_label("Close a.csv").click();
    h.run_steps(3);
    assert!(h.state().files.is_empty(), "the × closed the tab");
    assert_eq!(h.state().active, None);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn clicking_the_close_button_closes_a_comparison_tab() {
    let (config, dir) = setup("compare");
    let a = config.files[0].clone();
    let b = dir.join("b.csv");
    std::fs::write(&b, "id,x\n1,3\n").unwrap();
    let config = AppConfig {
        files: Vec::new(),
        ..config
    };
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(config),
        );
    h.run_steps(2);
    let ctx = h.ctx.clone();
    h.state_mut()
        .apply(&ctx, rowray_app::Action::NewCompare(Some(a), Some(b)));
    h.run_steps(5);
    assert_eq!(h.state().compares.len(), 1);
    h.get_by_label("Close a.csv vs b.csv").click();
    h.run_steps(3);
    assert!(h.state().compares.is_empty(), "the × closed the comparison");
    let _ = std::fs::remove_dir_all(dir);
}
