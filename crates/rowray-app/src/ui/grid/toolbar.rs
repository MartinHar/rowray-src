//! The file toolbar (Split Desk, step 09b): the view switch (Data and Health; Group and
//! Rules come with steps 17 and 16), the search field, Filter and Sort with
//! how many conditions and keys are in force; at the right Go to row, Show spaces, Cell
//! details, Copy and Export and Compare with…. The columns panel is shown or
//! hidden from Settings.

use eframe::egui;

use super::{View, export, filter, health, search, strip};
use crate::grid::out::Tab;
use crate::grid::{GridState, Page};
use crate::theme;
use crate::ui::kit;

/// The Data view of the switch.
pub const DATA_VIEW: &str = "Data";
/// The sort menu.
pub const SORT_LABEL: &str = "Sort";
/// Toggle: spaces at the start and end of values show as `·`.
pub const SHOW_SPACES: &str = "Show spaces";
/// The button that starts a comparison with this file as A.
pub const COMPARE_WITH: &str = "Compare with…";
/// Sort menu: take every key out.
pub const CLEAR_SORT_MENU: &str = "Clear sort";

/// What the sort menu asked for (applied after it is drawn).
#[derive(Default)]
struct Asked {
    unsort: Option<usize>,
    clear_sort: bool,
}

pub(super) fn show(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    let Some(mut bar) = search::begin(ui, grid, view) else {
        return;
    };
    let t = theme::tokens(ui);
    let width_id = egui::Id::unique(("toolbar-right", view.file_id));
    let need = kit::stored_width(ui, width_id, 420.0);
    let r = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(14, 9))
        .show(ui, |ui| {
            let mut inline = true;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if !view.calm {
                    page_switch(ui, &t, grid);
                    ui.add_space(2.0);
                }
                search::controls(ui, grid, view, &mut bar);
                ui.add_space(2.0);
                left_buttons(ui, grid);
                inline = ui.available_width() >= need;
                if inline {
                    right(ui, grid, view, width_id);
                }
            });
            if !inline {
                ui.horizontal(|ui| right(ui, grid, view, width_id));
            }
        });
    let rect = r.response.rect;
    ui.painter()
        .hline(rect.x_range(), rect.bottom() - 0.5, (1.0, t.line));
    search::finish(ui, grid, view, bar);
}

/// The view switch: Data (the rows) and Health (the file check, with how many findings
/// once checked; red when some break rows).
fn page_switch(ui: &mut egui::Ui, t: &theme::Tokens, grid: &mut GridState) {
    let check = grid.health.result();
    let count = check.as_ref().map(|c| (c.findings.len(), c.breaking() > 0));
    let font = egui::FontId::proportional(12.5);
    let segments = [
        (Page::Data, DATA_VIEW, "The rows of the file", None),
        (
            Page::Health,
            health::HEALTH_VIEW,
            "Broken rows, odd values and a profile of every column",
            count.filter(|(n, _)| *n > 0),
        ),
    ];
    ui.spacing_mut().item_spacing.x = 0.0;
    for (k, (page, label, hint, tag)) in segments.into_iter().enumerate() {
        let on = grid.page == page;
        let ink = if on { t.on_accent } else { t.text };
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font.clone(), ink);
        // Placeholder colour: the count takes its tag's colour when painted (white on the
        // amber tag of the selected segment was unreadable).
        let tag_galley = tag.map(|(n, _)| {
            ui.painter().layout_no_wrap(
                n.to_string(),
                egui::FontId::proportional(11.0),
                egui::Color32::PLACEHOLDER,
            )
        });
        let tag_w = tag_galley.as_ref().map_or(0.0, |g| g.size().x + 12.0 + 6.0);
        let size = egui::vec2(galley.size().x + 20.0 + tag_w, kit::CONTROL_H);
        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, label));
        let corners = if k == 0 {
            egui::CornerRadius {
                nw: 6,
                sw: 6,
                ..Default::default()
            }
        } else {
            egui::CornerRadius {
                ne: 6,
                se: 6,
                ..Default::default()
            }
        };
        let fill = if on {
            t.accent
        } else if r.hovered() {
            t.hover
        } else {
            t.bg
        };
        ui.painter().rect(
            rect,
            corners,
            fill,
            egui::Stroke::new(1.0, if on { t.accent } else { t.line }),
            egui::StrokeKind::Inside,
        );
        let x = rect.left() + 10.0;
        ui.painter().galley(
            egui::pos2(x, rect.center().y - galley.size().y / 2.0),
            galley.clone(),
            ink,
        );
        if let (Some(g), Some((_, red))) = (tag_galley, tag) {
            let tr = egui::Rect::from_min_size(
                egui::pos2(x + galley.size().x + 6.0, rect.center().y - 9.0),
                egui::vec2(g.size().x + 12.0, 18.0),
            );
            let bg = if red { t.removed_bg } else { t.warn_bg };
            let fg = if red { t.removed } else { t.warn };
            ui.painter().rect_filled(tr, 4.0, bg);
            ui.painter().galley(tr.center() - g.size() / 2.0, g, fg);
        }
        if r.on_hover_text(hint).clicked() {
            grid.page = page;
        }
    }
    ui.spacing_mut().item_spacing.x = 8.0;
}

