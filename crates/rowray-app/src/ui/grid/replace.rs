//! The find & replace window (step 21, ⌘⌥F on macOS, Ctrl+H elsewhere). The find text and
//! options are the grid search's, so the grid shows the matches and Find next steps
//! through them. Replace changes the cursor's cell and goes on; Replace all plans every
//! change on a worker, shows how many and the first ones, then applies them as one step.

use std::sync::Arc;

use eframe::egui::{self, RichText};
use rowray_core::SearchMode;
use rowray_core::edit::CellSet;
use rowray_core::{FieldParser, Record};

use super::View;
use super::search::{cursor_cell, jump};
use crate::grid::GridState;
use crate::grid::bulk::{self, Polled};
use crate::grid::edit::Change;
use crate::theme;
use crate::ui::{dialog, format_count, kit};

/// Window title and buttons.
pub const TITLE: &str = "Find and replace";
pub const FIND_LABEL: &str = "Find";
pub const WITH_LABEL: &str = "Replace with";
pub const FIND_NEXT: &str = "Find next";
pub const REPLACE: &str = "Replace";
pub const REPLACE_ALL: &str = "Replace all…";
pub const APPLY_ALL: &str = "Replace all";
pub const STOP: &str = "Stop";
pub const CANCEL: &str = "Cancel";

const WIDTH: f32 = 460.0;

/// The shortcut that opens the window.
pub(super) fn shortcut() -> egui::KeyboardShortcut {
    if cfg!(target_os = "macos") {
        // ⌘H hides the app on macOS.
        egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND | egui::Modifiers::ALT,
            egui::Key::F,
        )
    } else {
        egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::H)
    }
}

/// Opens the window with the keyboard in the Find field.
pub(super) fn open(grid: &mut GridState) {
    grid.edit.replace.open = true;
    grid.edit.replace.focus = true;
}

/// Draws the window, if open.
pub(super) fn window(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>) {
    poll_plan(ctx, grid);
    if !grid.edit.replace.open {
        return;
    }
    let mut close = false;
    let area = ctx.content_rect();
    let t = theme::tokens_ctx(ctx);
    let frame = egui::Frame::new()
        .fill(t.bg)
        .stroke(egui::Stroke::new(1.0, t.line))
        .corner_radius(12)
        .shadow(ctx.global_style().visuals.popup_shadow)
        .inner_margin(dialog::MARGIN);
    egui::Window::new(TITLE)
        .id(egui::Id::unique(("replace-window", view.file_id)))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .frame(frame)
        .default_width(WIDTH)
        .default_pos(egui::pos2(
            (area.right() - WIDTH - 60.0).max(area.left() + 20.0),
            area.top() + 90.0,
        ))
        .show(ctx, |ui| body(ui, grid, view, &mut close));
    if close {
        let r = &mut grid.edit.replace;
        r.open = false;
        r.plan = None;
        if let Some(job) = r.job.take() {
            job.cancel.cancel();
        }
    }
}

