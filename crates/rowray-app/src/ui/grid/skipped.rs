//! The list of cells left out of the totals (click "Skipped" in the status bar): row,
//! column and value of each, with a button that shows the cell in the grid.

use eframe::egui::{self, RichText, ScrollArea};

use super::View;
use crate::grid::cell::grid_text;
use crate::grid::{GridState, TotalsStatus};
use crate::ui::format_count;

/// Title of the window.
pub const SKIPPED_TITLE: &str = "Skipped cells";
/// Characters of a value shown in the list.
const VALUE_CHARS: usize = 60;

pub(super) fn window(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>) {
    if !grid.skipped_open {
        return;
    }
    let (TotalsStatus::Done(t), Some(columns)) = (grid.totals.status(), grid.columns().cloned())
    else {
        grid.skipped_open = false;
        return;
    };
    let mut open = true;
    let mut go = None;
    egui::Window::new(SKIPPED_TITLE)
        .id(egui::Id::unique(("skipped", view.file_id)))
        .open(&mut open)
        .collapsible(false)
        .default_size([480.0, 360.0])
        .show(ctx, |ui| {
            let listed = t.skipped_cells.len() as u64;
            ui.label(format!(
                "{} selected cells aren't numbers and are left out of the sum.",
                format_count(t.skipped)
            ));
            if t.skipped > listed {
                ui.weak(format!("The first {} are listed.", format_count(listed)));
            }
            ui.separator();
            let row_h = ui.spacing().interact_size.y + 2.0;
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show_rows(ui, row_h, t.skipped_cells.len(), |ui, range| {
                    for cell in &t.skipped_cells[range] {
                        // Cells are grid rows; the file's row number is shown.
                        let file_row = grid.file_row(cell.row);
                        let value = grid
                            .cell_bytes(view.source, view.index, cell.row, cell.field)
                            .map(|v| grid_text(&v, VALUE_CHARS).text);
                        let pos = grid
                            .layout
                            .visible()
                            .iter()
                            .position(|&id| id == cell.field);
                        ui.horizontal(|ui| {
                            let b = ui.add_enabled(
                                pos.is_some(),
                                egui::Button::new(format!(
                                    "Row {}",
                                    format_count(file_row.saturating_add(1))
                                )),
                            );
                            let b = b.on_disabled_hover_text("The column is hidden");
                            if b.clicked() {
                                go = pos.map(|p| (cell.row, p));
                            }
                            ui.weak(columns.name(cell.field));
                            ui.label(RichText::new(value.unwrap_or_default()).monospace());
                        });
                    }
                });
        });
    grid.skipped_open = open;
    if let Some((row, pos)) = go {
        grid.cursor = Some((row, pos));
        grid.scroll_to = Some(row);
        grid.scroll_to_col = Some(pos);
    }
}
