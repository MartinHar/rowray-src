//! The header row: column names as stored; drag the right edge to resize (double-click it
//! to fit), drag a header to move the column, click it to select the column (Shift and
//! Cmd/Ctrl as for cells), right-click for sort and filter, auto-fit, freeze, hide, show and
//! the column's number format. A sorted column shows an arrow (and its place in the sort).

use eframe::egui::{self, Align2, CursorIcon, FontId, Rect, Role, Sense, pos2, vec2};

use super::fit::fit_width;
use super::{Col, Geometry, PAD, View};
use rowray_core::NumberFormat;
use rowray_core::stats::detect_formats;
use rowray_core::view::{SortAs, SortKey};

use crate::grid::cell::has_marks;
use crate::grid::selection::{Kind, Mode, Selection};
use crate::grid::{ColumnLayout, Columns, GridState};
use crate::theme;
use crate::ui::kit;

/// Header menu: fit the column to its name and the rows on screen.
pub const AUTO_FIT: &str = "Auto-fit width";
/// Header menu: fit every column.
pub const AUTO_FIT_ALL: &str = "Auto-fit all columns";
/// Header menu: freeze the columns up to this one.
pub const FREEZE: &str = "Freeze up to this column";
/// Header menu: stop freezing.
pub const UNFREEZE: &str = "Unfreeze columns";
/// Header menu: hide the column.
pub const HIDE: &str = "Hide column";
/// Header menu: the submenu of hidden columns.
pub const SHOW_HIDDEN: &str = "Show hidden column";
/// Header menu (in [`SHOW_HIDDEN`]): show every column.
pub const SHOW_ALL: &str = "Show all columns";
/// Header menu: numbers in the column are detected.
pub const FORMAT_AUTO: &str = "Numbers: detect";
/// Header menu: numbers are written `1,234.56`.
pub const FORMAT_DOT: &str = "Numbers: dot decimal (1,234.56)";
/// Header menu: numbers are written `1.234,56`.
pub const FORMAT_COMMA: &str = "Numbers: comma decimal (1.234,56)";
/// Header menu: sort by this column, smallest first.
pub const SORT_ASC: &str = "Sort ascending";
/// Header menu: sort by this column, largest first.
pub const SORT_DESC: &str = "Sort descending";
/// Header menu: add this column to the sort, smallest first.
pub const THEN_ASC: &str = "Then by this, ascending";
/// Header menu: add this column to the sort, largest first.
pub const THEN_DESC: &str = "Then by this, descending";
/// Header menu: how the column is compared.
pub const SORT_AS: &str = "Sort as";
/// Header menu: take the column out of the sort.
pub const REMOVE_SORT: &str = "Remove from sort";
/// Header menu: no sort.
pub const CLEAR_SORT: &str = "Clear sort";
/// Header menu: add a filter condition on the column.
pub const FILTER_COLUMN: &str = "Filter by this column…";
/// Width of the resize grip at a header's right edge.
const GRIP: f32 = 6.0;

/// Font of the header names (bold).
pub(super) fn font() -> FontId {
    FontId::new(12.5, crate::fonts::bold_family())
}

/// What the user did in the header.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum HeaderAction {
    Resize(usize, f32),
    AutoFit(usize),
    AutoFitAll,
    Move(usize, usize),
    Freeze(usize),
    Unfreeze,
    Hide(usize),
    Show(usize),
    ShowAll,
    /// Select the column at a visible position.
    Select(usize, Mode),
    /// Number format of a column id (`None`: detect).
    Format(usize, Option<NumberFormat>),
    /// Sort by a column id alone (descending?).
    Sort(usize, bool),
    /// Add a column id to the sort (descending?).
    ThenBy(usize, bool),
    /// Compare a sorted column id as.
    SortAs(usize, SortAs),
    /// Take a column id out of the sort.
    Unsort(usize),
    /// No sort.
    ClearSort,
    /// Add a filter condition on a column id.
    FilterColumn(usize),
    /// Edit mode: a new column left (`false`) or right of a column id.
    InsertColumn(usize, bool),
    /// Edit mode: delete a column id (or the whole columns selected with it).
    DeleteColumns(usize),
    /// Edit mode: rename a column id.
    Rename(usize),
}

