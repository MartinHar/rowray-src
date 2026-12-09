//! Native Calm's search box in the window toolbar (DECISIONS 026, mockup version 1): one
//! box for search and go to row (`:14`). Empty, it shows `Search` and the shortcut; with
//! results, `1 of 52` and previous / next. Match case, Whole word, Regex, the column, the
//! results list and recent searches are in its options menu. What a search is doing
//! (progress, Stop, errors, notes) shows in the strip under the toolbar.

use eframe::egui::{self, Key, Modifiers};
use rowray_core::SearchMode;

use super::View;
use super::search::{self, ALL_COLUMNS, Bar, CLEAR_SEARCH, MATCH_CASE, NEXT, PREVIOUS, REGEX};
use super::search::{RESULTS, WHOLE_WORD};
use crate::grid::search::Results;
use crate::grid::{GridState, parse_row_number};
use crate::theme;
use crate::ui::{format_count, kit};

/// Width of the box.
pub const SEARCH_WIDTH: f32 = 300.0;
/// Narrowest the box gets in a narrow window.
const SEARCH_MIN_WIDTH: f32 = 140.0;

/// The box's width: [`SEARCH_WIDTH`], or less when the toolbar has less room left (it is
/// laid out after Export and Settings, so it never runs under the mode switch).
fn box_width(ui: &egui::Ui) -> f32 {
    (ui.available_width() - 4.0).clamp(SEARCH_MIN_WIDTH, SEARCH_WIDTH)
}
/// The options menu of the box.
pub const SEARCH_OPTIONS: &str = "Search options";

/// The search box of the file shown, in the window toolbar.
pub fn show(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    // Cmd+G (and Go to row… in menus) opens the box with `:`.
    if grid.goto.take().is_some() {
        grid.search.text = ":".to_owned();
        grid.search.focus = true;
    }
    let Some(mut bar) = search::begin(ui, grid, view) else {
        placeholder(ui);
        return;
    };
    field(ui, grid, view, &mut bar);
    search::finish(ui, grid, view, bar);
}

/// The box with nothing to search (no file shown, or its columns not read yet).
pub fn placeholder(ui: &mut egui::Ui) {
    let t = theme::tokens(ui);
    let (rect, r) = ui.allocate_exact_size(
        egui::vec2(box_width(ui), kit::CONTROL_H),
        egui::Sense::hover(),
    );
    r.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::SearchInput, false, search::SEARCH_HINT)
    });
    let p = ui.painter();
    p.rect(
        rect,
        theme::ROUNDING,
        t.bg,
        egui::Stroke::new(1.0, t.line),
        egui::StrokeKind::Inside,
    );
    let icon = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 16.0, rect.center().y),
        egui::vec2(14.0, 14.0),
    );
    kit::paint_icon(p, kit::Icon::Search, icon, t.muted);
    p.text(
        egui::pos2(rect.left() + 30.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        search::SEARCH_HINT,
        egui::FontId::proportional(12.5),
        t.muted,
    );
    shortcut_tag(ui, rect.right() - 8.0, rect.center().y);
}

/// `⌘F` in a small key cap, its right edge at `right`.
fn shortcut_tag(ui: &egui::Ui, right: f32, y: f32) {
    let t = theme::tokens(ui);
    let keys = ui
        .ctx()
        .format_shortcut(&egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::F));
    let g = ui
        .painter()
        .layout_no_wrap(keys, egui::FontId::monospace(11.0), t.muted);
    let r = egui::Rect::from_min_max(
        egui::pos2(right - g.size().x - 10.0, y - 9.0),
        egui::pos2(right, y + 9.0),
    );
    ui.painter().rect(
        r,
        4.0,
        t.panel,
        egui::Stroke::new(1.0, t.line),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(r.center() - g.size() / 2.0, g, t.muted);
}

