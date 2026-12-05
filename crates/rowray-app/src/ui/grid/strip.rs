//! The strip above the grid: where the cursor is, broken rows (go to the next), frozen and
//! hidden columns, Go to row and the cell details toggle.

use eframe::egui;

use super::View;
use crate::grid::{GoTo, GridState, next_broken_row, parse_row_number};
use crate::theme;
use crate::ui::format_count;
use crate::ui::grid::filter;

/// Button that opens the Go to row field.
pub const GOTO_LABEL: &str = "Go to row…";
/// Label and hint of the Go to row field.
pub const GOTO_HINT: &str = "Row number";
/// Toggle of the cell detail pane.
pub const DETAILS_LABEL: &str = "Cell details";
/// Button that moves to the next broken row.
pub const NEXT_BROKEN: &str = "Next broken row";
/// Button that shows hidden columns.
pub const SHOW_ALL_COLUMNS: &str = "Show all";

pub(super) fn show(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    let t = theme::tokens(ui);
    let total = grid.row_total(view.index);
    let file_total = view.index.row_count();
    let width_id = egui::Id::unique(("strip-right", view.file_id));
    let need: f32 = ui.data(|d| d.get_temp(width_id)).unwrap_or(560.0);
    let mut inline = true;
    ui.horizontal(|ui| {
        let row = grid
            .cursor
            .map_or(grid.scroll.floor().max(0.0) as u64, |(r, _)| r);
        let of = if view.counting {
            format!("{}+ (counting…)", format_count(file_total))
        } else {
            format_count(file_total)
        };
        // The file's row number, also when the rows are sorted or filtered.
        let at = if total == 0 && grid.view.current().is_some() {
            "No rows pass the filter".to_owned()
        } else if total == 0 {
            "No rows".to_owned()
        } else {
            let file_row = grid.file_row(row.min(total - 1));
            format!("Row {} of {of}", format_count(file_row.saturating_add(1)))
        };
        ui.label(at);
        let broken = view.index.broken().len() as u64;
        if broken > 0 {
            ui.separator();
            let what = if broken == 1 {
                "broken row"
            } else {
                "broken rows"
            };
            let more = if view.counting { " so far" } else { "" };
            ui.label(
                egui::RichText::new(format!("{} {what}{more}", format_count(broken))).color(t.warn),
            );
            if ui
                .button(NEXT_BROKEN)
                .on_hover_text("Rows with too many or too few fields, or a quote never closed")
                .clicked()
                && let Some(r) = next_broken(grid, view)
            {
                grid.cursor = Some((r, grid.cursor.map_or(0, |(_, c)| c)));
                grid.scroll_to = Some(r);
            }
        }
        let not_shown = grid.columns().map_or(0, |c| c.not_shown());
        if not_shown > 0 {
            ui.separator();
            ui.label(
                egui::RichText::new(format!(
                    "{} more columns not shown (the grid shows the first {})",
                    format_count(not_shown),
                    format_count(crate::grid::MAX_COLUMNS as u64)
                ))
                .color(t.warn),
            );
        }
        let frozen = grid.layout.frozen();
        if frozen > 0 {
            ui.separator();
            let what = if frozen == 1 { "column" } else { "columns" };
            ui.weak(format!("{frozen} {what} frozen"));
            if ui.small_button(super::UNFREEZE).clicked() {
                grid.layout.set_frozen(0);
            }
        }
        let hidden = grid.layout.hidden().len();
        if hidden > 0 {
            ui.separator();
            ui.weak(format!("{hidden} hidden"));
            if ui.small_button(SHOW_ALL_COLUMNS).clicked() {
                grid.layout.show_all();
                grid.cursor = None;
            }
        }
        filter::strip_part(ui, grid, view);
        // The buttons stay on this line if they fit (width from the last frame), else
        // they go on a line of their own.
        inline = ui.available_width() >= need;
        if inline {
            right(ui, grid, view, file_total, width_id);
        }
    });
    if !inline {
        ui.horizontal(|ui| right(ui, grid, view, file_total, width_id));
    }
    ui.add_space(4.0);
}

