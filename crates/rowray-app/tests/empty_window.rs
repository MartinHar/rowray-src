//! The empty window shows the drop hint.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use rowray_app::{EMPTY_HINT, MIN_WINDOW_SIZE, RowrayApp};

#[test]
fn empty_window_shows_drop_hint() {
    let mut app = RowrayApp::new();
    let mut harness = Harness::builder()
        .with_size(MIN_WINDOW_SIZE)
        .build_ui(|ui| app.ui(ui));
    harness.run();
    harness.get_by_label(EMPTY_HINT);
}

#[test]
fn min_window_size_is_900_by_600() {
    assert_eq!(MIN_WINDOW_SIZE, [900.0, 600.0]);
}