fn field(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>, bar: &mut Bar) {
    let t = theme::tokens(ui);
    let field_id = egui::Id::unique(("search-field", view.file_id));
    let focused = ui.memory(|m| m.has_focus(field_id));
    let s = &mut grid.search;
    let has_hits = s.results().is_some_and(|r| !r.hits.is_empty());
    let frame = egui::Frame::new()
        .fill(t.bg)
        .stroke(egui::Stroke::new(
            1.0,
            if focused { t.accent } else { t.line },
        ))
        .corner_radius(theme::ROUNDING)
        .inner_margin(egui::Margin {
            left: 9,
            right: 4,
            top: 0,
            bottom: 0,
        });
    let mut goto_now = false;
    let width = box_width(ui);
    let field = frame.show(ui, |ui| {
        ui.set_width(width - 13.0);
        ui.set_height(kit::CONTROL_H - 2.0);
        // Left to right inside, though the toolbar lays its right side out from the right.
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let icon = kit::icon(ui, kit::Icon::Search, t.text);
            icon.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Label, true, search::SEARCH_HINT)
            });
            ui.add_space(5.0);
            // Room at the right: the count and arrows, or the shortcut tag.
            let count = s.results().map(count_short);
            let right_w = if count.is_some() {
                130.0
            } else if s.text.is_empty() && !focused {
                50.0
            } else {
                48.0
            };
            let edit = ui
                .add(
                    egui::TextEdit::singleline(&mut s.text)
                        .id(field_id)
                        .frame(egui::Frame::NONE)
                        .align(egui::Align2::LEFT_CENTER)
                        .min_size(egui::vec2(0.0, kit::CONTROL_H - 2.0))
                        .hint_text(search::SEARCH_HINT)
                        .desired_width((ui.available_width() - right_w).max(40.0)),
                )
                .labelled_by(icon.id);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                options(ui, view, &bar.columns, s, &mut bar.search_now);
                if s.text.is_empty() && !focused {
                    ui.add_space(2.0);
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(34.0, 18.0), egui::Sense::hover());
                    shortcut_tag(ui, r.right(), r.center().y);
                    return;
                }
                if count.is_some() {
                    if kit::icon_button(ui, kit::Icon::Down, NEXT, has_hits)
                        .on_hover_text("Next match (F3, Enter)")
                        .clicked()
                        && has_hits
                    {
                        bar.step = Some(true);
                    }
                    if kit::icon_button(ui, kit::Icon::Up, PREVIOUS, has_hits)
                        .on_hover_text("Previous match (Shift+F3, Shift+Enter)")
                        .clicked()
                        && has_hits
                    {
                        bar.step = Some(false);
                    }
                }
                if let Some((short, full)) = &count {
                    ui.add_space(4.0);
                    let l = ui.add(egui::Label::new(
                        egui::RichText::new(short).color(t.muted).size(12.0),
                    ));
                    l.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, full));
                    l.on_hover_text(full);
                }
                if !s.text.is_empty()
                    && count.is_none()
                    && kit::icon_button(ui, kit::Icon::Close, CLEAR_SEARCH, true)
                        .on_hover_text(CLEAR_SEARCH)
                        .clicked()
                {
                    s.text.clear();
                    s.clear();
                }
            });
            edit
        })
        .inner
    });
    if focused {
        ui.painter().rect_stroke(
            field.response.rect.expand(1.0),
            theme::ROUNDING + 1,
            egui::Stroke::new(2.0, t.accent.gamma_multiply(0.18)),
            egui::StrokeKind::Outside,
        );
    }
    let edit = field.inner;
    let s = &mut grid.search;
    if std::mem::take(&mut s.focus) {
        edit.request_focus();
    }
    let (enter, shift) = ui.input(|i| (i.key_pressed(Key::Enter), i.modifiers.shift));
    if edit.lost_focus() && enter {
        if s.text.starts_with(':') {
            goto_now = true;
        } else if s.is_current() && s.results().is_some_and(|r| !r.hits.is_empty()) {
            bar.step = Some(!shift);
            s.focus = true;
        } else {
            bar.search_now = true;
            s.focus = true;
        }
    }
    if goto_now {
        go_to_row(grid, view);
    }
}

/// `:14` goes to row 14 (the file's row number, also when sorted or filtered).
fn go_to_row(grid: &mut GridState, view: &View<'_>) {
    let text = grid.search.text[1..].trim().to_owned();
    let total = view.index.row_count();
    match parse_row_number(&text, total) {
        Ok(r) => match grid.view.position_of(r) {
            Some(p) => {
                grid.cursor = Some((p, grid.cursor.map_or(0, |(_, c)| c)));
                grid.selection.clear();
                grid.scroll_to = Some(p);
                grid.search.text.clear();
                grid.search.note = None;
                grid.search.error = None;
            }
            None => {
                grid.search.error = Some(format!(
                    "Row {} doesn't pass the filter.",
                    format_count(r + 1)
                ));
                grid.search.focus = true;
            }
        },
        Err(mut e) => {
            if view.counting {
                e.push_str(" Still counting rows: more will be reachable soon.");
            }
            grid.search.error = Some(e);
            grid.search.focus = true;
        }
    }
}

/// `1 of 52` (short, in the box) and the full sentence (tooltip, screen readers).
fn count_short(r: &Results) -> (String, String) {
    let full = search::count_text(r);
    let running = matches!(r.phase, crate::grid::search::Phase::Running(_));
    let more = if running { "…" } else { "" };
    let short = if r.count == 0 {
        if running {
            "…".to_owned()
        } else {
            "No matches".to_owned()
        }
    } else {
        let total = format_count(r.count);
        match r.current {
            Some(i) => format!("{} of {total}{more}", format_count(i as u64 + 1)),
            None => format!("{total}{more}"),
        }
    };
    (short, full)
}

/// The options menu: Match case, Whole word, Regex, the column, the results list and
/// recent searches.
fn options(
    ui: &mut egui::Ui,
    view: &View<'_>,
    columns: &crate::grid::Columns,
    s: &mut crate::grid::SearchState,
    search_now: &mut bool,
) {
    let on = s.match_case || s.whole_word || s.mode == SearchMode::Regex || s.column.is_some();
    let b = kit::icon_toggle(ui, kit::Icon::ChevronDown, on, SEARCH_OPTIONS, true)
        .on_hover_text("Match case, whole word, regex, one column, results list, recent searches");
    egui::Popup::menu(&b)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(220.0);
            super::search_menu::search_all_item(ui, s);
            ui.separator();
            ui.checkbox(&mut s.match_case, MATCH_CASE);
            ui.checkbox(&mut s.whole_word, WHOLE_WORD);
            let mut regex = s.mode == SearchMode::Regex;
            if ui.checkbox(&mut regex, REGEX).changed() {
                s.mode = if regex {
                    SearchMode::Regex
                } else {
                    SearchMode::Plain
                };
            }
            ui.separator();
            search::column_menu(ui, columns, s);
            let has_results = s.results().is_some();
            let mut list = s.list_open;
            if ui
                .add_enabled(has_results, egui::Checkbox::new(&mut list, RESULTS))
                .on_hover_text("List the matching cells")
                .changed()
            {
                s.list_open = list;
                s.list_follow = true;
            }
            if !view.history.is_empty() {
                ui.separator();
                ui.weak("Recent searches");
                for text in view.history {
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
                if ui.button(search::CLEAR_HISTORY).clicked() {
                    s.history_clear = true;
                    ui.close();
                }
            }
            ui.separator();
            ui.weak(format!(
                "Type :14 to go to row 14 · {ALL_COLUMNS} by default"
            ));
        });
}
