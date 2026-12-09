//! The search bar above the grid: the field (Cmd/Ctrl+F), history, Match case / Whole word
//! / Regex, the column, the count, previous / next and the results list toggle.
//!
//! Enter searches, or moves to the next match when the search is unchanged; Shift+Enter
//! moves back. F3 / Shift+F3 work anywhere. A new search moves to the first match at or
//! after the cursor; moves wrap at the ends.

use eframe::egui::{self, Key, Modifiers};
use rowray_core::SearchMode;
use rowray_core::stats::CellRef;

use super::View;
use crate::grid::search::{Phase, Results};
use crate::grid::selection::{Kind, Mode};
use crate::grid::{Columns, GridState};
use crate::theme;
use crate::ui::format_count;
use crate::ui::kit;

/// Label and hint of the search field.
pub const SEARCH_HINT: &str = "Search";
/// Toggle: upper and lower case differ.
pub const MATCH_CASE: &str = "Match case";
/// Toggle: whole words only.
pub const WHOLE_WORD: &str = "Whole word";
/// Toggle: the text is a regular expression.
pub const REGEX: &str = "Regex";
/// Button: previous match.
pub const PREVIOUS: &str = "Previous";
/// Button: next match.
pub const NEXT: &str = "Next";
/// Toggle of the results list.
pub const RESULTS: &str = "Results";
/// Button that stops a running search.
pub const STOP_SEARCH: &str = "Stop";
/// Menu of recent searches.
pub const HISTORY: &str = "History";
/// Item that empties the history.
pub const CLEAR_HISTORY: &str = "Clear history";
/// Choice of all columns.
pub const ALL_COLUMNS: &str = "All columns";
/// Button that clears the search.
pub const CLEAR_SEARCH: &str = "Clear search";

/// What the search bar carries from before its controls are drawn to after.
pub(super) struct Bar {
    pub(super) columns: std::sync::Arc<Columns>,
    before: (SearchMode, bool, bool, Option<usize>),
    pub(super) search_now: bool,
    pub(super) step: Option<bool>,
}

/// Search keys (Cmd/Ctrl+F, F3), polling and the automatic first jump; `None` before the
/// columns are read.
pub(super) fn begin(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) -> Option<Bar> {
    let columns = grid.columns().cloned()?;
    let (find, prev, next) = ui.input_mut(|i| {
        (
            i.consume_key(Modifiers::COMMAND, Key::F),
            // Shift first: a plain key also matches the key with Shift held.
            i.consume_key(Modifiers::SHIFT, Key::F3),
            i.consume_key(Modifiers::NONE, Key::F3),
        )
    });
    if find {
        grid.search.focus = true;
    }
    if let Some((source, index)) = view.shared {
        grid.search.resume(ui.ctx(), source, index);
    }
    grid.search.poll(ui.ctx());
    if let Some((hit, wrapped)) = grid.search.take_auto_jump(cursor_cell(grid)) {
        jump(grid, &columns, hit, wrapped.then_some(true));
    }

    let before = (
        grid.search.mode,
        grid.search.match_case,
        grid.search.whole_word,
        grid.search.column,
    );
    let search_now = false;
    let step: Option<bool> = if next {
        Some(true)
    } else if prev {
        Some(false)
    } else {
        None
    };
    Some(Bar {
        columns,
        before,
        search_now,
        step,
    })
}