fn body(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>, close: &mut bool) {
    let t = theme::tokens(ui);
    dialog::header(ui, Some(kit::Icon::Search), TITLE, close);
    let before = {
        let s = &grid.search;
        (s.text.clone(), s.mode, s.match_case, s.whole_word, s.column)
    };
    egui::Grid::new("replace-fields")
        .num_columns(2)
        .spacing([10.0, 8.0])
        .show(ui, |ui| {
            ui.label(FIND_LABEL);
            let find = ui.add(
                egui::TextEdit::singleline(&mut grid.search.text)
                    .desired_width(320.0)
                    .hint_text("Text, or a pattern with Regex"),
            );
            if std::mem::take(&mut grid.edit.replace.focus) {
                find.request_focus();
            }
            ui.end_row();
            ui.label(WITH_LABEL);
            ui.add(
                egui::TextEdit::singleline(&mut grid.edit.replace.with)
                    .desired_width(320.0)
                    .hint_text("New text ($1 for a group with Regex)"),
            );
            ui.end_row();
        });
    ui.horizontal(|ui| {
        let s = &mut grid.search;
        ui.checkbox(&mut s.match_case, "Match case");
        ui.checkbox(&mut s.whole_word, "Whole word");
        let mut regex = s.mode == SearchMode::Regex;
        if ui.checkbox(&mut regex, "Regex").changed() {
            s.mode = if regex {
                SearchMode::Regex
            } else {
                SearchMode::Plain
            };
        }
        let column = grid
            .cursor
            .and_then(|(_, c)| grid.layout.visible().get(c).copied());
        let mut this = s.column.is_some();
        if ui
            .add_enabled(
                column.is_some() || this,
                egui::Checkbox::new(&mut this, "This column only"),
            )
            .changed()
        {
            s.column = if this { column } else { None };
        }
    });
    let now = {
        let s = &grid.search;
        (s.text.clone(), s.mode, s.match_case, s.whole_word, s.column)
    };
    if now != before {
        grid.edit.replace.plan = None;
        if !grid.search.text.is_empty() {
            grid.search.request(ui.ctx(), view.shared);
        }
    }
    ui.add_space(6.0);
    super::search::status(ui, &mut grid.search, &t, view.counting);
    if let Some(e) = &grid.edit.replace.error {
        ui.label(RichText::new(e).color(t.error));
    }
    ui.add_space(6.0);
    if let Some(job) = &grid.edit.replace.job {
        let mut stop = false;
        ui.horizontal(|ui| {
            let pct = (job.progress.fraction() * 100.0).floor();
            ui.label(format!("Looking for cells to change… {pct:.0} %"));
            stop = kit::small_button(ui, None, STOP).clicked();
        });
        if stop {
            job.cancel.cancel();
        }
        return;
    }
    if grid.edit.replace.plan.is_some() {
        plan_view(ui, grid, view, &t);
        return;
    }
    let ready = grid.search.results().is_some() && !grid.search.text.is_empty();
    dialog::footer(ui, "", |ui| {
        if ui
            .add_enabled(ready, egui::Button::new(REPLACE_ALL))
            .clicked()
        {
            start_plan(ui.ctx(), grid, view);
        }
        if ui.add_enabled(ready, egui::Button::new(REPLACE)).clicked() {
            replace_one(grid, view);
            find_next(grid);
        }
        if ui
            .add_enabled(ready, egui::Button::new(FIND_NEXT))
            .clicked()
        {
            find_next(grid);
        }
    });
}

fn find_next(grid: &mut GridState) {
    let Some(columns) = grid.columns().cloned() else {
        return;
    };
    let from = cursor_cell(grid);
    if let Some((hit, wrapped)) = grid.search.step(from, true) {
        jump(grid, &columns, hit, wrapped.then_some(true));
    }
}

/// Replaces in the cursor's cell, if it matches.
fn replace_one(grid: &mut GridState, view: &View<'_>) {
    let (Some(cell), Some(results)) = (cursor_cell(grid), grid.search.results()) else {
        return;
    };
    let matcher = Arc::clone(&results.matcher);
    let expand = results.query.mode == SearchMode::Regex;
    let row = grid.file_row(cell.row);
    let rows = grid.edit.rows(view.source, view.index);
    let (mut parser, mut record) = (FieldParser::new(rows.delimiter()), Record::default());
    rows.read(row, &mut parser, &mut record);
    let Some(value) = record.get(cell.field) else {
        return;
    };
    if matcher.column().is_some_and(|c| c != cell.field) {
        return;
    }
    let with = grid.edit.replace.with.clone();
    if let Some(new) = matcher.replace(value, with.as_bytes(), expand)
        && grid
            .edit
            .set_cells(view.source, view.index, [(row, cell.field, new)])
    {
        grid.share_edits();
    }
}