/// What the header needs to draw.
pub(super) struct Header<'a, 'v> {
    pub(super) layout: &'a ColumnLayout,
    pub(super) columns: &'a Columns,
    pub(super) g: &'a Geometry,
    pub(super) cols: &'a [Col],
    pub(super) view: &'a View<'v>,
    pub(super) selection: &'a Selection,
    pub(super) formats: &'a [Option<NumberFormat>],
    /// Type badge per column id (`ID`, `123`…).
    pub(super) kinds: &'a [rowray_core::ColumnKind],
    /// The sort in force.
    pub(super) sort: &'a [SortKey],
    /// Column ids the filter in force tests.
    pub(super) filtered: &'a [usize],
    /// Sort and filter can run (every row counted).
    pub(super) can_sort: bool,
    /// Column actions of Edit mode.
    pub(super) edit: super::columns_edit::ColumnEdit<'a>,
    /// The edit layer (number formats are detected from edited values).
    pub(super) edits: &'a rowray_core::edit::Edits,
}

impl Header<'_, '_> {
    /// Draws the header; returns what the user did.
    pub(super) fn show(&self, ui: &mut egui::Ui) -> Option<HeaderAction> {
        let (columns, g, cols) = (self.columns, self.g, self.cols);
        let file_id = self.view.file_id;
        let t = theme::tokens(ui);
        let rect = g.header;
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, t.head);
        painter.hline(rect.x_range(), rect.bottom() - 0.5, (1.0, t.line));
        painter.text(
            pos2(rect.left() + g.num_w - PAD, rect.center().y),
            Align2::RIGHT_CENTER,
            "Row",
            FontId::proportional(11.5),
            t.muted,
        );
        let frozen_clip = Rect::from_min_max(
            pos2(rect.left() + g.num_w, rect.top()),
            pos2(g.view_left, rect.bottom()),
        );
        let scroll_clip = Rect::from_min_max(pos2(g.view_left, rect.top()), rect.max);
        let drag_id = egui::Id::unique(("grid-header-drag", file_id));
        let dragging: Option<usize> = ui.data(|d| d.get_temp(drag_id));
        let mut action = None;
        let mut drop_from = None;
        for c in cols {
            let clip = if c.frozen { frozen_clip } else { scroll_clip };
            let cell = Rect::from_min_size(pos2(c.x, rect.top()), vec2(c.w, rect.height()));
            let name = columns.name(c.id);
            let r = ui.interact(
                cell.intersect(clip),
                egui::Id::unique(("grid-header", file_id, c.id)),
                Sense::click_and_drag(),
            );
            r.widget_info(|| egui::WidgetInfo::labeled(Role::ColumnHeader, true, name));
            if self.selection.column_selected(c.pos) {
                painter
                    .with_clip_rect(clip)
                    .rect_filled(cell, 0.0, t.selected_head);
            } else if dragging == Some(c.pos) {
                painter.with_clip_rect(clip).rect_filled(cell, 0.0, t.hover);
            } else {
                let fill = crate::ui::hover::fill(ui, &r, egui::Color32::TRANSPARENT, t.hover);
                painter.with_clip_rect(clip).rect_filled(cell, 0.0, fill);
            }
            let color = if columns.is_extra(c.id) {
                t.warn
            } else {
                t.text
            };
            // A name with line-break or tab marks needs the monospace font (it has them).
            let name_font = if has_marks(name) {
                FontId::monospace(12.5)
            } else {
                font()
            };
            let p = painter.with_clip_rect(clip);
            let name_g = ui.fonts_mut(|f| f.layout_no_wrap(name.to_owned(), name_font, color));
            let badge_g = self.kinds.get(c.id).map(|k| {
                ui.fonts_mut(|f| {
                    f.layout_no_wrap(k.badge().to_owned(), FontId::monospace(10.5), t.muted)
                })
            });
            let place = self.sort.iter().position(|k| k.column == c.id);
            let mark = place.map(|p| {
                let k = self.sort[p];
                let arrow = super::filter::arrow(k.descending);
                let text = if self.sort.len() > 1 {
                    format!("{arrow}{}", p + 1)
                } else {
                    arrow.to_owned()
                };
                // Monospace: the built-in proportional font has no arrows.
                ui.fonts_mut(|f| f.layout_no_wrap(text, FontId::monospace(12.5), t.accent))
            });
            let filtered = self.filtered.contains(&c.id);
            // Name, then (if it all fits) the type and the marks right after it, as in
            // `amount 1.0 ↓`; if not, the marks keep to the right edge and the name is cut.
            let marks_w =
                mark.as_ref().map_or(0.0, |g| g.size().x + 4.0) + if filtered { 15.0 } else { 0.0 };
            let badge_w = badge_g.as_ref().map_or(0.0, |g| g.size().x + 5.0);
            let room = cell.width() - 2.0 * PAD;
            let y = cell.center().y;
            let mut x = cell.left() + PAD;
            let inline = name_g.size().x + badge_w + marks_w <= room;
            let name_max = if inline {
                room
            } else {
                (room - marks_w - 4.0).max(0.0)
            };
            let name_clip = Rect::from_min_size(pos2(x, cell.top()), vec2(name_max, cell.height()));
            let name_w = name_g.size().x;
            ui.painter_at(name_clip.intersect(clip)).galley(
                pos2(x, y - name_g.size().y / 2.0),
                name_g,
                color,
            );
            if inline {
                x += name_w + 5.0;
                if let Some(g) = badge_g {
                    p.galley(pos2(x, y - g.size().y / 2.0 + 0.5), g.clone(), t.muted);
                    x += g.size().x;
                }
            } else {
                x = cell.right() - PAD - marks_w;
            }
            if let Some(g) = mark {
                x += 4.0;
                p.galley(pos2(x, y - g.size().y / 2.0), g.clone(), t.accent);
                x += g.size().x;
            }
            if filtered {
                let r = Rect::from_center_size(pos2(x + 9.0, y), vec2(11.0, 11.0));
                kit::paint_icon(&p, kit::Icon::Filter, r, t.accent);
            }
            painter
                .with_clip_rect(clip)
                .vline(cell.right() - 0.5, cell.y_range(), (1.0, t.gline));
            let tip = if columns.is_extra(c.id) {
                format!("{name}: a field only some broken rows have")
            } else {
                name.to_owned()
            };
            let r = r.on_hover_text(tip);
            let grip = Rect::from_min_max(
                pos2(cell.right() - GRIP, cell.top()),
                pos2(cell.right() + 2.0, cell.bottom()),
            )
            .intersect(clip);
            let gr = ui.interact(
                grip,
                egui::Id::unique(("grid-grip", file_id, c.id)),
                Sense::click_and_drag(),
            );
            if gr.hovered() || gr.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            if gr.double_clicked() {
                action = Some(HeaderAction::AutoFit(c.id));
            } else if gr.dragged() {
                action = Some(HeaderAction::Resize(c.id, c.w + gr.drag_delta().x));
            }
            if r.double_clicked() && self.edit.on && self.edit.has_header {
                action = Some(HeaderAction::Rename(c.id));
            } else if r.clicked() {
                let m = ui.input(|i| i.modifiers);
                action = Some(HeaderAction::Select(
                    c.pos,
                    Mode::from_modifiers(m.shift, m.command),
                ));
            }
            if r.drag_started() && !gr.dragged() {
                ui.data_mut(|d| d.insert_temp(drag_id, c.pos));
            }
            if r.drag_stopped()
                && let Some(from) = dragging
            {
                drop_from = Some(from);
            }
            r.context_menu(|ui| {
                if let Some(a) = self.menu(ui, c) {
                    action = Some(a);
                }
            });
        }
        // Moving a column: a line where it will land.
        let pointer = ui.ctx().pointer_interact_pos();
        let target = |p: egui::Pos2| {
            cols.iter()
                .find(|c| p.x >= c.x && p.x < c.x + c.w)
                .or_else(|| {
                    if p.x < rect.left() + g.num_w {
                        cols.first()
                    } else {
                        cols.last()
                    }
                })
                .map(|c| (c.pos, c.x))
        };
        if dragging.is_some()
            && ui.input(|i| i.pointer.primary_down())
            && let Some((_, x)) = pointer.and_then(target)
        {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            painter.vline(x, rect.y_range(), (2.0, t.accent));
        }
        if let Some(from) = drop_from {
            ui.data_mut(|d| d.remove::<usize>(drag_id));
            if let Some((to, _)) = pointer.and_then(target)
                && to != from
            {
                action = Some(HeaderAction::Move(from, to));
            }
        } else if dragging.is_some() && !ui.input(|i| i.pointer.primary_down()) {
            ui.data_mut(|d| d.remove::<usize>(drag_id));
        }
        action
    }

    fn menu(&self, ui: &mut egui::Ui, c: &Col) -> Option<HeaderAction> {
        let (layout, columns) = (self.layout, self.columns);
        let mut action = None;
        ui.label(egui::RichText::new(columns.name(c.id)).strong());
        ui.separator();
        let sort = self.sort;
        let sorted = sort.iter().find(|k| k.column == c.id).copied();
        let r = ui.add_enabled_ui(self.can_sort, |ui| {
            if ui.button(SORT_ASC).clicked() {
                action = Some(HeaderAction::Sort(c.id, false));
            }
            if ui.button(SORT_DESC).clicked() {
                action = Some(HeaderAction::Sort(c.id, true));
            }
            let only_this = sort.len() == 1 && sorted.is_some();
            if !sort.is_empty() && !only_this {
                if ui.button(THEN_ASC).clicked() {
                    action = Some(HeaderAction::ThenBy(c.id, false));
                }
                if ui.button(THEN_DESC).clicked() {
                    action = Some(HeaderAction::ThenBy(c.id, true));
                }
            }
            if let Some(k) = sorted {
                ui.menu_button(SORT_AS, |ui| {
                    for a in SortAs::ALL {
                        if ui.radio(k.sort_as == a, a.label()).clicked() {
                            action = Some(HeaderAction::SortAs(c.id, a));
                        }
                    }
                });
                if sort.len() > 1 && ui.button(REMOVE_SORT).clicked() {
                    action = Some(HeaderAction::Unsort(c.id));
                }
            }
            if !sort.is_empty() && ui.button(CLEAR_SORT).clicked() {
                action = Some(HeaderAction::ClearSort);
            }
            if ui.button(FILTER_COLUMN).clicked() {
                action = Some(HeaderAction::FilterColumn(c.id));
            }
        });
        r.response
            .on_disabled_hover_text("Sort and filter are available once every row is counted");
        ui.separator();
        if ui.button(AUTO_FIT).clicked() {
            action = Some(HeaderAction::AutoFit(c.id));
        }
        if ui.button(AUTO_FIT_ALL).clicked() {
            action = Some(HeaderAction::AutoFitAll);
        }
        ui.separator();
        let last = layout.visible().len().saturating_sub(1);
        if c.pos < last && ui.button(FREEZE).clicked() {
            action = Some(HeaderAction::Freeze(c.pos));
        }
        if layout.frozen() > 0 && ui.button(UNFREEZE).clicked() {
            action = Some(HeaderAction::Unfreeze);
        }
        ui.separator();
        if ui.add_enabled(last > 0, egui::Button::new(HIDE)).clicked() {
            action = Some(HeaderAction::Hide(c.id));
        }
        let hidden = layout.hidden();
        if !hidden.is_empty() {
            ui.menu_button(SHOW_HIDDEN, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        for id in &hidden {
                            if ui.button(columns.name(*id)).clicked() {
                                action = Some(HeaderAction::Show(*id));
                            }
                        }
                    });
                ui.separator();
                if ui.button(SHOW_ALL).clicked() {
                    action = Some(HeaderAction::ShowAll);
                }
            });
        }
        ui.separator();
        let chosen = self.formats.get(c.id).copied().flatten();
        // Detected from the first rows: about 200 rows, only while the menu is open.
        let detected = detect_formats(
            rowray_core::Rows::of(self.view.source, self.view.index).with_edits(self.edits),
            &[c.id],
        )
        .first()
        .copied()
        .unwrap_or_default();
        let auto = ui
            .radio(chosen.is_none(), FORMAT_AUTO)
            .on_hover_text(format!("Detected: {}", detected.describe()));
        if auto.clicked() {
            action = Some(HeaderAction::Format(c.id, None));
        }
        for (f, label) in [
            (NumberFormat::Dot, FORMAT_DOT),
            (NumberFormat::Comma, FORMAT_COMMA),
        ] {
            if ui.radio(chosen == Some(f), label).clicked() {
                action = Some(HeaderAction::Format(c.id, Some(f)));
            }
        }
        if let Some(a) = self.edit.menu(ui, c.id) {
            action = Some(a);
        }
        if action.is_some() {
            ui.close();
        }
        action
    }
}

