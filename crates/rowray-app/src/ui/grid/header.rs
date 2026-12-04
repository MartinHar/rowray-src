//! The header row: column names as stored; drag the right edge to resize (double-click it
//! to fit), drag a header to move the column, right-click for auto-fit, freeze, hide and
//! show.

use eframe::egui::{self, Align2, CursorIcon, FontId, Rect, Role, Sense, pos2, vec2};

use super::{Col, Geometry, PAD, View, fit_width};
use crate::grid::cell::has_marks;
use crate::grid::{ColumnLayout, Columns, GridState};
use crate::theme;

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
/// Width of the resize grip at a header's right edge.
const GRIP: f32 = 6.0;

/// Font of the header names.
pub(super) fn font() -> FontId {
    FontId::proportional(13.0)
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
}

/// Draws the header; returns what the user did.
pub(super) fn show(
    ui: &mut egui::Ui,
    layout: &ColumnLayout,
    columns: &Columns,
    g: &Geometry,
    cols: &[Col],
    file_id: u64,
) -> Option<HeaderAction> {
    let t = theme::tokens(ui);
    let rect = g.header;
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, t.panel);
    painter.hline(rect.x_range(), rect.bottom() - 0.5, (1.0, t.line));
    painter.text(
        pos2(rect.left() + g.num_w - PAD, rect.center().y),
        Align2::RIGHT_CENTER,
        "#",
        font(),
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
        if r.hovered() || dragging == Some(c.pos) {
            painter.with_clip_rect(clip).rect_filled(cell, 0.0, t.hover);
        }
        let color = if columns.is_extra(c.id) {
            t.warn
        } else {
            t.text
        };
        // A name with line-break or tab marks needs the monospace font (it has them).
        let name_font = if has_marks(name) {
            FontId::monospace(13.0)
        } else {
            font()
        };
        ui.painter_at(cell.shrink2(vec2(PAD, 0.0)).intersect(clip))
            .text(
                pos2(cell.left() + PAD, cell.center().y),
                Align2::LEFT_CENTER,
                name,
                name_font,
                color,
            );
        painter
            .with_clip_rect(clip)
            .vline(cell.right() - 0.5, cell.y_range(), (1.0, t.line));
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
        if r.drag_started() && !gr.dragged() {
            ui.data_mut(|d| d.insert_temp(drag_id, c.pos));
        }
        if r.drag_stopped()
            && let Some(from) = dragging
        {
            drop_from = Some(from);
        }
        r.context_menu(|ui| {
            if let Some(a) = menu(ui, layout, columns, c) {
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

fn menu(
    ui: &mut egui::Ui,
    layout: &ColumnLayout,
    columns: &Columns,
    c: &Col,
) -> Option<HeaderAction> {
    let mut action = None;
    ui.label(egui::RichText::new(columns.name(c.id)).strong());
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
    if action.is_some() {
        ui.close();
    }
    action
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
        }
        HeaderAction::Freeze(pos) => grid.layout.set_frozen(pos + 1),
        HeaderAction::Unfreeze => grid.layout.set_frozen(0),
        HeaderAction::Hide(id) => {
            grid.layout.set_hidden(id, true);
            grid.cursor = None;
        }
        HeaderAction::Show(id) => {
            grid.layout.set_hidden(id, false);
            grid.cursor = None;
        }
        HeaderAction::ShowAll => {
            grid.layout.show_all();
            grid.cursor = None;
        }
    }
}
