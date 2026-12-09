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
use crate::ui::choice::{self, Mark};
use crate::ui::{icon_only, kit};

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
    let r = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(14, 9))
        .show(ui, |ui| {
            // One line: the fullest arrangement whose width (measured when it was last
            // drawn) fits the bar. Only a window too narrow even for icons gets a second line.
            let room = ui.available_width();
            // Measured apart with Go to row open: its field is wider than its button.
            let goto_open = grid.goto.is_some();
            let need = |f: Fit| kit::stored_width(ui, f.id(view.file_id, goto_open), f.guess());
            let fit = Fit::ALL
                .into_iter()
                .find(|&f| room >= need(f))
                .unwrap_or(Fit::Tight);
            let wrap = room < need(Fit::Tight);
            let mut left = 0.0;
            let mut right_w = 0.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let start = ui.cursor().left();
                if !view.calm {
                    page_switch(ui, &t, grid);
                    ui.add_space(2.0);
                }
                search::controls(ui, grid, view, &mut bar, fit != Fit::Full);
                ui.add_space(2.0);
                left_buttons(ui, grid, fit >= Fit::Narrow);
                left = ui.cursor().left() - start;
                if !wrap {
                    right_w = right(ui, grid, view, fit);
                }
            });
            if wrap {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    right_w = right(ui, grid, view, fit);
                });
            }
            let used = left + right_w + 24.0;
            let id = fit.id(view.file_id, goto_open);
            ui.data_mut(|d| d.insert_temp(id, used));
            // Draw again at once only when this arrangement doesn't fit (a smaller
            // change waits for the next frame, so typing doesn't cost extra frames).
            if used > room + 1.0 && fit != Fit::Tight {
                ui.ctx().request_repaint();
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
        } else {
            crate::ui::hover::fill(ui, &r, t.bg, t.hover)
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
/// `narrow`: icons only (the names are in the tooltips).
fn left_buttons(ui: &mut egui::Ui, grid: &mut GridState, narrow: bool) {
    let applied = grid.view.applied();
    let conditions = applied.conditions.len() + usize::from(applied.only.is_some());
    let button = |ui: &mut egui::Ui, icon, label: &str, count, on, tip: &str| {
        if narrow {
            icon_only::button(ui, icon, label, Some(count), on)
                .on_hover_text(format!("{label}\n{tip}"))
        } else {
            kit::button(ui, Some(icon), label, Some(count), on).on_hover_text(tip)
        }
    };
    if button(
        ui,
        kit::Icon::Filter,
        filter::FILTER_LABEL,
        conditions,
        grid.view.bar_open,
        "Show only rows that pass conditions",
    )
    .clicked()
    {
        grid.view.bar_open = !grid.view.bar_open;
    }
    let keys = filter::sort_words(grid);
    let mut asked = Asked::default();
    let b = button(
        ui,
        kit::Icon::Sort,
        SORT_LABEL,
        keys.len(),
        false,
        "The columns the rows are sorted by",
    );
    sort_menu(&b, &keys, &mut asked);
    if let Some(c) = asked.unsort {
        grid.view.unsort(c);
    }
    if asked.clear_sort {
        grid.view.clear_sort();
    }
}

/// How much of the right group shows as buttons; the rest is in the More menu.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    /// Every button.
    Full,
    /// Go to row, Show spaces and Cell details are in More; a shorter search field.
    Compact,
    /// Filter and Sort are icons too.
    Narrow,
    /// Copy and Export are in More too; Compare with… is an icon.
    Tight,
}

impl Fit {
    const ALL: [Fit; 4] = [Fit::Full, Fit::Compact, Fit::Narrow, Fit::Tight];

    fn id(self, file: u64, goto_open: bool) -> egui::Id {
        egui::Id::unique(("toolbar-right", file, self as u8, goto_open))
    }

    /// Width of the whole bar before it was measured once.
    fn guess(self) -> f32 {
        match self {
            Fit::Full => 1250.0,
            Fit::Compact => 1000.0,
            Fit::Narrow => 880.0,
            Fit::Tight => 600.0,
        }
    }
}

/// Label of the menu that holds the buttons there's no room for.
pub const MORE_LABEL: &str = "More";

/// The right group, right-aligned: Compare with…, Export, Copy, Cell details, Show spaces,
/// Go to row, or as many as `fit` allows with a More menu for the rest. Returns its width.
fn right(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>, fit: Fit) -> f32 {
    let r = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let start = ui.cursor().right();
        let tip = "Compare this file with another one";
        if !view.calm {
            let b = if fit == Fit::Tight {
                icon_only::primary(ui, kit::Icon::Compare, COMPARE_WITH)
                    .on_hover_text(format!("{COMPARE_WITH}\n{tip}"))
            } else {
                kit::primary(ui, Some(kit::Icon::Compare), COMPARE_WITH).on_hover_text(tip)
            };
            if b.clicked() {
                grid.requests.compare_with = true;
            }
        }
        super::edit_bar::buttons(ui, grid, view, fit == Fit::Tight);
        if fit != Fit::Tight {
            export_copy(ui, grid);
        }
        if fit == Fit::Full {
            toggles(ui, grid, view);
            strip::goto(ui, grid, view.index.row_count(), view.counting);
        } else {
            more_menu(ui, grid, view, fit);
            // An open Go to row field shows in the bar, beside More.
            if grid.goto.is_some() {
                strip::goto(ui, grid, view.index.row_count(), view.counting);
            }
        }
        start - ui.cursor().right()
    });
    r.inner
}

