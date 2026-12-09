//! The search bar's menu (Split Desk's ⌄ next to the options): recent searches, Clear
//! history, and Search in open files… (also in Native Calm's search options).

use eframe::egui::{self, Key, Modifiers};

use super::search::{CLEAR_HISTORY, HISTORY};
use crate::ui::kit;

/// Menu item that opens the search in all open files window.
pub const SEARCH_ALL_ITEM: &str = "Search in open files…";

pub(super) fn history_menu(
    ui: &mut egui::Ui,
    history: &[String],
    s: &mut crate::grid::SearchState,
    search_now: &mut bool,
) {
    let button = kit::icon_button(ui, kit::Icon::ChevronDown, HISTORY, true)
        .on_hover_text("Recent searches, search in all open files");
    egui::Popup::menu(&button).show(|ui| {
        search_all_item(ui, s);
        if history.is_empty() {
            return;
        }
        ui.separator();
        for text in history {
            let shown = crate::grid::cell::grid_text(text.as_bytes(), 60);
            let label = if shown.cut {
                format!("{}…", shown.text)
            } else {
                shown.text
            };
            if ui.button(label).clicked() {
                s.text.clone_from(text);
                *search_now = true;
                ui.close();
            }
        }
        ui.separator();
        if ui.button(CLEAR_HISTORY).clicked() {
            s.history_clear = true;
            ui.close();
        }
    });
}

/// "Search in open files…  ⇧⌘F" (both layouts' search menus).
pub(super) fn search_all_item(ui: &mut egui::Ui, s: &mut crate::grid::SearchState) {
    let shortcut = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
        Modifiers::COMMAND | Modifiers::SHIFT,
        Key::F,
    ));
    if ui
        .add(egui::Button::new(SEARCH_ALL_ITEM).shortcut_text(shortcut))
        .on_hover_text("Search every open file tab at once")
        .clicked()
    {
        s.search_all = true;
        ui.close();
    }
}