/// Applies a header action. Fits measure the rows on screen (`first`, `count`).
#[allow(clippy::too_many_arguments)]
pub(super) fn apply(
    ui: &egui::Ui,
    grid: &mut GridState,
    view: &View<'_>,
    columns: &Columns,
    action: HeaderAction,
    first: u64,
    count: u64,
    char_w: f32,
) {
    match action {
        HeaderAction::Resize(id, w) => grid.layout.set_width(id, w),
        HeaderAction::AutoFit(id) => {
            let rows = grid.read_rows(view.source, view.index, first, count);
            let w = fit_width(ui, columns, id, rows, char_w);
            grid.layout
                .set_width(id, w.min(crate::grid::layout::FIT_MAX));
        }
        HeaderAction::AutoFitAll => {
            let ids = grid.layout.visible().to_vec();
            let rows = grid.read_rows(view.source, view.index, first, count);
            let widths = super::fit_widths(ui, columns, &ids, rows, char_w);
            grid.layout.fit(widths);
        }
        HeaderAction::Move(from, to) => {
            grid.layout.move_visible(from, to);
            grid.cursor = None;
            grid.selection.clear();
        }
        HeaderAction::Select(pos, mode) => {
            let row = grid.cursor.map_or(first, |(r, _)| r);
            grid.selection.click(Kind::Column, row, pos, mode);
            grid.cursor = Some((row, pos));
        }
        HeaderAction::Format(id, f) => {
            if let Some(slot) = grid.formats.get_mut(id) {
                *slot = f;
            }
        }
        HeaderAction::Sort(id, desc) => grid.view.sort_by(id, desc),
        HeaderAction::ThenBy(id, desc) => grid.view.then_by(id, desc),
        HeaderAction::SortAs(id, a) => grid.view.set_sort_as(id, a),
        HeaderAction::Unsort(id) => grid.view.unsort(id),
        HeaderAction::ClearSort => grid.view.clear_sort(),
        HeaderAction::FilterColumn(id) => grid.view.add_condition(id),
        HeaderAction::Freeze(pos) => grid.layout.set_frozen(pos + 1),
        HeaderAction::Unfreeze => grid.layout.set_frozen(0),
        HeaderAction::Hide(id) => {
            grid.layout.set_hidden(id, true);
            grid.cursor = None;
            grid.selection.clear();
        }
        HeaderAction::Show(id) => {
            grid.layout.set_hidden(id, false);
            grid.cursor = None;
            grid.selection.clear();
        }
        HeaderAction::ShowAll => {
            grid.layout.show_all();
            grid.cursor = None;
            grid.selection.clear();
        }
        HeaderAction::InsertColumn(..)
        | HeaderAction::DeleteColumns(_)
        | HeaderAction::Rename(_) => {
            super::columns_edit::apply(grid, view, action);
        }
    }
}