/// The right side of the strip: view buttons, Go to row and Cell details. Remembers how
/// wide it was.
fn right(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>, total: u64, width_id: egui::Id) {
    let r = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let start = ui.cursor().right();
        ui.toggle_value(&mut grid.detail_open, DETAILS_LABEL)
            .on_hover_text("Full value of the selected cell (Space)");
        goto(ui, grid, total, view.counting);
        ui.separator();
        super::toolbar::view_buttons(ui, grid, view);
        start - ui.cursor().right()
    });
    let used = r.inner + 16.0;
    let old: Option<f32> = ui.data(|d| d.get_temp(width_id));
    if old.is_none_or(|w| (w - used).abs() > 1.0) {
        ui.data_mut(|d| d.insert_temp(width_id, used));
        ui.ctx().request_repaint();
    }
}

/// The next broken row after the cursor (wrapping), as a grid row.
fn next_broken(grid: &GridState, view: &View<'_>) -> Option<u64> {
    let after = grid.cursor.map(|(r, _)| r);
    match grid.view.current() {
        None => next_broken_row(view.index, after),
        Some(v) => {
            let b = v.broken_positions();
            let next = after.map_or(0, |r| b.partition_point(|&p| u64::from(p) <= r));
            b.get(next).or_else(|| b.first()).map(|&p| u64::from(p))
        }
    }
}

/// The Go to row button, or its field while open (Enter goes, Escape closes). Row numbers
/// are the file's (`total` data rows), also when the rows are sorted or filtered.
fn goto(ui: &mut egui::Ui, grid: &mut GridState, total: u64, counting: bool) {
    let Some(state) = &mut grid.goto else {
        let shortcut = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::G,
        ));
        if ui
            .button(GOTO_LABEL)
            .on_hover_text(format!("Go to a row by its number ({shortcut})"))
            .clicked()
        {
            grid.goto = Some(GoTo {
                focus: true,
                ..GoTo::default()
            });
        }
        return;
    };
    let t = theme::tokens(ui);
    let mut close = ui.small_button("×").on_hover_text("Close").clicked();
    // Right-to-left layout: the field first, its label to its left.
    let edit = ui.add(
        egui::TextEdit::singleline(&mut state.text)
            .hint_text(GOTO_HINT)
            // A fixed id: the field keeps focus when the strip wraps to two lines.
            .id_salt("goto-row")
            .desired_width(110.0),
    );
    let label = ui.label(GOTO_HINT);
    let edit = edit.labelled_by(label.id);
    if std::mem::take(&mut state.focus) {
        edit.request_focus();
    }
    if let Some(e) = &state.error {
        ui.label(egui::RichText::new(e).color(t.error));
    }
    let (enter, escape) = ui.input(|i| {
        (
            i.key_pressed(egui::Key::Enter),
            i.key_pressed(egui::Key::Escape),
        )
    });
    if edit.lost_focus() && escape {
        close = true;
    }
    if edit.lost_focus() && enter {
        match parse_row_number(&state.text, total) {
            Ok(r) => match grid.view.position_of(r) {
                Some(p) => {
                    grid.cursor = Some((p, grid.cursor.map_or(0, |(_, c)| c)));
                    grid.scroll_to = Some(p);
                    close = true;
                }
                None => {
                    state.error = Some(format!(
                        "Row {} doesn't pass the filter.",
                        format_count(r + 1)
                    ));
                    state.focus = true;
                }
            },
            Err(mut e) => {
                if counting {
                    e.push_str(" Still counting rows: more will be reachable soon.");
                }
                state.error = Some(e);
                state.focus = true;
            }
        }
    }
    if close {
        grid.goto = None;
    }
}