/// The field (icon, text, count, previous / next, Match case / Whole word / Regex, history,
/// clear), the column and Results; then the status of the search.
/// `narrow`: a shorter field, for a narrow window.
pub(super) fn controls(
    ui: &mut egui::Ui,
    grid: &mut GridState,
    view: &View<'_>,
    bar: &mut Bar,
    narrow: bool,
) {
    let t = theme::tokens(ui);
    let columns = &bar.columns;
    let step = &mut bar.step;
    let search_now = &mut bar.search_now;
    let s = &mut grid.search;
    let field_id = egui::Id::unique(("search-field", view.file_id));
    let focused = ui.memory(|m| m.has_focus(field_id));
    let shortcut = ui
        .ctx()
        .format_shortcut(&egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::F));
    let has_hits = s.results().is_some_and(|r| !r.hits.is_empty());
    let frame = egui::Frame::new()
        .fill(t.bg)
        .stroke(egui::Stroke::new(
            1.0,
            if focused { t.accent } else { t.line },
        ))
        .corner_radius(theme::ROUNDING)
        .inner_margin(egui::Margin {
            left: 8,
            right: 3,
            top: 0,
            bottom: 0,
        });
    let field = frame.show(ui, |ui| {
        ui.set_height(kit::CONTROL_H - 2.0);
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let icon = kit::icon(ui, kit::Icon::Search, t.muted);
            icon.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, SEARCH_HINT));
            ui.add_space(4.0);
            let edit = ui
                .add(
                    egui::TextEdit::singleline(&mut s.text)
                        .id(field_id)
                        .frame(egui::Frame::NONE)
                        .align(egui::Align2::LEFT_CENTER)
                        .min_size(egui::vec2(0.0, kit::CONTROL_H - 2.0))
                        .hint_text(if narrow {
                            SEARCH_HINT.to_owned()
                        } else {
                            format!("{SEARCH_HINT} ({shortcut})")
                        })
                        .desired_width(if narrow { 64.0 } else { 128.0 }),
                )
                .labelled_by(icon.id);
            if let Some(r) = s.results() {
                let full = count_text(r);
                let short = short_count(r);
                let l = ui.add(egui::Label::new(egui::RichText::new(short).color(t.muted).size(12.0)));
                l.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &full));
                l.on_hover_text(full);
            }
            if kit::icon_button(ui, kit::Icon::Up, PREVIOUS, has_hits)
                .on_hover_text("Previous match (Shift+F3, Shift+Enter)")
                .clicked()
                && has_hits
            {
                *step = Some(false);
            }
            if kit::icon_button(ui, kit::Icon::Down, NEXT, has_hits)
                .on_hover_text("Next match (F3, Enter)")
                .clicked()
                && has_hits
            {
                *step = Some(true);
            }
            let has_results = s.results().is_some();
            if kit::icon_toggle(ui, kit::Icon::List, s.list_open, RESULTS, has_results)
                .on_hover_text("Results: list the matching cells")
                .clicked()
                && has_results
            {
                s.list_open = !s.list_open;
                s.list_follow = true;
            }
            kit::toggle(ui, &mut s.match_case, "Aa", MATCH_CASE)
                .on_hover_text("Match case: upper and lower case must match");
            kit::toggle(ui, &mut s.whole_word, "ab", WHOLE_WORD)
                .on_hover_text("Whole word: no letter, digit or _ right before or after");
            let mut regex = s.mode == SearchMode::Regex;
            if kit::toggle(ui, &mut regex, ".*", REGEX)
                .on_hover_text("Regex: the text is a regular expression (^ and $ are the cell's start and end)")
                .changed()
            {
                s.mode = if regex {
                    SearchMode::Regex
                } else {
                    SearchMode::Plain
                };
            }
            history_menu(ui, view.history, s, search_now);
            if !s.text.is_empty()
                && kit::icon_button(ui, kit::Icon::Close, CLEAR_SEARCH, true)
                    .on_hover_text(CLEAR_SEARCH)
                    .clicked()
            {
                s.text.clear();
                s.clear();
            }
            edit
        })
        .inner
    });
    if focused {
        ui.painter().rect_stroke(
            field.response.rect.expand(1.5),
            theme::ROUNDING + 1,
            egui::Stroke::new(2.0, t.accent.gamma_multiply(0.18)),
            egui::StrokeKind::Outside,
        );
    }
    let edit = field.inner;
    if std::mem::take(&mut s.focus) {
        edit.request_focus();
    }
    let (enter, shift) = ui.input(|i| (i.key_pressed(Key::Enter), i.modifiers.shift));
    if edit.lost_focus() && enter {
        if s.is_current() && s.results().is_some_and(|r| !r.hits.is_empty()) {
            *step = Some(!shift);
        } else {
            *search_now = true;
        }
        s.focus = true;
    }
    ui.scope(|ui| column_choice(ui, columns, s, view.file_id));
    status(ui, s, &t, view.counting);
}

