//! The Review changes window (step 22): every unsaved change of the file shown — columns,
//! deleted and added rows, changed cells with old → new — in a list that draws only the
//! lines on screen. A line with a place jumps there; a cell can be put back ("Undo this
//! change", a new undo step).

use eframe::egui::{self, RichText};
use rowray_core::edit::{ReviewItem, cell_values};
use rowray_core::{FieldParser, Record};

use super::View;
use crate::grid::GridState;
use crate::grid::cell::grid_text;
use crate::theme;
use crate::ui::{dialog, format_count, kit};

/// Window title (also the edit bar button's label).
pub const TITLE: &str = "Review changes";
/// A cell line's button.
pub const UNDO_THIS: &str = "Undo";
/// Opens a comparison of the file on disk with the edited rows.
pub const COMPARE_DISK: &str = "Compare with file on disk";

/// Height of one line.
const LINE: f32 = 22.0;
/// Characters of a value shown.
const VALUE_CHARS: usize = 40;

/// What was clicked.
enum Pick {
    /// Show this place: logical row and column, either may be missing.
    Go(Option<u64>, Option<usize>),
    /// Put this cell back to its value before.
    Undo(u64, usize, Vec<u8>),
}

/// Draws the window of the file shown, if open.
pub(super) fn window(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>) {
    let Some((source, index)) = view.shared else {
        return;
    };
    let snap = grid.edit.snap();
    grid.edit.review.sync(ctx, source, index, &snap);
    if !grid.edit.review.open {
        return;
    }
    let mut close = false;
    let mut pick = None;
    let t = theme::tokens_ctx(ctx);
    let area = ctx.content_rect();
    let frame = egui::Frame::new()
        .fill(t.bg)
        .stroke(egui::Stroke::new(1.0, t.line))
        .corner_radius(12)
        .shadow(ctx.global_style().visuals.popup_shadow)
        .inner_margin(dialog::MARGIN);
    egui::Window::new(TITLE)
        .id(egui::Id::unique(("review-window", view.file_id)))
        .title_bar(false)
        .collapsible(false)
        .resizable(true)
        .frame(frame)
        .default_width(560.0)
        .default_height(420.0)
        .min_width(360.0)
        .min_height(180.0)
        .default_pos(egui::pos2(
            (area.right() - 620.0).max(area.left() + 20.0),
            area.top() + 90.0,
        ))
        .show(ctx, |ui| {
            dialog::header(ui, Some(kit::Icon::Pencil), TITLE, &mut close);
            let counts = crate::ui::ChangeCounts::of(grid.edit.edits());
            let summary = crate::ui::change_summary(&counts);
            let line = if summary.is_empty() {
                "No unsaved changes.".to_owned()
            } else {
                summary
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(line).color(t.muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let b = kit::small_button(ui, Some(kit::Icon::Compare), COMPARE_DISK)
                        .on_hover_text(
                            "Open a comparison of the file as saved with your unsaved edits",
                        );
                    if b.clicked() {
                        grid.requests.compare_disk = true;
                    }
                });
            });
            if let Some(f) = &grid.edit.review.failed {
                ui.label(RichText::new(f).color(t.warn));
            }
            ui.add_space(6.0);
            ui.separator();
            pick = list(ui, grid, view);
        });
    if close {
        grid.edit.review.close();
    }
    match pick {
        Some(Pick::Go(row, column)) => go(grid, view, row, column),
        Some(Pick::Undo(row, column, before)) => {
            if grid
                .edit
                .set_cells(view.source, view.index, [(row, column, before)])
            {
                grid.share_edits();
                go(grid, view, Some(row), Some(column));
            }
        }
        None => {}
    }
}

