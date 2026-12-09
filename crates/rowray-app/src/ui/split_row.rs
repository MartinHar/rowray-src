//! A row whose right-aligned group moves to its own line when it doesn't fit, so the
//! left items and the right group never overlap in a narrow window.

use eframe::egui;

use super::kit::{remember_width, stored_width};

/// A row of `left` items and a right-aligned `right` group. The left items wrap; the
/// right group sits on the last line when it fits there and gets a line of its own
/// below when it doesn't, so the two never overlap. `right`'s width is kept under `id`
/// (measured the frame before). `state` is what both parts change.
pub fn split_row<S>(
    ui: &mut egui::Ui,
    id: egui::Id,
    state: &mut S,
    left: impl FnOnce(&mut egui::Ui, &mut S),
    right: impl FnOnce(&mut egui::Ui, &mut S),
) {
    let need = stored_width(ui, id, 0.0);
    let mut right = Some(right);
    ui.horizontal_wrapped(|ui| {
        left(ui, state);
        if line_room(ui) >= need
            && let Some(r) = right.take()
        {
            right_group(ui, id, state, r);
        }
    });
    if let Some(r) = right.take() {
        ui.horizontal(|ui| right_group(ui, id, state, r));
    }
}

fn right_group<S>(
    ui: &mut egui::Ui,
    id: egui::Id,
    state: &mut S,
    right: impl FnOnce(&mut egui::Ui, &mut S),
) {
    let used = ui
        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let start = ui.cursor().right();
            right(ui, state);
            start - ui.cursor().right()
        })
        .inner;
    // A little room before the left items.
    remember_width(ui, id, used + 12.0);
}

/// Width left on the current line. In a wrapping layout egui's `available_width` is the
/// whole line's, not what is left after the items already on it.
pub fn line_room(ui: &egui::Ui) -> f32 {
    (ui.max_rect().right() - ui.cursor().left()).max(0.0)
}
