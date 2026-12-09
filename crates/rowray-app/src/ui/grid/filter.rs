//! The filter (step 09; chips on the strip since 09b): conditions on columns (column,
//! test, value, remove), all or any of them, Match case, Apply, and one button that clears
//! the filter and the sort.
//! Also the one-line summary of the view for the strip ("Showing 231 503 of 5 111 750
//! rows · sorted by amount ↓") with progress and Stop while it is built.

use eframe::egui;
use rowray_core::view::{Combine, FilterOp, SortAs};

use super::View;
use crate::grid::view::ViewStatus;
use crate::grid::{Columns, GridState};
use crate::theme;
use crate::ui::format_count;
use crate::ui::kit;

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

/// Progress and Stop while the view is built; the summary once it is ("Showing 231 503 of
/// 5 111 750 rows · sorted by amount (largest first)"). `after_chips`: a dot first.
pub(super) fn strip_part(
    ui: &mut egui::Ui,
    grid: &mut GridState,
    view: &View<'_>,
    after_chips: bool,
) {
    let t = theme::tokens(ui);
    match grid.view.status() {
        ViewStatus::Running(f) => {
            ui.add(
                egui::ProgressBar::new(f)
                    .desired_width(120.0)
                    .text("Sorting and filtering…"),
            );
            if kit::small_button(ui, None, STOP_VIEW).clicked() {
                grid.view.stop();
            }
        }
        ViewStatus::Stopped => {
            ui.label(
                egui::RichText::new("Stopped: the rows shown are the previous ones.").color(t.warn),
            );
        }
        ViewStatus::Idle => {}
    }
    if let Some(e) = &grid.view.failed {
        ui.label(egui::RichText::new(e).color(t.error));
    }
    let columns = grid.columns().cloned();
    let summary = columns
        .as_ref()
        .and_then(|c| view_summary(grid, c, view.index.row_count()));
    if let Some(s) = summary {
        if after_chips {
            ui.weak("·");
        }
        ui.add(egui::Label::new(egui::RichText::new(s).color(t.text)).extend());
    }
}

/// Notes about cells the view couldn't treat as asked, under the strip.
pub(super) fn note_lines(ui: &mut egui::Ui, grid: &GridState) {
    let Some(columns) = grid.columns().cloned() else {
        return;
    };
    let lines = notes(grid, &columns);
    if lines.is_empty() {
        return;
    }
    let t = theme::tokens(ui);
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(12, 4))
        .show(ui, |ui| {
            for note in lines {
                ui.label(egui::RichText::new(note).color(t.muted).small());
            }
        });
}

/// The filter, on the strip: a filter icon, each condition as a chip (column, test, value,
/// remove), Add condition, all / any and Match case, Apply while edited. Shown while the
/// filter is open or in force; returns whether it was.
pub(super) fn chips(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) -> bool {
    let Some(columns) = grid.columns().cloned() else {
        return false;
    };
    let v = &mut grid.view;
    if !v.bar_open && v.applied().is_empty() {
        return false;
    }
    let t = theme::tokens(ui);
    let ready = view.shared.is_some();
    let mut apply = false;
    let mut remove = None;
    let error = v.error.clone();
    kit::icon(ui, kit::Icon::Filter, t.muted);
    let mut clear_rows = false;
    if let Some(set) = &v.applied().only {
        clear_rows = rows_chip(ui, &t, &set.label, set.rows().len() as u64);
    }
    if clear_rows {
        v.clear_rows();
    }
    for (k, c) in v.draft.conditions.iter_mut().enumerate() {
        let focus = v.focus_value == Some(k);
        // A chip isn't cut in two: it starts a new line when it doesn't fit (its width is
        // the one it had the frame before).
        let width_id = egui::Id::unique(("filter-chip", view.file_id, k));
        if kit::line_room(ui) < kit::stored_width(ui, width_id, 0.0) {
            ui.end_row();
        }
        let out = condition_chip(ui, &t, &columns, c, (view.file_id, k), focus);
        kit::remember_width(ui, width_id, out.width);
        if focus {
            v.focus_value = None;
        }
        apply |= out.enter;
        if out.remove {
            remove = Some(k);
        }
        if let Some(e) = error.as_ref().filter(|e| e.condition == k) {
            ui.label(egui::RichText::new(&e.message).color(t.error));
        }
    }
    let add = ui
        .add(egui::Button::new(format!("+ {ADD_CONDITION}")).frame(false))
        .on_hover_text("Add a condition");
    // Its name without the "+".
    add.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, ADD_CONDITION));
    if add.clicked() {
        let column = v.draft.conditions.last().map_or(0, |c| c.column);
        v.add_condition(column);
    }
    if v.draft.conditions.len() > 1 {
        // Whole, on one line: a label in a wrapping row would break between the words.
        ui.add(
            egui::Label::new(egui::RichText::new("rows pass").weak())
                .wrap_mode(egui::TextWrapMode::Extend),
        );
        egui::ComboBox::from_id_salt(("filter-combine", view.file_id))
            .width(44.0)
            .icon(kit::combo_icon)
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
    }
    kit::toggle(
        ui,
        &mut v.draft.match_case,
        "Aa",
        "Match case in conditions",
    )
    .on_hover_text("Match case: upper and lower case differ in text conditions");
    let changed = v.draft != *v.applied();
    if changed {
        // In its own scope (to grey it out) it can't wrap by itself: break the line first.
        if kit::line_room(ui) < text_w(ui, APPLY_FILTER) + 16.0 {
            ui.end_row();
        }
        let b = ui
            .add_enabled_ui(ready, |ui| kit::small_button(ui, None, APPLY_FILTER))
            .inner
            .on_hover_text("Show only the rows that pass (Enter in a value)");
        let b = if ready {
            b
        } else {
            b.on_disabled_hover_text("Available once every row is counted")
        };
        apply |= b.clicked();
    }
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
    true
}