fn list(ui: &mut egui::Ui, grid: &GridState, view: &View<'_>) -> Option<Pick> {
    let t = theme::tokens(ui);
    let Some(items) = grid.edit.review.items().cloned() else {
        if grid.edit.review.listing() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Listing changes…");
            });
        }
        return None;
    };
    let rows = grid.edit.rows(view.source, view.index);
    let names = grid.columns().cloned();
    let name = |c: usize| {
        names
            .as_ref()
            .map_or_else(String::new, |n| n.name(c).to_owned())
    };
    let file_names = file_header(view);
    let (mut parser, mut record) = (FieldParser::new(rows.delimiter()), Record::default());
    let mut pick = None;
    let stale = grid.edit.review.listing();
    let r = egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, LINE, items.len(), |ui, range| {
            for &item in &items[range] {
                ui.horizontal(|ui| {
                    ui.set_min_height(LINE);
                    let place = item.place();
                    let text = match item {
                        ReviewItem::ColumnAdded(c) => format!("Column added: {}", name(c)),
                        ReviewItem::ColumnRenamed(c) => {
                            let old = rows
                                .edits()
                                .columns()
                                .and_then(|l| l.file_column(c))
                                .and_then(|f| file_names.get(f).cloned())
                                .unwrap_or_default();
                            format!("Column renamed: {old} to {}", name(c))
                        }
                        ReviewItem::ColumnDeleted(f) => format!(
                            "Column deleted: {}",
                            file_names
                                .get(f)
                                .cloned()
                                .unwrap_or_else(|| format!("Column {}", f + 1))
                        ),
                        ReviewItem::ColumnOrder => "Column order changed".to_owned(),
                        ReviewItem::RowDeleted(r) => {
                            format!("Row {} of the file deleted", format_count(r + 1))
                        }
                        ReviewItem::RowAdded(r) => format!("Row {} added", format_count(r + 1)),
                        ReviewItem::Cell(r, c) => {
                            format!("Row {} · {}", format_count(r + 1), name(c))
                        }
                    };
                    let go = ui.add(egui::Button::new(text).frame(false));
                    if let ReviewItem::Cell(r, c) = item {
                        let (before, after) = cell_values(&rows, r, c, &mut parser, &mut record);
                        ui.label(
                            RichText::new(grid_text(&before, VALUE_CHARS).text).color(t.muted),
                        );
                        // The proportional font has no arrow; the monospace one has.
                        ui.label(RichText::new("→").monospace().color(t.muted));
                        ui.label(grid_text(&after, VALUE_CHARS).text);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let b = kit::small_button(ui, None, UNDO_THIS)
                                .on_hover_text("Put the value before back (a new undo step)");
                            if b.clicked() && !stale {
                                pick = Some(Pick::Undo(r, c, before));
                            }
                        });
                    }
                    if go.clicked() && place != (None, None) {
                        pick.get_or_insert(Pick::Go(place.0, place.1));
                    }
                });
            }
        });
    let _ = r;
    if items.is_empty() {
        ui.label(RichText::new("Nothing to review.").color(t.muted));
    }
    pick
}

/// The file's own column names (for deleted and renamed columns).
fn file_header(view: &View<'_>) -> Vec<String> {
    let mut record = Record::default();
    let rows = rowray_core::Rows::of(view.source, view.index);
    FieldParser::new(rows.delimiter()).parse(rows.file_header(), &mut record);
    record
        .iter()
        .map(|f| grid_text(f, VALUE_CHARS).text)
        .collect()
}

/// Shows a place: the row (clearing a filter that hides it) and the column.
fn go(grid: &mut GridState, view: &View<'_>, row: Option<u64>, column: Option<usize>) {
    let r = match row {
        Some(row) => {
            if grid.view.position_of(row).is_none() && grid.view.is_active() {
                grid.view.clear_all();
            }
            grid.view.position_of(row)
        }
        None => grid.cursor.map(|(r, _)| r).or(Some(0)),
    };
    let c = match column {
        Some(id) => {
            if grid.layout.is_hidden(id) {
                grid.layout.set_hidden(id, false);
            }
            grid.layout.position(id)
        }
        None => Some(grid.cursor.map_or(0, |(_, c)| c)),
    };
    let total = grid.row_total(view.index);
    if let (Some(r), Some(c)) = (r, c)
        && r < total.max(1)
    {
        grid.selection.click(
            crate::grid::selection::Kind::Cell,
            r,
            c,
            crate::grid::selection::Mode::Replace,
        );
        grid.cursor = Some((r, c));
        grid.scroll_to = Some(r);
        grid.scroll_to_col = Some(c);
    }
}
