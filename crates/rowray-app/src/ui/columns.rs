//! The columns panel (Split Desk, step 09b): every column of the shown file in display
//! order, with its type badge. Find by name; tick to show or hide; click a name to go to
//! the column; drag to reorder; right-click to pin (freeze) up to a column. The order is
//! the grid's: the file is never changed.

use eframe::egui::{self, Sense, vec2};

use crate::grid::GridState;
use crate::theme;
use crate::ui::{format_count, kit};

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
/// The hint under the list.
const HINT: &str = "Drag to reorder. Right-click to pin.";
/// Height of one row of the list.
const ROW: f32 = 26.0;

/// Panel state kept between frames (per file).
#[derive(Debug, Clone, Default)]
struct PanelState {
    find: String,
    /// Column id being dragged.
    dragging: Option<usize>,
}

/// `heading`: show the word "Columns" before the count (off where a section header
/// already says it, as in the Native Calm sidebar).
pub(super) fn draw(ui: &mut egui::Ui, grid: &mut GridState, file_id: u64, heading: bool) {
    let Some(columns) = grid.columns().cloned() else {
        return;
    };
    let t = theme::tokens(ui);
    let id = egui::Id::unique(("columns-panel", file_id));
    let mut st: PanelState = ui.data(|d| d.get_temp(id)).unwrap_or_default();

    let total = grid.layout.len();
    let shown = grid.layout.visible().len();
    ui.horizontal(|ui| {
        if heading {
            ui.label(
                crate::fonts::bold(COLUMNS_HEADING)
                    .size(11.5)
                    .color(t.muted),
            );
        }
        ui.label(
            egui::RichText::new(format!(
                "{} of {}",
                format_count(shown as u64),
                format_count(total as u64)
            ))
            .size(11.5)
            .color(t.muted),
        );
        if shown < total {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::small_button(ui, None, SHOW_ALL).clicked() {
                    grid.layout.show_all();
                    grid.cursor = None;
                    grid.selection.clear();
                }
            });
        }
    });
    ui.add_space(2.0);
    find_field(ui, &t, &mut st.find);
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
    // The cursor's column is highlighted, as in the grid.
    let current = grid
        .cursor
        .and_then(|(_, pos)| grid.layout.visible().get(pos).copied());
    let can_drag = needle.is_empty();
    let mut drop_at: Option<Option<usize>> = None;
    let mut change: Option<Change> = None;

    // Room for the hint under the list, measured: in a narrow sidebar it wraps, and a
    // guess made the content overflow (a scroll bar over the right edge, the hint cut).
    let hint = egui::RichText::new(HINT).size(11.5).color(t.muted);
    let hint_h = egui::WidgetText::from(hint.clone())
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Wrap),
            ui.available_width(),
            egui::TextStyle::Body,
        )
        .size()
        .y;
    let below = 6.0 + hint_h + 2.0 * ui.spacing().item_spacing.y;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height((ui.available_height() - below).floor().max(ROW))
        .show_rows(ui, ROW, order.len(), |ui, range| {
            for k in range {
                let c = order[k];
                let visible = !grid.layout.is_hidden(c);
                let (rect, row) = ui
                    .allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click_and_drag());
                let name = columns.name(c);
                row.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                if Some(c) == current {
                    ui.painter().rect_filled(rect, 4.0, t.selected);
                } else if st.dragging == Some(c) {
                    ui.painter().rect_filled(rect, 4.0, t.hover);
                } else {
                    let fill = super::hover::fill(ui, &row, egui::Color32::TRANSPARENT, t.hover);
                    ui.painter().rect_filled(rect, 4.0, fill);
                }
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink2(vec2(4.0, 0.0)))
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                child.spacing_mut().item_spacing.x = 7.0;
                let mut on = visible;
                let what = if visible { "Hide" } else { "Show" };
                if kit::check(&mut child, &mut on, &format!("{what} {name}"))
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
                // Kind and "pinned" first (right to left), so a long name is cut to the
                // room left instead of running under them.
                child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    kit::tag(ui, &t, grid.kind(c).badge());
                    if frozen_ids.contains(&c) {
                        ui.label(egui::RichText::new("pinned").small().color(t.accent));
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(egui::RichText::new(name).color(color)).truncate());
                    });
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

    ui.add_space(6.0);
    ui.label(hint);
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

/// The find field: a search icon and the text, in one bordered box.
fn find_field(ui: &mut egui::Ui, t: &theme::Tokens, find: &mut String) {
    egui::Frame::new()
        .fill(t.bg)
        .stroke(egui::Stroke::new(1.0, t.line))
        .corner_radius(theme::ROUNDING)
        .inner_margin(egui::Margin::symmetric(8, 0))
        .show(ui, |ui| {
            ui.set_height(kit::CONTROL_H - 2.0);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                kit::icon(ui, kit::Icon::Search, t.muted);
                let find = ui.add(
                    egui::TextEdit::singleline(find)
                        .frame(egui::Frame::NONE)
                        .align(egui::Align2::LEFT_CENTER)
                        .min_size(vec2(0.0, kit::CONTROL_H - 2.0))
                        .hint_text(FIND_COLUMN)
                        .desired_width(f32::INFINITY),
                );
                find.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::TextInput, true, FIND_COLUMN)
                });
            });
        });
}