/// The count inside the field: `3 / 51 234`, `51 234…` while running, `No matches`.
fn short_count(r: &Results) -> String {
    let running = matches!(r.phase, Phase::Running(_));
    if r.count == 0 {
        return if running {
            "…".to_owned()
        } else {
            "No matches".to_owned()
        };
    }
    let total = format_count(r.count);
    let more = if running { "…" } else { "" };
    match r.current {
        Some(i) => format!("{} / {total}{more}", format_count(i as u64 + 1)),
        None => format!("{total}{more}"),
    }
}

/// Runs the search or moves, after the controls.
pub(super) fn finish(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>, bar: Bar) {
    let Bar {
        columns,
        before,
        mut search_now,
        step,
    } = bar;
    let s = &mut grid.search;
    let changed = before != (s.mode, s.match_case, s.whole_word, s.column);
    if changed && !s.text.is_empty() && (s.results().is_some() || s.error.is_some()) {
        search_now = true;
    }
    if search_now && !s.text.is_empty() {
        s.request(ui.ctx(), view.shared);
    }
    if let Some(forward) = step {
        let from = cursor_cell(grid);
        if let Some((hit, wrapped)) = grid.search.step(from, forward) {
            jump(grid, &columns, hit, wrapped.then_some(forward));
        }
    }
}

/// The count, progress and Stop, the last error or note.
pub(super) fn status(
    ui: &mut egui::Ui,
    s: &mut crate::grid::SearchState,
    t: &theme::Tokens,
    counting: bool,
) {
    if let Some(e) = &s.error {
        ui.label(egui::RichText::new(e).color(t.error));
        return;
    }
    if s.pending {
        let what = if counting {
            "Searching once the rows are counted…"
        } else {
            "Starting…"
        };
        ui.weak(what);
        if kit::small_button(ui, None, STOP_SEARCH).clicked() {
            s.cancel();
        }
        return;
    }
    let Some(r) = s.results() else {
        return;
    };
    let (phase, capped, kept) = (r.phase, r.is_capped(), r.hits.len());
    match phase {
        Phase::Running(f) => {
            ui.add(egui::ProgressBar::new(f).desired_width(80.0));
            if kit::small_button(ui, None, STOP_SEARCH)
                .on_hover_text("Stop searching (the matches found so far stay)")
                .clicked()
            {
                s.cancel();
            }
        }
        Phase::Stopped => {
            ui.label(egui::RichText::new("stopped: not every row was searched").color(t.warn));
        }
        Phase::Done => {}
    }
    if capped {
        ui.label(
            egui::RichText::new(format!(
                "Next, previous and the list go through the first {}",
                format_count(kept as u64)
            ))
            .color(t.warn),
        );
    }
    if !s.is_current() && !s.text.is_empty() {
        ui.weak("Press Enter to search");
    }
    if let Some(note) = &s.note {
        ui.weak(note);
    }
}

/// Whether [`status`] has something to show.
pub(super) fn has_status(s: &crate::grid::SearchState) -> bool {
    s.error.is_some()
        || s.pending
        || s.note.is_some()
        || (!s.is_current() && !s.text.is_empty() && !s.text.starts_with(':'))
        || s.results()
            .is_some_and(|r| r.is_capped() || !matches!(r.phase, Phase::Done))
}

/// The column to search, as a submenu (Native Calm's search options).
pub(super) fn column_menu(ui: &mut egui::Ui, columns: &Columns, s: &mut crate::grid::SearchState) {
    let name = |id: usize| match columns.name(id) {
        "" => format!("Column {}", id + 1),
        n => crate::grid::cell::grid_text(n.as_bytes(), 40).text,
    };
    let selected = s.column.map_or_else(|| ALL_COLUMNS.to_owned(), name);
    ui.menu_button(format!("In: {selected}"), |ui| {
        egui::ScrollArea::vertical()
            .max_height(360.0)
            .show(ui, |ui| {
                if ui
                    .selectable_label(s.column.is_none(), ALL_COLUMNS)
                    .clicked()
                {
                    s.column = None;
                    ui.close();
                }
                for id in 0..columns.len() {
                    if ui
                        .selectable_label(s.column == Some(id), name(id))
                        .clicked()
                    {
                        s.column = Some(id);
                        ui.close();
                    }
                }
            });
    });
}

