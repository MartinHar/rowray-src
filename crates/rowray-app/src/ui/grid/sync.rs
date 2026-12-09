//! What the grid brings up to date each frame: the sort and filter view (and what depends
//! on its rows), and the totals of the selection.

use eframe::egui;

use super::View;
use crate::grid::GridState;

/// Brings the sort and filter view up to date; when its rows change, the grid goes back to
/// the top and the search runs again on the new rows.
pub(super) fn view(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>) {
    let Some((source, index)) = view.shared else {
        return;
    };
    if grid.view.sync(ctx, source, index, &grid.formats) {
        grid.rows_changed();
        grid.search.rows = grid.view.current().cloned();
        if grid.search.results().is_some() || grid.search.pending {
            grid.search.request(ctx, view.shared);
        }
    }
}

/// Brings the totals of the selection up to date (from two selected cells on).
pub(super) fn totals(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>) {
    let total = grid.row_total(view.index);
    let several = grid
        .selection
        .has_several_cells(total, grid.layout.visible().len());
    if !several {
        grid.totals.clear();
        grid.skipped_open = false;
        return;
    }
    let Some((source, index)) = view.shared else {
        grid.totals.wait();
        return;
    };
    let blocks = grid.selection.blocks(grid.layout.visible(), total);
    let rows = grid.view.current().cloned();
    let generation = grid.view.generation();
    grid.totals.update(
        ctx,
        source,
        index,
        (grid.edit.edits(), grid.edit.version()),
        blocks,
        &grid.formats,
        rows.as_ref(),
        generation,
    );
}
