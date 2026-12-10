//! The Edit switch and Save button of a file (step 20), in Split Desk's file toolbar and
//! Native Calm's window toolbar.

use eframe::egui;

use super::View;
use crate::grid::GridState;
use crate::ui::{icon_only, kit};

/// The Edit switch.
pub const EDIT_LABEL: &str = "Edit";
/// The Save button (shown while editing).
pub const SAVE_LABEL: &str = "Save";
/// The Review changes button (shown while editing).
pub const REVIEW_LABEL: &str = "Review";

/// Draws Save and Review (while editing) and the Edit switch, right to left. `narrow`: icons only.
pub fn buttons(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>, narrow: bool) {
    let shortcut = |key| {
        ui.ctx()
            .format_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, key))
    };
    let (edit_keys, save_keys) = (shortcut(egui::Key::E), shortcut(egui::Key::S));
    if grid.edit.on {
        let dirty = grid.edit.is_dirty() || grid.columns_moved();
        ui.add_enabled_ui(dirty, |ui| {
            let b = kit::primary(ui, None, SAVE_LABEL)
                .on_hover_text(format!(
                    "Save over the file; the original is kept as .bak ({save_keys})"
                ))
                .on_disabled_hover_text("No changes to save");
            if b.clicked() {
                grid.requests.save = true;
            }
        });
        let open = grid.edit.review.open;
        let b = if narrow {
            icon_only::button(ui, kit::Icon::List, super::review::TITLE, None, open)
        } else {
            kit::button(ui, Some(kit::Icon::List), REVIEW_LABEL, None, open)
        };
        if b.on_hover_text("List every unsaved change; jump to one or undo it")
            .clicked()
        {
            if open {
                grid.edit.review.close();
            } else {
                grid.edit.review.open = true;
            }
        }
    }
    let ready = view.shared.is_some();
    let tip = if ready {
        format!("Turn editing on or off ({edit_keys}). Files open read-only.")
    } else {
        "Editing is available once the rows are counted.".to_owned()
    };
    let on = grid.edit.on;
    let b = if narrow {
        icon_only::button(ui, kit::Icon::Pencil, EDIT_LABEL, None, on)
    } else {
        kit::button(ui, Some(kit::Icon::Pencil), EDIT_LABEL, None, on)
    };
    if b.on_hover_text(tip).clicked() {
        grid.requests.toggle_edit = true;
    }
}

/// The Run again button of the out-of-date line.
pub const RUN_AGAIN: &str = "Run again";

/// After edits: a line naming the results made before them (search, sort and filter, the
/// file check), with Run again. Nothing re-runs by itself, so rows don't move while typing.
pub(super) fn stale_line(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    let search = grid.search.out_of_date();
    let rows = grid.view.out_of_date();
    let check = grid.health.out_of_date();
    let what: Vec<&str> = [
        (search, "search results"),
        (rows, "sort and filter"),
        (check, "file check"),
    ]
    .into_iter()
    .filter_map(|(on, name)| on.then_some(name))
    .collect();
    if what.is_empty() {
        return;
    }
    let t = crate::theme::tokens(ui);
    let mut again = false;
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(12, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let text = format!("Out of date after your edits: {}", what.join(", "));
                ui.label(egui::RichText::new(text).color(t.warn).small());
                again = kit::small_button(ui, None, RUN_AGAIN).clicked();
            });
        });
    if again {
        if search {
            grid.search.request(ui.ctx(), view.shared);
        }
        if rows {
            grid.view.run_again();
        }
        if check {
            grid.health.again();
        }
    }
}

/// The Stop button of a big change.
pub const STOP_CHANGE: &str = "Stop";

/// While a big change runs on a worker: what it is, how far, and Stop.
pub(super) fn bulk_line(ui: &mut egui::Ui, grid: &mut GridState) {
    let Some(job) = &grid.edit.bulk else {
        return;
    };
    let t = crate::theme::tokens(ui);
    let mut stop = false;
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(12, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let pct = (job.progress.fraction() * 100.0).floor();
                let text = format!("{}… {pct:.0} %", job.what);
                ui.label(egui::RichText::new(text).color(t.muted).small());
                stop = kit::small_button(ui, None, STOP_CHANGE).clicked();
            });
        });
    if stop {
        job.cancel.cancel();
    }
}
