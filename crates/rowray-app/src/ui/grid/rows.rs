//! Painting the rows on screen: row numbers (broken rows marked), cells as stored (cut to
//! their width), missing fields dimmed, the cursor; and the tooltip of a cut cell or a
//! broken row's number.

use eframe::egui::{self, Align2, FontId, Rect, pos2, vec2};
use rowray_core::edit::Edits;
use rowray_core::view::RowView;
use rowray_core::{ColumnKind, Record};

use super::{Col, Geometry, PAD, TOOLTIP_BYTES, View};
use crate::grid::cell::{EMPTY_MARK, detail_text, grid_text, mark_spaces};
use crate::grid::search::{Mark, SearchState};
use crate::grid::selection::Selection;
use crate::grid::{DrawnCell, ROW_CUT_MARK, broken_row, row_is_cut};
use crate::theme;
use crate::ui::format_count;

/// What drawing the rows found.
#[derive(Default)]
pub(super) struct RowsOut {
    pub(super) drawn: Vec<DrawnCell>,
    pub(super) tooltip: Option<String>,
}

pub(super) struct Paint<'a, 'u> {
    pub(super) ui: &'u egui::Ui,
    pub(super) t: &'a theme::Tokens,
    pub(super) font: &'a FontId,
    /// Font of the row numbers.
    pub(super) num_font: &'a FontId,
    pub(super) char_w: f32,
    /// Font of number cells (monospace: digits line up).
    pub(super) number_font: &'a FontId,
    /// Type of each column id: numbers are right-aligned.
    pub(super) kinds: &'a [ColumnKind],
    pub(super) g: &'a Geometry,
    pub(super) view: &'a View<'a>,
    pub(super) selection: &'a Selection,
    pub(super) search: &'a SearchState,
    /// The sort and filter view (`None`: grid rows are data rows).
    pub(super) row_view: Option<&'a RowView>,
    /// Edited cells (marked).
    pub(super) edits: &'a Edits,
}

/// Fill of an edited cell (the accent, light).
fn edited_fill(t: &theme::Tokens) -> egui::Color32 {
    t.accent.gamma_multiply(0.14)
}

/// The mark in an edited cell's top-right corner.
fn corner_mark(painter: &egui::Painter, cell: Rect, t: &theme::Tokens) {
    let s = 6.0;
    let (r, top) = (cell.right() - 1.0, cell.top() + 1.0);
    painter.add(egui::Shape::convex_polygon(
        vec![pos2(r - s, top), pos2(r, top), pos2(r, top + s)],
        t.accent,
        egui::Stroke::NONE,
    ));
}