/// Filter and Sort, each with how many conditions or keys are in force.
fn left_buttons(ui: &mut egui::Ui, grid: &mut GridState) {
    let applied = grid.view.applied();
    let conditions = applied.conditions.len() + usize::from(applied.only.is_some());
    if kit::button(
        ui,
        Some(kit::Icon::Filter),
        filter::FILTER_LABEL,
        Some(conditions),
        grid.view.bar_open,
    )
    .on_hover_text("Show only rows that pass conditions")
    .clicked()
    {
        grid.view.bar_open = !grid.view.bar_open;
    }
    let keys = filter::sort_words(grid);
    let mut asked = Asked::default();
    let b = kit::button(
        ui,
        Some(kit::Icon::Sort),
        SORT_LABEL,
        Some(keys.len()),
        false,
    )
    .on_hover_text("The columns the rows are sorted by");
    sort_menu(&b, &keys, &mut asked);
    if let Some(c) = asked.unsort {
        grid.view.unsort(c);
    }
    if asked.clear_sort {
        grid.view.clear_sort();
    }
}

/// Go to row, Show spaces and Cell details, right-aligned. Remembers how wide they were, so the
/// toolbar can put them on a line of their own when the window is narrow.
fn right(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>, width_id: egui::Id) {
    let r = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let start = ui.cursor().right();
        let copy_keys = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::C,
        ));
        if !view.calm
            && kit::primary(ui, Some(kit::Icon::Compare), COMPARE_WITH)
                .on_hover_text("Compare this file with another one")
                .clicked()
        {
            grid.requests.compare_with = true;
        }
        if kit::button(ui, Some(kit::Icon::Export), export::EXPORT_BUTTON, None, false)
            .on_hover_text("Export the rows shown (filter and sort applied) to a new CSV file")
            .clicked()
        {
            grid.out.dialog = Some(Tab::Export);
        }
        if kit::button(ui, Some(kit::Icon::Copy), export::COPY_BUTTON, None, false)
            .on_hover_text(format!(
                "Copy the selection as TSV, CSV, JSON or Markdown ({copy_keys} copies it as TSV)"
            ))
            .clicked()
        {
            grid.out.dialog = Some(Tab::Copy);
        }
        if kit::button(ui, None, strip::DETAILS_LABEL, None, grid.detail_open)
            .on_hover_text("Full value of the selected cell (Space)")
            .clicked()
        {
            grid.detail_open = !grid.detail_open;
        }
        let shortcut = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::Period,
        ));
        if kit::button(ui, None, SHOW_SPACES, None, view.show_spaces)
            .on_hover_text(format!(
                "Show spaces at the start and end of values as · ({shortcut}); empty cells say empty. Copy and search see the value as stored."
            ))
            .clicked()
        {
            grid.requests.toggle_spaces = true;
        }
        strip::goto(ui, grid, view.index.row_count(), view.counting);
        start - ui.cursor().right()
    });
    kit::remember_width(ui, width_id, r.inner + 16.0);
}

/// "Sort 2": the keys in force, each with ×, and Clear sort.
fn sort_menu(button: &egui::Response, keys: &[(usize, String)], asked: &mut Asked) {
    egui::Popup::menu(button).show(|ui| {
        if keys.is_empty() {
            ui.weak("Right-click a column header to sort by it.");
            return;
        }
        for (k, (column, words)) in keys.iter().enumerate() {
            ui.horizontal(|ui| {
                let lead = if k == 0 { "By" } else { "then" };
                ui.label(format!("{lead} {words}"));
                if ui
                    .small_button("×")
                    .on_hover_text("Take this column out of the sort")
                    .clicked()
                {
                    asked.unsort = Some(*column);
                    ui.close();
                }
            });
        }
        ui.separator();
        if ui.button(CLEAR_SORT_MENU).clicked() {
            asked.clear_sort = true;
            ui.close();
        }
    });
}
