//! The filter bar (step 09): conditions on columns (column, test, value, Remove), all or
//! any of them, Match case, Apply, and one button that clears the filter and the sort.
//! Also the one-line summary of the view for the strip ("Showing 231 503 of 5 111 750
//! rows · sorted by amount ↓") with progress and Stop while it is built.

use eframe::egui;
use rowray_core::view::{Combine, FilterOp, SortAs};

use super::View;
use crate::grid::view::ViewStatus;
use crate::grid::{Columns, GridState};
use crate::theme;
use crate::ui::format_count;

/// Toggle of the filter bar.
pub const FILTER_LABEL: &str = "Filter";
/// Button that adds a condition.
pub const ADD_CONDITION: &str = "Add condition";
/// Button that removes a condition.
pub const REMOVE_CONDITION: &str = "Remove";
/// Button that puts the edited filter in force.
pub const APPLY_FILTER: &str = "Apply filter";
/// Button that clears the filter and the sort.
pub const CLEAR_VIEW: &str = "Clear filter and sort";
/// Button that stops building the view.
pub const STOP_VIEW: &str = "Stop sorting";
/// Choice: every condition must hold.
pub const MATCH_ALL: &str = "all";
/// Choice: one condition is enough.
pub const MATCH_ANY: &str = "any";

/// Arrow shown after a sorted column's name (monospace font only: the proportional font
/// has no arrows).
pub(super) fn arrow(descending: bool) -> &'static str {
    if descending { "↓" } else { "↑" }
}

/// "Showing N of M rows · sorted by a (A to Z), then b (largest first)", or `None` without a
/// filter or sort.
pub fn view_summary(grid: &GridState, columns: &Columns, total: u64) -> Option<String> {
    let v = grid.view.current()?;
    let mut parts = Vec::new();
    if v.is_filtered() {
        parts.push(format!(
            "Showing {} of {} rows",
            format_count(v.len()),
            format_count(total)
        ));
    }
    if v.is_sorted() {
        let keys: Vec<String> = grid
            .view
            .sort()
            .iter()
            .zip(&v.sort)
            .map(|(k, info)| {
                format!(
                    "{} ({})",
                    columns.name(k.column),
                    direction(info.kind, k.descending)
                )
            })
            .collect();
        parts.push(format!("sorted by {}", keys.join(", then ")));
    }
    Some(parts.join(" · "))
}

/// The sort keys in force in words: (column id, "amount (largest first)").
pub(super) fn sort_words(grid: &GridState) -> Vec<(usize, String)> {
    let Some(columns) = grid.columns() else {
        return Vec::new();
    };
    let infos = grid.view.current().map(|v| &v.sort);
    grid.view
        .sort()
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let kind = infos
                .and_then(|s| s.get(i))
                .map_or(k.sort_as, |info| info.kind);
            (
                k.column,
                format!(
                    "{} ({})",
                    columns.name(k.column),
                    direction(kind, k.descending)
                ),
            )
        })
        .collect()
}

fn direction(kind: SortAs, descending: bool) -> &'static str {
    match (kind, descending) {
        (SortAs::Number, false) => "smallest first",
        (SortAs::Number, true) => "largest first",
        (SortAs::Date, false) => "oldest first",
        (SortAs::Date, true) => "newest first",
        (_, false) => "A to Z",
        (_, true) => "Z to A",
    }
}

fn kind_word(kind: SortAs) -> &'static str {
    match kind {
        SortAs::Number => "numbers",
        SortAs::Date => "dates",
        SortAs::Text | SortAs::Auto => "text",
    }
}

/// Notes about cells the view couldn't treat as asked (never left out silently).
fn notes(grid: &GridState, columns: &Columns) -> Vec<String> {
    let Some(v) = grid.view.current() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let c = v.filter_counts;
    if c.not_numbers > 0 {
        out.push(format!(
            "{} cells in number conditions aren't numbers, so those conditions don't hold for them.",
            format_count(c.not_numbers)
        ));
    }
    if c.missing > 0 {
        out.push(format!(
            "{} fields tested are missing in broken rows, so only \"is empty\" holds for them.",
            format_count(c.missing)
        ));
    }
    for info in &v.sort {
        let name = columns.name(info.column);
        if info.others > 0 {
            out.push(format!(
                "{} cells in \"{name}\" aren't {}: they come after them, sorted as text.",
                format_count(info.others),
                kind_word(info.kind)
            ));
        }
        if info.empty > 0 {
            out.push(format!(
                "{} cells in \"{name}\" are empty or missing: they come last.",
                format_count(info.empty)
            ));
        }
    }
    out
}