fn start_plan(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>) {
    let (Some(shared), Some(results)) = (view.shared, grid.search.results()) else {
        return;
    };
    let matcher = Arc::clone(&results.matcher);
    let expand = results.query.mode == SearchMode::Regex;
    let with = grid.edit.replace.with.clone().into_bytes();
    let snap = grid.edit.snap();
    let rows = grid.view.current().cloned();
    let r = &mut grid.edit.replace;
    r.error = None;
    r.job = Some(bulk::plan(ctx, shared, snap, rows, matcher, with, expand));
}

fn poll_plan(ctx: &egui::Context, grid: &mut GridState) {
    let Some(job) = &grid.edit.replace.job else {
        return;
    };
    let version = job.version;
    let polled = job.poll(ctx);
    let r = &mut grid.edit.replace;
    match polled {
        Polled::Running => {}
        Polled::Stopped => {
            r.job = None;
            r.error = Some("Stopped. Nothing was changed.".into());
        }
        Polled::Failed(e) => {
            r.job = None;
            r.error = Some(e);
        }
        Polled::Done(plan) => {
            r.job = None;
            if plan.cells.is_empty() {
                r.error = Some("No cell would change.".into());
            } else {
                r.plan = Some((plan, version));
            }
        }
    }
}

/// "N cells in M rows will change", the first changes, and Replace all / Cancel.
fn plan_view(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>, t: &theme::Tokens) {
    let Some((plan, version)) = &grid.edit.replace.plan else {
        return;
    };
    let cells = plan.cells.len() as u64;
    ui.label(
        RichText::new(format!(
            "{} cell{} in {} row{} will change.",
            format_count(cells),
            if cells == 1 { "" } else { "s" },
            format_count(plan.rows),
            if plan.rows == 1 { "" } else { "s" },
        ))
        .strong(),
    );
    let columns = grid.columns().cloned();
    let name = |f: usize| {
        columns
            .as_ref()
            .map(|c| c.name(f).to_owned())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("column {}", f + 1))
    };
    let short = |v: &[u8]| crate::grid::cell::grid_text(v, 30).text;
    egui::ScrollArea::vertical()
        .max_height(220.0)
        .show(ui, |ui| {
            egui::Grid::new("replace-preview")
                .num_columns(5)
                .spacing([12.0, 4.0])
                .striped(true)
                .show(ui, |ui| {
                    for c in plan.preview() {
                        ui.label(
                            RichText::new(format!("Row {}", format_count(c.row + 1)))
                                .color(t.muted),
                        );
                        ui.label(name(c.field));
                        ui.label(short(&c.before));
                        // The proportional font has no arrow; the monospace one has.
                        ui.label(RichText::new("→").monospace().color(t.muted));
                        ui.label(short(&c.after));
                        ui.end_row();
                    }
                });
        });
    if cells as usize > plan.preview().len() {
        dialog::note(
            ui,
            &format!("The first {} are shown.", plan.preview().len()),
        );
    }
    let stale = *version != grid.edit.version();
    if stale {
        ui.label(RichText::new("The file changed since: look again.").color(t.warn));
    }
    let (mut apply, mut cancel) = (false, false);
    dialog::footer(ui, "", |ui| {
        apply = ui
            .add_enabled(!stale, egui::Button::new(APPLY_ALL))
            .clicked();
        cancel = kit::button(ui, None, CANCEL, None, false).clicked();
    });
    if cancel || stale && apply {
        grid.edit.replace.plan = None;
        return;
    }
    if apply
        && let Some((plan, _)) = grid.edit.replace.plan.take()
        && let Some(shared) = view.shared
    {
        let cells: Vec<CellSet> = plan
            .cells
            .into_iter()
            .map(|c| (c.row, c.field, c.after))
            .collect();
        let change = Change {
            insert: None,
            cells,
        };
        bulk::apply(ui.ctx(), grid, shared, change, "Replacing");
    }
}
