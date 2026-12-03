//! Rowray desktop app (egui).

use eframe::egui;

/// Window title.
pub const APP_NAME: &str = "Rowray";
/// Text shown when no file is open.
pub const EMPTY_HINT: &str = "Drop a CSV file here";
/// Smallest window size, in points.
pub const MIN_WINDOW_SIZE: [f32; 2] = [900.0, 600.0];

/// The application state.
#[derive(Default)]
pub struct RowrayApp {}

impl RowrayApp {
    /// A new app with no file open.
    pub fn new() -> Self {
        Self::default()
    }

    /// Draws one frame.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.centered_and_justified(|ui| {
                ui.label(egui::RichText::new(EMPTY_HINT).size(18.0).weak());
            });
        });
    }
}

impl eframe::App for RowrayApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        RowrayApp::ui(self, ui);
    }
}