fn copy_tip(ui: &egui::Ui) -> String {
    let keys = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
        egui::Modifiers::COMMAND,
        egui::Key::C,
    ));
    format!("Copy the selection as TSV, CSV, JSON or Markdown ({keys} copies it as TSV)")
}

const EXPORT_TIP: &str = "Export the rows shown (filter and sort applied) to a new CSV file";

fn spaces_tip(ui: &egui::Ui) -> String {
    let shortcut = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
        egui::Modifiers::COMMAND,
        egui::Key::Period,
    ));
    format!(
        "Show spaces at the start and end of values as · ({shortcut}); empty cells say empty. Copy and search see the value as stored."
    )
}

/// Export and Copy (right to left).
fn export_copy(ui: &mut egui::Ui, grid: &mut GridState) {
    if kit::button(
        ui,
        Some(kit::Icon::Export),
        export::EXPORT_BUTTON,
        None,
        false,
    )
    .on_hover_text(EXPORT_TIP)
    .clicked()
    {
        grid.out.dialog = Some(Tab::Export);
    }
    let tip = copy_tip(ui);
    if kit::button(ui, Some(kit::Icon::Copy), export::COPY_BUTTON, None, false)
        .on_hover_text(tip)
        .clicked()
    {
        grid.out.dialog = Some(Tab::Copy);
    }
}

/// Cell details and Show spaces (right to left).
fn toggles(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    if kit::button(ui, None, strip::DETAILS_LABEL, None, grid.detail_open)
        .on_hover_text("Full value of the selected cell (Space)")
        .clicked()
    {
        grid.detail_open = !grid.detail_open;
    }
    let tip = spaces_tip(ui);
    if kit::button(ui, None, SHOW_SPACES, None, view.show_spaces)
        .on_hover_text(tip)
        .clicked()
    {
        grid.requests.toggle_spaces = true;
    }
}

/// The More menu: what `fit` leaves out of the bar. The button is marked while one of its
/// toggles is on, so an active Show spaces or Cell details is never hidden.
fn more_menu(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>, fit: Fit) {
    let on = usize::from(view.show_spaces) + usize::from(grid.detail_open);
    let b = kit::button(
        ui,
        Some(kit::Icon::ChevronDown),
        MORE_LABEL,
        Some(on),
        on > 0,
    )
    .on_hover_text("Go to row, Show spaces, Cell details");
    egui::Popup::menu(&b).show(|ui| {
        ui.set_width(220.0);
        let t = theme::tokens(ui);
        let key = |k| {
            ui.ctx()
                .format_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, k))
        };
        let (goto_key, spaces_key) = (key(egui::Key::G), key(egui::Key::Period));
        if fit == Fit::Tight {
            if choice::row(
                ui,
                Mark::Plain,
                false,
                export::COPY_BUTTON,
                Some(("Choose a format", t.muted)),
            )
            .on_hover_text(copy_tip(ui))
            .clicked()
            {
                grid.out.dialog = Some(Tab::Copy);
                ui.close();
            }
            if choice::row(
                ui,
                Mark::Plain,
                false,
                export::EXPORT_BUTTON,
                Some(("To a new file", t.muted)),
            )
            .on_hover_text(EXPORT_TIP)
            .clicked()
            {
                grid.out.dialog = Some(Tab::Export);
                ui.close();
            }
            ui.separator();
        }
        if choice::row(
            ui,
            Mark::Plain,
            false,
            strip::GOTO_LABEL,
            Some((&goto_key, t.muted)),
        )
        .clicked()
        {
            grid.goto = Some(crate::grid::GoTo {
                focus: true,
                ..crate::grid::GoTo::default()
            });
            ui.close();
        }
        if choice::row(
            ui,
            Mark::Check,
            view.show_spaces,
            SHOW_SPACES,
            Some((&spaces_key, t.muted)),
        )
        .on_hover_text(spaces_tip(ui))
        .clicked()
        {
            grid.requests.toggle_spaces = true;
        }
        if choice::row(
            ui,
            Mark::Check,
            grid.detail_open,
            strip::DETAILS_LABEL,
            Some(("Space", t.muted)),
        )
        .on_hover_text("Full value of the selected cell")
        .clicked()
        {
            grid.detail_open = !grid.detail_open;
        }
    });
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
                let out = format!("Take {words} out of the sort");
                if kit::icon_button(ui, kit::Icon::Close, &out, true)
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