/// Progress and Stop while the view is built; the summary and Clear once it is.
pub(super) fn strip_part(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    let t = theme::tokens(ui);
    match grid.view.status() {
        ViewStatus::Running(f) => {
            ui.separator();
            ui.add(
                egui::ProgressBar::new(f)
                    .desired_width(120.0)
                    .text("Sorting and filtering…"),
            );
            if ui.small_button(STOP_VIEW).clicked() {
                grid.view.stop();
            }
        }
        ViewStatus::Stopped => {
            ui.separator();
            ui.label(
                egui::RichText::new("Stopped: the rows shown are the previous ones.").color(t.warn),
            );
        }
        ViewStatus::Idle => {}
    }
    if let Some(e) = &grid.view.failed {
        ui.separator();
        ui.label(egui::RichText::new(e).color(t.error));
    }
    let columns = grid.columns().cloned();
    let summary = columns
        .as_ref()
        .and_then(|c| view_summary(grid, c, view.index.row_count()));
    if let Some(s) = summary {
        ui.separator();
        ui.label(egui::RichText::new(s).color(t.accent));
    }
    if (grid.view.is_active() || grid.view.current().is_some())
        && ui.small_button(CLEAR_VIEW).clicked()
    {
        grid.view.clear_all();
    }
}

/// Notes about the view (always shown while there is one), then the filter bar if open.
pub(super) fn bar(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    let Some(columns) = grid.columns().cloned() else {
        return;
    };
    let t = theme::tokens(ui);
    for note in notes(grid, &columns) {
        ui.label(egui::RichText::new(note).color(t.muted).small());
    }
    if !grid.view.bar_open {
        return;
    }
    let ready = view.shared.is_some();
    let mut apply = false;
    let mut remove = None;
    let error = grid.view.error.clone();
    egui::Frame::new()
        .fill(t.panel)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .corner_radius(4.0)
        .show(ui, |ui| {
            let v = &mut grid.view;
            ui.horizontal(|ui| {
                ui.label("Show rows where");
                egui::ComboBox::from_id_salt(("filter-combine", view.file_id))
                    .width(50.0)
                    .selected_text(match v.draft.combine {
                        Combine::All => MATCH_ALL,
                        Combine::Any => MATCH_ANY,
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut v.draft.combine, Combine::All, MATCH_ALL);
                        ui.selectable_value(&mut v.draft.combine, Combine::Any, MATCH_ANY);
                    })
                    .response
                    .on_hover_text("Rows must pass all conditions, or any one of them");
                ui.label("of these hold");
                ui.separator();
                ui.checkbox(&mut v.draft.match_case, "Match case")
                    .on_hover_text("Upper and lower case differ in text conditions");
            });
            for (k, c) in v.draft.conditions.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt(("filter-col", view.file_id, k))
                        .width(160.0)
                        .selected_text(column_label(&columns, c.column))
                        .show_ui(ui, |ui| {
                            for id in 0..columns.len() {
                                ui.selectable_value(&mut c.column, id, column_label(&columns, id));
                            }
                        })
                        .response
                        .on_hover_text("Column the condition tests");
                    egui::ComboBox::from_id_salt(("filter-op", view.file_id, k))
                        .width(130.0)
                        .selected_text(c.op.label())
                        .show_ui(ui, |ui| {
                            for op in FilterOp::ALL {
                                ui.selectable_value(&mut c.op, op, op.label());
                            }
                        })
                        .response
                        .on_hover_text("What the condition tests");
                    let mut edits = Vec::new();
                    if c.op.values() >= 1 {
                        let hint = if c.op.is_number() { "number" } else { "text" };
                        edits.push(
                            ui.add(
                                egui::TextEdit::singleline(&mut c.value)
                                    .hint_text(hint)
                                    .desired_width(180.0),
                            ),
                        );
                    }
                    if c.op.values() == 2 {
                        ui.label("and");
                        edits.push(
                            ui.add(
                                egui::TextEdit::singleline(&mut c.value2)
                                    .hint_text("number")
                                    .desired_width(120.0),
                            ),
                        );
                    }
                    if v.focus_value == Some(k) {
                        if let Some(e) = edits.first() {
                            e.request_focus();
                        }
                        v.focus_value = None;
                    }
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if edits.iter().any(|e| e.lost_focus()) && enter {
                        apply = true;
                    }
                    if ui.small_button(REMOVE_CONDITION).clicked() {
                        remove = Some(k);
                    }
                });
                if let Some(e) = error.as_ref().filter(|e| e.condition == k) {
                    ui.label(egui::RichText::new(&e.message).color(t.error));
                }
            }
            ui.horizontal(|ui| {
                if ui.button(ADD_CONDITION).clicked() {
                    let column = v.draft.conditions.last().map_or(0, |c| c.column);
                    v.add_condition(column);
                }
                let changed = v.draft != *v.applied();
                let b = ui
                    .add_enabled(ready && changed, egui::Button::new(APPLY_FILTER))
                    .on_hover_text("Show only the rows that pass (Enter in a value)");
                let b = if ready {
                    b
                } else {
                    b.on_disabled_hover_text("Available once every row is counted")
                };
                if b.clicked() {
                    apply = true;
                }
                if ui.button("Close").clicked() {
                    v.bar_open = false;
                }
            });
        });
    if let Some(k) = remove {
        grid.view.draft.conditions.remove(k);
        if grid.view.draft.conditions.is_empty() {
            // Nothing left to filter by: take the filter off at once.
            apply = true;
        }
    }
    if apply && ready {
        grid.view.apply_filter();
    }
    ui.add_space(4.0);
}

fn column_label(columns: &Columns, id: usize) -> String {
    match columns.name(id) {
        "" => format!("Column {}", id + 1),
        n => crate::grid::cell::grid_text(n.as_bytes(), 40).text,
    }
}
