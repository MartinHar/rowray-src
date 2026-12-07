//! Native Calm (DECISIONS 025, design version 1): a window toolbar with a mode switch
//! (View, Compare, Checks), a sidebar of files, recent files, saved comparisons and the
//! columns of the file shown, a start screen when nothing is shown, and a column inspector
//! at the right of the grid ([`super::grid`]). The screens inside are the same as in Split
//! Desk; only this frame differs.

mod sidebar;
mod start;
mod toolbar;

use eframe::egui;

use crate::app::{Action, RowrayApp};
use crate::theme;

pub use start::{COMPARE_TWO, OPENING_HEADING, START_HEADING};
pub use toolbar::{
    CHECKS_MODE, COMPARE_MODE, EXPORT_BUTTON, GROUP_MODE, OPEN_BUTTON, RULES_MODE, VIEW_MODE,
};

/// Name of the sidebar (its toggle and the Settings item).
pub const SIDEBAR: &str = "Sidebar";
/// Name of the column inspector (its toggle and the Settings item).
pub const INSPECTOR: &str = "Inspector";
/// Sidebar section headings.
pub const OPEN_SECTION: &str = "Open";
pub const RECENT_SECTION: &str = "Recent";
pub const SAVED_SECTION: &str = "Saved comparisons";
pub const COLUMNS_SECTION: &str = "Columns";
/// Height of the window toolbar (the mockup's 44 px).
const TOOLBAR_H: f32 = 44.0;
/// Width range of the sidebar.
const SIDEBAR_WIDTH: std::ops::RangeInclusive<f32> = 180.0..=380.0;

/// Draws the window in Native Calm.
pub fn draw(ui: &mut egui::Ui, app: &mut RowrayApp, actions: &mut Vec<Action>) {
    let t = theme::tokens(ui);
    egui::Panel::top("calm-toolbar")
        .frame(
            egui::Frame::new()
                .fill(t.panel)
                .stroke(egui::Stroke::new(1.0, t.line))
                .inner_margin(egui::Margin::symmetric(12, 0)),
        )
        .exact_size(TOOLBAR_H)
        .show(ui, |ui| toolbar::draw(ui, app, actions));
    super::status_panel(ui, app, actions);
    if app.settings.sidebar_visible {
        egui::Panel::left("calm-sidebar")
            .resizable(true)
            .default_size(220.0)
            .size_range(SIDEBAR_WIDTH)
            .frame(
                egui::Frame::new()
                    .fill(t.panel)
                    .stroke(egui::Stroke::new(1.0, t.line))
                    .inner_margin(egui::Margin::symmetric(8, 10)),
            )
            .show(ui, |ui| sidebar::draw(ui, app, actions));
    }
    super::centre(ui, app, actions, start::draw);
}

/// A small grey section heading (`Open`, `Recent`…; the mockup's `.sect`: 14 px above,
/// 6 below).
fn section(ui: &mut egui::Ui, t: &theme::Tokens, text: &str) {
    section_at(ui, t, text, 14.0);
}

/// [`section`] with `top` points of space above it.
fn section_at(ui: &mut egui::Ui, t: &theme::Tokens, text: &str, top: f32) {
    ui.add_space(top);
    ui.label(crate::fonts::bold(text).size(11.5).color(t.muted));
    ui.add_space(6.0);
}
