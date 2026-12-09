//! Native Calm's right-click menu on the cells (DECISIONS 026): the file toolbar's Copy…,
//! Cell details, Show spaces and Go to row… live here (and on their shortcuts), with
//! sort and filter by the cursor's column.

use eframe::egui;

use super::View;
use super::inspector::{FILTER_THIS, SORT_LARGEST, SORT_SMALLEST};
use crate::grid::out::Tab;
use crate::grid::{GoTo, GridState};

/// Menu items.
pub const COPY_ITEM: &str = "Copy…";
pub const DETAILS_ITEM: &str = "Cell details";
pub const SPACES_ITEM: &str = "Show spaces";
pub const GOTO_ITEM: &str = "Go to row…";

pub(super) fn cells(response: &egui::Response, grid: &mut GridState, view: &View<'_>) {
    response.context_menu(|ui| {
        let ctx = ui.ctx().clone();
        let keys = |m, k| ctx.format_shortcut(&egui::KeyboardShortcut::new(m, k));
        let cmd = egui::Modifiers::COMMAND;
        if ui
            .add(egui::Button::new(COPY_ITEM).shortcut_text(keys(cmd, egui::Key::C)))
            .on_hover_text("Copy the selection as TSV, CSV, JSON or Markdown")
            .clicked()
        {
            grid.out.dialog = Some(Tab::Copy);
            ui.close();
        }
        if ui
            .add(egui::Button::selectable(grid.detail_open, DETAILS_ITEM).shortcut_text("Space"))
            .clicked()
        {
            grid.detail_open = !grid.detail_open;
            ui.close();
        }
        if ui
            .add(
                egui::Button::selectable(view.show_spaces, SPACES_ITEM)
                    .shortcut_text(keys(cmd, egui::Key::Period)),
            )
            .clicked()
        {
            grid.requests.toggle_spaces = true;
            ui.close();
        }
        if ui
            .add(egui::Button::new(GOTO_ITEM).shortcut_text(keys(cmd, egui::Key::G)))
            .clicked()
        {
            grid.goto = Some(GoTo {
                focus: true,
                ..GoTo::default()
            });
            ui.close();
        }
        if super::editor::can_edit(grid, view) {
            ui.separator();
            super::rows_edit::menu_items(ui, grid, view);
        }
        let column = grid
            .cursor
            .and_then(|(_, pos)| grid.layout.visible().get(pos).copied());
        if let Some(id) = column {
            ui.separator();
            ui.add_enabled_ui(view.shared.is_some(), |ui| {
                if ui.button(SORT_LARGEST).clicked() {
                    grid.view.sort_by(id, true);
                    ui.close();
                }
                if ui.button(SORT_SMALLEST).clicked() {
                    grid.view.sort_by(id, false);
                    ui.close();
                }
                if ui.button(FILTER_THIS).clicked() {
                    grid.view.add_condition(id);
                    ui.close();
                }
            });
        }
    });
}