impl Paint<'_, '_> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn rows(
        &self,
        rows: &[Record],
        first: u64,
        offset: f32,
        cols: &[Col],
        cursor: Option<(u64, usize)>,
        hover: Option<egui::Pos2>,
        record: bool,
    ) -> RowsOut {
        let (t, g) = (self.t, self.g);
        let mut out = RowsOut::default();
        let painter = self.ui.painter_at(g.body);
        let frozen_clip = Rect::from_min_max(
            pos2(g.body.left() + g.num_w, g.body.top()),
            pos2(g.view_left, g.body.bottom()),
        );
        let scroll_clip = Rect::from_min_max(pos2(g.view_left, g.body.top()), g.body.max);
        let index = self.view.index;
        let row_h = g.row_h;
        for (k, rec) in rows.iter().enumerate() {
            let row = first + k as u64;
            // The data row: for broken-row marks, the row number and long rows.
            let file_row = self
                .row_view
                .map_or(row, |v| v.row(row).unwrap_or(u64::MAX));
            let top = g.body.top() + k as f32 * row_h - offset;
            let row_rect =
                Rect::from_min_size(pos2(g.body.left(), top), vec2(g.body.width(), row_h));
            // Broken and long rows are the file's: through the row it shows (none for an
            // added row).
            let rows = rowray_core::Rows::of(self.view.source, index).with_edits(self.edits);
            let source_row = rows.source_row(file_row);
            let broken = source_row.and_then(|r| broken_row(index, r));
            let patch = rows.patch(file_row);
            if broken.is_some() {
                painter.rect_filled(row_rect, 0.0, t.warn_bg);
            } else if self.view.calm && row % 2 == 1 {
                // Native Calm: zebra stripes, as in the mockup.
                painter.rect_filled(row_rect, 0.0, t.zebra);
            }
            painter.hline(row_rect.x_range(), row_rect.bottom() - 0.5, (1.0, t.gline));
            let num_rect = Rect::from_min_size(row_rect.min, vec2(g.num_w, row_h));
            if broken.is_none() {
                painter.rect_filled(num_rect.shrink2(vec2(0.0, 0.5)), 0.0, t.head);
            }
            if self.selection.row_selected(row) {
                painter.rect_filled(num_rect, 0.0, t.accent.gamma_multiply(0.35));
            } else if cursor.is_some_and(|(r, _)| r == row) {
                painter.rect_filled(num_rect, 0.0, t.selected);
            }
            if broken.is_some() {
                // A bar at the left edge marks a broken row (the fonts have no warning sign).
                painter.rect_filled(
                    Rect::from_min_size(num_rect.min, vec2(3.0, row_h)),
                    0.0,
                    t.warn,
                );
            }
            if patch.is_some() && rows.row_changed(file_row) {
                // A dot before the number marks a row with changes.
                painter.circle_filled(
                    pos2(num_rect.left() + 7.0, num_rect.center().y),
                    2.5,
                    t.accent,
                );
            }
            painter.text(
                pos2(num_rect.right() - PAD, num_rect.center().y),
                Align2::RIGHT_CENTER,
                format_count(file_row.saturating_add(1)),
                self.num_font.clone(),
                if broken.is_some() { t.warn } else { t.muted },
            );
            if let (Some(b), Some(p)) = (broken, hover)
                && num_rect.contains(p)
            {
                out.tooltip = Some(format!(
                    "Line {}: {} ({} fields, expected {})",
                    format_count(b.line),
                    b.kind.describe(),
                    b.fields,
                    index.expected_fields()
                ));
            }
            let cut_row = source_row.is_some_and(|r| row_is_cut(index, r));
            for c in cols {
                let clip = if c.frozen { frozen_clip } else { scroll_clip };
                let cell_rect = Rect::from_min_size(pos2(c.x, top), vec2(c.w, row_h));
                let cell_painter = painter.with_clip_rect(clip);
                let text_painter =
                    painter.with_clip_rect(cell_rect.shrink2(vec2(PAD, 0.0)).intersect(clip));
                let at = pos2(cell_rect.left() + PAD, cell_rect.center().y);
                let mark = self.search.mark(row, c.id);
                let numeric = matches!(
                    self.kinds.get(c.id),
                    Some(ColumnKind::Integer | ColumnKind::Decimal)
                );
                let fill = match mark {
                    Mark::Current => Some(t.match_current),
                    _ if self.selection.contains(row, c.pos) => Some(t.selected),
                    Mark::Hit => Some(t.match_bg),
                    Mark::None => None,
                };
                let edited = patch.is_some() && rows.is_changed(file_row, c.id);
                if edited {
                    cell_painter.rect_filled(cell_rect, 0.0, edited_fill(t));
                }
                if let Some(fill) = fill {
                    cell_painter.rect_filled(cell_rect, 0.0, fill);
                }
                if edited {
                    corner_mark(&cell_painter, cell_rect, t);
                }
                match rec.get(c.id) {
                    Some(field) => {
                        let max = ((c.w - 2.0 * PAD) / self.char_w).max(0.0) as usize + 1;
                        let mut shown = grid_text(field, max);
                        if self.view.show_spaces {
                            if field.is_empty() {
                                text_painter.text(
                                    at,
                                    Align2::LEFT_CENTER,
                                    EMPTY_MARK,
                                    FontId::proportional(11.5),
                                    t.muted,
                                );
                            } else if let Some(marked) = mark_spaces(&shown.text, shown.cut) {
                                shown.text = marked;
                                shown.marks = true;
                            }
                        }
                        if (shown.cut || shown.marks)
                            && hover.is_some_and(|p| cell_rect.intersect(clip).contains(p))
                        {
                            let (text, more) = detail_text(field, TOOLTIP_BYTES);
                            out.tooltip = Some(if more { format!("{text}…") } else { text });
                        }
                        if record {
                            out.drawn.push(DrawnCell {
                                row,
                                column: c.id,
                                text: shown.text.clone(),
                                x: c.x,
                                y: top,
                            });
                        }
                        if numeric && !shown.cut && !shown.marks {
                            // Numbers: right-aligned and monospace, so decimals line up.
                            text_painter.text(
                                pos2(cell_rect.right() - PAD, cell_rect.center().y),
                                Align2::RIGHT_CENTER,
                                shown.text,
                                self.number_font.clone(),
                                t.text,
                            );
                        } else {
                            // Marks (↵ → □ ·) are in the monospace font only.
                            let font = if shown.marks {
                                self.number_font
                            } else {
                                self.font
                            };
                            text_painter.text(
                                at,
                                Align2::LEFT_CENTER,
                                shown.text,
                                font.clone(),
                                t.text,
                            );
                        }
                    }
                    None if cut_row => {
                        text_painter.text(
                            at,
                            Align2::LEFT_CENTER,
                            ROW_CUT_MARK,
                            self.font.clone(),
                            t.muted,
                        );
                    }
                    None => {
                        // A field this row doesn't have (a broken row): dimmed, not empty.
                        cell_painter.rect_filled(cell_rect.shrink(3.0), 2.0, t.hover);
                    }
                }
                cell_painter.vline(cell_rect.right() - 0.5, cell_rect.y_range(), (1.0, t.gline));
                if mark == Mark::Current && cursor != Some((row, c.pos)) {
                    cell_painter.rect_stroke(
                        cell_rect.shrink(0.5),
                        0.0,
                        (2.0, t.match_ring),
                        egui::StrokeKind::Inside,
                    );
                }
                if cursor == Some((row, c.pos)) {
                    cell_painter.rect_stroke(
                        cell_rect.shrink(0.5),
                        0.0,
                        (if self.view.calm { 2.0 } else { 1.5 }, t.accent),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        out
    }
}
