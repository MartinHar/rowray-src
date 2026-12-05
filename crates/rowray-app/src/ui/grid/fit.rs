//! Column widths that fit their content: the row-number column for the file's row count,
//! and data columns for their name (with the type badge) and the rows on screen.

use eframe::egui;
use rowray_core::Record;

use super::{BADGE_ROOM, FIT_CHARS, PAD, header};
use crate::grid::Columns;
use crate::grid::cell::grid_text;
use crate::ui::format_count;

/// Width of the row-number column for `total` rows.
pub(super) fn number_width(total: u64, char_w: f32) -> f32 {
    // Digits, group spaces and a little room.
    let chars = format_count(total.max(1)).chars().count() + 1;
    chars as f32 * char_w + 2.0 * PAD
}

/// Widths that fit the header name and the parsed rows of each column in `ids`.
pub(super) fn fit_widths(
    ui: &egui::Ui,
    columns: &Columns,
    ids: &[usize],
    rows: &[Record],
    char_w: f32,
) -> Vec<(usize, f32)> {
    ids.iter()
        .map(|&id| (id, fit_width(ui, columns, id, rows, char_w)))
        .collect()
}

/// Width that fits column `id`'s name and its cells in `rows`.
pub(super) fn fit_width(
    ui: &egui::Ui,
    columns: &Columns,
    id: usize,
    rows: &[Record],
    char_w: f32,
) -> f32 {
    let cells = rows
        .iter()
        .filter_map(|r| r.get(id))
        .map(|f| grid_text(f, FIT_CHARS).text.chars().count())
        .max()
        .unwrap_or(0);
    let name = ui.fonts_mut(|f| {
        f.layout_no_wrap(
            columns.name(id).to_owned(),
            header::font(),
            egui::Color32::WHITE,
        )
        .size()
        .x
    });
    // Room for the type badge after the name.
    (cells as f32 * char_w).max(name + 12.0 + BADGE_ROOM) + 2.0 * PAD + 2.0
}
