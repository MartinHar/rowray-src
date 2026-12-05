//! The columns panel (Split Desk, step 09b): every column of the shown file in display
//! order, with its type badge. Find by name; tick to show or hide; click a name to go to
//! the column; drag to reorder; right-click to pin (freeze) up to a column. The order is
//! the grid's: the file is never changed.

use eframe::egui::{self, Sense, vec2};

use crate::grid::GridState;
use crate::theme;
use crate::ui::format_count;

/// Heading of the panel.
pub const COLUMNS_HEADING: &str = "Columns";
/// Hint of the find field.
pub const FIND_COLUMN: &str = "Find column";
/// Menu item: pin the columns up to this one.
pub const PIN_HERE: &str = "Pin up to here";
/// Menu item: unpin.
pub const UNPIN: &str = "Unpin columns";
/// Button that shows every column.
pub const SHOW_ALL: &str = "Show all";
/// Height of one row of the list.
const ROW: f32 = 24.0;

/// Panel state kept between frames (per file).
#[derive(Debug, Clone, Default)]
struct PanelState {
    find: String,
    /// Column id being dragged.
    dragging: Option<usize>,
}

pub(super) fn draw(ui: &mut egui::Ui, grid: &mut GridState, file_id: u64) {
    let Some(columns) = grid.columns().cloned() else {
        return;
    };
    let t = theme::tokens(ui);
    let id = egui::Id::unique(("columns-panel", file_id));
    let mut st: PanelState = ui.data(|d| d.get_temp(id)).unwrap_or_default();

    let total = grid.layout.len();
    let shown = grid.layout.visible().len();
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(COLUMNS_HEADING).strong());
        ui.label(
            egui::RichText::new(format!(
                "{} of {}",
                format_count(shown as u64),
                format_count(total as u64)
            ))
            .color(t.muted),
        );
        if shown < total {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(SHOW_ALL).clicked() {
                    grid.layout.show_all();
                    grid.cursor = None;
                    grid.selection.clear();
                }
            });
        }
    });
    ui.add_space(4.0);
    let find = ui.add(
        egui::TextEdit::singleline(&mut st.find)
            .hint_text(FIND_COLUMN)
            .desired_width(f32::INFINITY),
    );
    find.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, FIND_COLUMN));
    ui.add_space(4.0);

    let needle = st.find.to_lowercase();
    let order: Vec<usize> = grid
        .layout
        .order()
        .iter()
        .copied()
        .filter(|&c| needle.is_empty() || columns.name(c).to_lowercase().contains(&needle))
        .collect();
    if order.is_empty() {
        ui.label(egui::RichText::new("No column has that name.").color(t.muted));
    }
    let frozen_ids: Vec<usize> = grid.layout.visible()[..grid.layout.frozen()].to_vec();
    let can_drag = needle.is_empty();
    let mut drop_at: Option<Option<usize>> = None;
    let mut change: Option<Change> = None;

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, ROW, order.len(), |ui, range| {
            for k in range {
                let c = order[k];
                let visible = !grid.layout.is_hidden(c);
                let (rect, row) = ui
                    .allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click_and_drag());
                let name = columns.name(c);
                row.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                if row.hovered() || st.dragging == Some(c) {
                    ui.painter().rect_filled(rect, 4.0, t.hover);
                }
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink2(vec2(4.0, 0.0)))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                let mut on = visible;
                if child
                    .checkbox(&mut on, "")
                    .on_hover_text(if visible {
                        "Hide this column"
                    } else {
                        "Show this column"
                    })
                    .changed()
                {
                    change = Some(Change::Hidden(c, !on));
                }
                let color = if visible { t.text } else { t.muted };
                child.add(egui::Label::new(egui::RichText::new(name).color(color)).truncate());
                child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    badge(ui, &t, grid.kind(c).badge());
                    if frozen_ids.contains(&c) {
                        ui.label(egui::RichText::new("pinned").small().color(t.accent));
                    }
                });
                let tip = format!("{name}: {}", grid.kind(c).describe());
                let row = row.on_hover_text(tip);
                if row.clicked() && visible {
                    change = Some(Change::Jump(c));
                }
                if can_drag && row.drag_started() {
                    st.dragging = Some(c);
                }
                if let Some(d) = st.dragging
                    && d != c
                    && let Some(p) = ui.ctx().pointer_interact_pos()
                    && rect.contains(p)
                {
                    // Upper half: before this column; lower half: after it.
                    let before = if p.y < rect.center().y {
                        Some(c)
                    } else {
                        order.get(k + 1).copied()
                    };
                    let y = if p.y < rect.center().y {
                        rect.top()
                    } else {
                        rect.bottom()
                    };
                    ui.painter().hline(rect.x_range(), y, (2.0, t.accent));
                    if !ui.input(|i| i.pointer.primary_down()) {
                        drop_at = Some(before);
                    }
                }
                row.context_menu(|ui| {
                    if let Some(pos) = grid.layout.position(c)
                        && pos + 1 < grid.layout.visible().len()
                        && ui.button(PIN_HERE).clicked()
                    {
                        change = Some(Change::Pin(pos + 1));
                        ui.close();
                    }
                    if grid.layout.frozen() > 0 && ui.button(UNPIN).clicked() {
                        change = Some(Change::Pin(0));
                        ui.close();
                    }
                });
            }
        });

    if let (Some(d), Some(before)) = (st.dragging, drop_at) {
        change = Some(Change::Move(d, before));
    }
    if !ui.input(|i| i.pointer.primary_down()) {
        st.dragging = None;
    }
    ui.data_mut(|d| d.insert_temp(id, st));
    if let Some(change) = change {
        apply(grid, change);
    }
}

/// What the user did in the panel.
#[derive(Debug, Clone, Copy)]
enum Change {
    Hidden(usize, bool),
    Jump(usize),
    Pin(usize),
    Move(usize, Option<usize>),
}

fn apply(grid: &mut GridState, change: Change) {
    match change {
        Change::Hidden(c, hidden) => {
            grid.layout.set_hidden(c, hidden);
            grid.cursor = None;
            grid.selection.clear();
        }
        Change::Jump(c) => {
            if let Some(pos) = grid.layout.position(c) {
                // The cursor moves to the column if there is one; the grid scrolls to it.
                if let Some((row, _)) = grid.cursor {
                    grid.cursor = Some((row, pos));
                }
                grid.scroll_to_col = Some(pos);
            }
        }
        Change::Pin(n) => grid.layout.set_frozen(n),
        Change::Move(c, before) => {
            grid.layout.move_before(c, before);
            grid.cursor = None;
            grid.selection.clear();
        }
    }
}

/// A small grey type label (`ID`, `123`, `Aa`…).
pub(super) fn badge(ui: &mut egui::Ui, t: &theme::Tokens, text: &str) {
    egui::Frame::new()
        .fill(t.hover)
        .corner_radius(3)
        .inner_margin(egui::Margin::symmetric(4, 0))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(10.5).color(t.muted));
        });
}