/// "3 of 1 234 matching cells", "1 234 matching cells so far", "No matches".
pub fn count_text(r: &Results) -> String {
    let what = if r.count == 1 {
        "matching cell"
    } else {
        "matching cells"
    };
    let running = matches!(r.phase, Phase::Running(_));
    if r.count == 0 {
        return if running {
            "Searching…".to_owned()
        } else {
            "No matches".to_owned()
        };
    }
    let total = format_count(r.count);
    let so_far = if running { " so far" } else { "" };
    match r.current {
        Some(i) => format!("{} of {total} {what}{so_far}", format_count(i as u64 + 1)),
        None => format!("{total} {what}{so_far}"),
    }
}

fn history_menu(
    ui: &mut egui::Ui,
    history: &[String],
    s: &mut crate::grid::SearchState,
    search_now: &mut bool,
) {
    let button = kit::icon_button(ui, kit::Icon::ChevronDown, HISTORY, !history.is_empty())
        .on_hover_text("Recent searches");
    if history.is_empty() {
        return;
    }
    egui::Popup::menu(&button).show(|ui| {
        for text in history {
            let shown = crate::grid::cell::grid_text(text.as_bytes(), 60);
            let label = if shown.cut {
                format!("{}…", shown.text)
            } else {
                shown.text
            };
            if ui.button(label).clicked() {
                s.text.clone_from(text);
                *search_now = true;
                ui.close();
            }
        }
        ui.separator();
        if ui.button(CLEAR_HISTORY).clicked() {
            s.history_clear = true;
            ui.close();
        }
    });
}

fn column_choice(
    ui: &mut egui::Ui,
    columns: &Columns,
    s: &mut crate::grid::SearchState,
    file_id: u64,
) {
    let name = |id: usize| match columns.name(id) {
        "" => format!("Column {}", id + 1),
        n => crate::grid::cell::grid_text(n.as_bytes(), 40).text,
    };
    let selected = s.column.map_or_else(|| ALL_COLUMNS.to_owned(), name);
    // Borderless: it reads as part of the search.
    let w = &mut ui.visuals_mut().widgets;
    w.inactive.bg_stroke = egui::Stroke::NONE;
    w.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
    w.hovered.bg_stroke = egui::Stroke::NONE;
    let font = egui::TextStyle::Button.resolve(ui.style());
    let width = ui
        .painter()
        .layout_no_wrap(selected.clone(), font, egui::Color32::WHITE)
        .size()
        .x;
    egui::ComboBox::from_id_salt(("search-column", file_id))
        .width(width + 24.0)
        .icon(kit::combo_icon)
        .selected_text(selected)
        .height(400.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut s.column, None, ALL_COLUMNS);
            for id in 0..columns.len() {
                ui.selectable_value(&mut s.column, Some(id), name(id));
            }
        })
        .response
        .on_hover_text("Search all columns or only one");
}

/// The cell under the cursor, as (row, field).
fn cursor_cell(grid: &GridState) -> Option<CellRef> {
    let (row, pos) = grid.cursor?;
    let field = *grid.layout.visible().get(pos)?;
    Some(CellRef { row, field })
}

/// Puts the cursor (and the selection) on `hit` and brings it into view. `wrapped`: the
/// move went past the end (`Some(true)`) or the start (`Some(false)`).
pub(super) fn jump(grid: &mut GridState, columns: &Columns, hit: CellRef, wrapped: Option<bool>) {
    let pos = grid.layout.visible().iter().position(|&id| id == hit.field);
    let col = pos.unwrap_or_else(|| grid.cursor.map_or(0, |(_, c)| c));
    grid.cursor = Some((hit.row, col));
    grid.selection
        .click(Kind::Cell, hit.row, col, Mode::Replace);
    grid.scroll_to = Some(hit.row);
    if pos.is_some() {
        grid.scroll_to_col = Some(col);
    }
    let mut notes = Vec::new();
    match wrapped {
        Some(true) => notes.push("Continued from the top".to_owned()),
        Some(false) => notes.push("Continued from the bottom".to_owned()),
        None => {}
    }
    if pos.is_none() {
        let name = match columns.name(hit.field) {
            "" => format!("column {}", hit.field + 1),
            n => crate::grid::cell::grid_text(n.as_bytes(), 40).text,
        };
        notes.push(format!("This match is in the hidden column \"{name}\""));
    }
    grid.search.note = (!notes.is_empty()).then(|| notes.join(" · "));
}
