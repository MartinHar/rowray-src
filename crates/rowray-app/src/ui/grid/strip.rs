//! The strip under the toolbar (Split Desk), shown when it has something to say: the
//! filter conditions as chips, how the rows are filtered and sorted, broken rows (go to the
//! next), frozen and hidden columns, and Clear filter and sort at the right. Also the Go to
//! row field, drawn in the toolbar.

use eframe::egui;

use super::View;
use crate::grid::{GoTo, GridState, next_broken_row, parse_row_number};
use crate::theme;
use crate::ui::grid::filter;
use crate::ui::{format_count, kit};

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
    if !needed(grid, view) {
        return;
    }
    let t = theme::tokens(ui);
    let width_id = egui::Id::unique(("strip-right", view.file_id));
    let need = kit::stored_width(ui, width_id, 300.0);
    let r = egui::Frame::new()
        .fill(t.panel)
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut inline = true;
            // Wraps to more lines rather than run past the right edge (several
            // conditions, or a narrow window).
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                if view.calm && super::search::has_status(&grid.search) {
                    // Native Calm: what the toolbar's search is doing.
                    kit::icon(ui, kit::Icon::Search, t.muted);
                    super::search::status(ui, &mut grid.search, &t, view.counting);
                }
                let filtering = filter::chips(ui, grid, view);
                filter::strip_part(ui, grid, view, filtering);
                facts(ui, grid, view, &t);
                inline = kit::line_room(ui) >= need;
                if inline {
                    right(ui, grid, width_id);
                }
            });
            if !inline {
                ui.horizontal(|ui| right(ui, grid, width_id));
            }
        });
    let rect = r.response.rect;
    ui.painter()
        .hline(rect.x_range(), rect.bottom() - 0.5, (1.0, t.line));
}

/// Right side of the strip: Clear filter and sort.
fn right(ui: &mut egui::Ui, grid: &mut GridState, width_id: egui::Id) {
    let r = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let start = ui.cursor().right();
        if (grid.view.is_active() || grid.view.current().is_some())
            && kit::small_button(ui, None, filter::CLEAR_VIEW).clicked()
        {
            grid.view.clear_all();
        }
        start - ui.cursor().right()
    });
    kit::remember_width(ui, width_id, r.inner + 16.0);
}

/// The strip shows only when it has something to say: a filter (open or in force), a
/// sort, the view being built or failed, broken rows, or columns frozen, hidden or not
/// shown.
fn needed(grid: &GridState, view: &View<'_>) -> bool {
    let v = &grid.view;
    (view.calm && super::search::has_status(&grid.search))
        || v.bar_open
        || !v.applied().is_empty()
        || v.current().is_some()
        || v.is_active()
        || v.failed.is_some()
        || !matches!(v.status(), crate::grid::view::ViewStatus::Idle)
        || !view.index.broken().is_empty()
        || grid.columns().is_some_and(|c| c.not_shown() > 0)
        || grid.layout.frozen() > 0
        || !grid.layout.hidden().is_empty()
}

/// Broken rows (with Next), columns not shown, frozen and hidden columns.
fn facts(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>, t: &theme::Tokens) {
    let broken = view.index.broken().len() as u64;
    if broken > 0 {
        let what = if broken == 1 {
            "broken row"
        } else {
            "broken rows"
        };
        let more = if view.counting { " so far" } else { "" };
        whole(
            ui,
            egui::RichText::new(format!("{} {what}{more}", format_count(broken))).color(t.warn),
        );
        if kit::small_button(ui, None, NEXT_BROKEN)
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
        let what = if frozen == 1 { "column" } else { "columns" };
        whole(
            ui,
            egui::RichText::new(format!("{frozen} {what} frozen")).weak(),
        );
        if kit::small_button(ui, None, super::UNFREEZE).clicked() {
            grid.layout.set_frozen(0);
        }
    }
    let hidden = grid.layout.hidden().len();
    if hidden > 0 {
        whole(ui, egui::RichText::new(format!("{hidden} hidden")).weak());
        if kit::small_button(ui, None, SHOW_ALL_COLUMNS).clicked() {
            grid.layout.show_all();
            grid.cursor = None;
        }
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
pub(super) fn goto(ui: &mut egui::Ui, grid: &mut GridState, total: u64, counting: bool) {
    let Some(state) = &mut grid.goto else {
        let shortcut = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::G,
        ));
        if kit::button(ui, None, GOTO_LABEL, None, false)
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
    let mut close = kit::icon_button(ui, kit::Icon::Close, "Close go to row", true)
        .on_hover_text("Close")
        .clicked();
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

/// A short label kept on one line: in the wrapping strip it moves to the next line whole
/// rather than break between its words.
fn whole(ui: &mut egui::Ui, text: egui::RichText) {
    ui.add(egui::Label::new(text).wrap_mode(egui::TextWrapMode::Extend));
}
