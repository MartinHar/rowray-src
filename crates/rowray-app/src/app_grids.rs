//! What the app takes from the grids each frame: searches for the history, requests made
//! from a grid's toolbar, and column layouts to save.

use eframe::egui;

use super::{Action, RowrayApp};

impl RowrayApp {
    /// Takes searches made (and Clear history) from the grids into the in-memory history.
    pub(super) fn take_search_history(&mut self) {
        for file in &mut self.files {
            let s = &mut file.grid.search;
            if std::mem::take(&mut s.history_clear) {
                self.search_history.clear();
            }
            if let Some(text) = s.history_add.take() {
                self.search_history.add(&text);
            }
        }
    }

    /// Toggles asked for from inside a grid (its toolbar), as actions.
    pub(super) fn take_grid_requests(&mut self, actions: &mut Vec<Action>) {
        for file in &mut self.files {
            let r = std::mem::take(&mut file.grid.requests);
            if r.toggle_spaces {
                actions.push(Action::ToggleSpaces);
            }
            if r.toggle_columns {
                actions.push(Action::ToggleColumns);
            }
            if r.compare_with {
                actions.push(Action::NewCompare(Some(file.path.clone()), None));
            }
            if r.close_inspector && self.settings.inspector_visible {
                actions.push(Action::ToggleInspector);
            }
            if r.toggle_edit {
                actions.push(Action::Edit(file.id, super::EditAction::Toggle));
            }
            if r.save {
                actions.push(Action::Edit(file.id, super::EditAction::Save));
            }
            if r.compare_disk {
                actions.push(Action::Edit(file.id, super::EditAction::CompareWithDisk));
            }
            if std::mem::take(&mut file.grid.search.search_all) {
                actions.push(Action::SearchAll);
            }
        }
    }

    /// Puts saved column layouts back and saves changed ones (see [`crate::layouts`]).
    pub(super) fn sync_layouts(&mut self, ctx: &egui::Context) {
        let dragging = ctx.input(|i| i.pointer.any_down());
        if crate::layouts::sync(&mut self.files, &mut self.settings, dragging) {
            self.store.save(&self.settings);
        }
    }
}
