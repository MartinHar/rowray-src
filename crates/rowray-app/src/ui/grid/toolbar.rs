//! The file toolbar (Split Desk, step 09b): the view switch (only Data for now; Health,
//! Group and Rules come with steps 14, 17 and 16) and the search controls; and the view
//! buttons of the strip: Filter and Sort with how many conditions and keys are in force,
//! Show spaces and the columns panel.

use eframe::egui;

use super::{View, filter, search};
use crate::grid::GridState;
use crate::theme;

/// The Data view of the switch.
pub const DATA_VIEW: &str = "Data";
/// The sort menu.
pub const SORT_LABEL: &str = "Sort";
/// Toggle: spaces at the start and end of values show as `·`.
pub const SHOW_SPACES: &str = "Show spaces";
/// Toggle of the columns panel.
pub const COLUMNS_TOGGLE: &str = "Columns";
/// Sort menu: take every key out.
pub const CLEAR_SORT_MENU: &str = "Clear sort";

/// What the sort menu asked for (applied after it is drawn).
#[derive(Default)]
struct Asked {
    unsort: Option<usize>,
    clear_sort: bool,
}

pub(super) fn show(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    let Some(mut bar) = search::begin(ui, grid, view) else {
        return;
    };
    let t = theme::tokens(ui);
    ui.horizontal_wrapped(|ui| {
        let data =
            egui::Button::new(egui::RichText::new(DATA_VIEW).color(t.on_accent)).fill(t.accent);
        ui.add(data).on_hover_text("The rows of the file");
        ui.add_space(6.0);
        search::controls(ui, grid, view, &mut bar);
    });
    search::finish(ui, grid, view, bar);
}

/// Filter and Sort (with how many conditions and keys are in force), Show spaces and the
/// columns panel: drawn right to left, in the strip.
pub(super) fn view_buttons(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    let t = theme::tokens(ui);
    let mut asked = Asked::default();
    // Right to left: the last button first.
    if ui
        .selectable_label(view.columns_panel, COLUMNS_TOGGLE)
        .on_hover_text("Show or hide the columns panel")
        .clicked()
    {
        grid.requests.toggle_columns = true;
    }
    let shortcut = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
        egui::Modifiers::COMMAND,
        egui::Key::Period,
    ));
    if ui
        .selectable_label(view.show_spaces, SHOW_SPACES)
        .on_hover_text(format!(
            "Show spaces at the start and end of values as · ({shortcut}); empty cells say empty. Copy and search see the value as stored."
        ))
        .clicked()
    {
        grid.requests.toggle_spaces = true;
    }
    let keys = filter::sort_words(grid);
    sort_menu(ui, &keys, &mut asked);
    count(ui, &t, grid.view.applied().conditions.len());
    if ui
        .selectable_label(grid.view.bar_open, filter::FILTER_LABEL)
        .on_hover_text("Show only rows that pass conditions")
        .clicked()
    {
        grid.view.bar_open = !grid.view.bar_open;
    }
    if let Some(c) = asked.unsort {
        grid.view.unsort(c);
    }
    if asked.clear_sort {
        grid.view.clear_sort();
    }
}

/// A count after a button (drawn right to left: before it in reading order it comes after).
fn count(ui: &mut egui::Ui, t: &theme::Tokens, n: usize) {
    if n > 0 {
        super::super::columns::badge(ui, t, &n.to_string());
    }
}

/// "Sort 2": the keys in force, each with ×, and Clear sort.
fn sort_menu(ui: &mut egui::Ui, keys: &[(usize, String)], asked: &mut Asked) {
    let text = if keys.is_empty() {
        SORT_LABEL.to_owned()
    } else {
        format!("{SORT_LABEL} {}", keys.len())
    };
    ui.menu_button(text, |ui| {
        if keys.is_empty() {
            ui.weak("Right-click a column header to sort by it.");
            return;
        }
        for (k, (column, words)) in keys.iter().enumerate() {
            ui.horizontal(|ui| {
                let lead = if k == 0 { "By" } else { "then" };
                ui.label(format!("{lead} {words}"));
                if ui
                    .small_button("×")
                    .on_hover_text("Take this column out of the sort")
                    .clicked()
                {
                    asked.unsort = Some(*column);
                    ui.close();
                }
            });
        }
        ui.separator();
        if ui.button(CLEAR_SORT_MENU).clicked() {
            asked.clear_sort = true;
            ui.close();
        }
    });
}