/// Accessible name of the × that takes a finding's rows out of the filter.
pub const REMOVE_ROWS: &str = "Show every row again";

/// The rows of a Health finding as one chip: `[Health: … | ×]`; `true` when × is clicked.
fn rows_chip(ui: &mut egui::Ui, t: &theme::Tokens, label: &str, rows: u64) -> bool {
    let mut remove = false;
    egui::Frame::new()
        .fill(t.selected)
        .stroke(egui::Stroke::new(1.0, t.accent))
        .corner_radius(theme::ROUNDING)
        .inner_margin(egui::Margin::symmetric(8, 0))
        .show(ui, |ui| {
            ui.set_height(kit::CONTROL_H - 2.0);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let short: String = label.chars().take(60).collect();
                let more = if short.len() < label.len() { "…" } else { "" };
                ui.label(format!("{short}{more}")).on_hover_text(format!(
                    "{label}: {} {}",
                    crate::ui::format_count(rows),
                    if rows == 1 { "row" } else { "rows" }
                ));
                remove = kit::icon_button(ui, kit::Icon::Close, REMOVE_ROWS, true).clicked();
            });
        });
    remove
}

/// What the user did in one condition chip.
struct ChipOut {
    enter: bool,
    remove: bool,
    /// Width the chip took.
    width: f32,
}

/// One condition: `[column ▾ | test ▾ | value | ×]` in one bordered chip.
fn condition_chip(
    ui: &mut egui::Ui,
    t: &theme::Tokens,
    columns: &Columns,
    c: &mut rowray_core::view::Condition,
    salt: (u64, usize),
    focus: bool,
) -> ChipOut {
    let mut out = ChipOut {
        enter: false,
        remove: false,
        width: 0.0,
    };
    let frame = egui::Frame::new()
        .fill(t.bg)
        .stroke(egui::Stroke::new(1.0, t.line))
        .corner_radius(theme::ROUNDING)
        .inner_margin(egui::Margin::symmetric(2, 0));
    let shown = frame.show(ui, |ui| {
        ui.set_height(kit::CONTROL_H - 2.0);
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // The parts read as one control: no frames of their own, a line between them.
            let w = &mut ui.visuals_mut().widgets;
            w.inactive.bg_stroke = egui::Stroke::NONE;
            w.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
            w.hovered.bg_stroke = egui::Stroke::NONE;
            let divider = |ui: &mut egui::Ui| {
                let x = ui.cursor().left();
                let r = ui.max_rect();
                ui.painter()
                    .vline(x, r.top() + 1.0..=r.bottom() - 1.0, (1.0, t.line));
                ui.add_space(1.0);
            };
            let name = column_label(columns, c.column);
            egui::ComboBox::from_id_salt(("filter-col", salt.0, salt.1))
                .width(text_w(ui, &name) + 22.0)
                .icon(kit::combo_icon)
                .selected_text(name)
                .height(400.0)
                .show_ui(ui, |ui| {
                    for id in 0..columns.len() {
                        ui.selectable_value(&mut c.column, id, column_label(columns, id));
                    }
                })
                .response
                .on_hover_text("Column the condition tests");
            divider(ui);
            egui::ComboBox::from_id_salt(("filter-op", salt.0, salt.1))
                .width(text_w(ui, c.op.label()) + 22.0)
                .icon(kit::combo_icon)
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
                divider(ui);
                let hint = if c.op.is_number() { "number" } else { "text" };
                edits.push(ui.add(value_edit(&mut c.value, hint)));
            }
            if c.op.values() == 2 {
                ui.label(egui::RichText::new(" and ").color(t.muted));
                edits.push(ui.add(value_edit(&mut c.value2, "number")));
            }
            if focus && let Some(e) = edits.first() {
                e.request_focus();
            }
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            out.enter = edits.iter().any(|e| e.lost_focus()) && enter;
            out.remove = kit::icon_button(ui, kit::Icon::Close, REMOVE_CONDITION, true)
                .on_hover_text("Remove this condition")
                .clicked();
        });
    });
    out.width = shown.response.rect.width();
    out
}

/// A value field inside a chip: no frame, monospace like the cells' values.
fn value_edit<'a>(text: &'a mut String, hint: &'a str) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(text)
        // The padding goes on the frame (egui ignores `.margin()` once a frame is set), as wide
        // as the column and test pickers' button padding.
        .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(10, 0)))
        .align(egui::Align2::LEFT_CENTER)
        .min_size(egui::vec2(0.0, kit::CONTROL_H - 2.0))
        .hint_text(hint)
        .desired_width(110.0)
}

/// Width of `text` in the button font.
fn text_w(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
        .size()
        .x
}

fn column_label(columns: &Columns, id: usize) -> String {
    match columns.name(id) {
        "" => format!("Column {}", id + 1),
        n => crate::grid::cell::grid_text(n.as_bytes(), 40).text,
    }
}
