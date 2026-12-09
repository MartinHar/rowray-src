//! The Native Calm window toolbar (mockup version 1): the sidebar toggle, Open, the mode
//! switch (View, Compare, Checks, and Group and Rules greyed until steps 17 and 16), then
//! at the right the search box of the file shown, Export and Settings (DECISIONS 026).

use eframe::egui;

use crate::app::{Action, RowrayApp};
use crate::grid::Page;
use crate::theme;
use crate::ui::kit;

/// The Open button.
pub const OPEN_BUTTON: &str = "Open";
/// The modes of the switch.
pub const VIEW_MODE: &str = "View";
pub const COMPARE_MODE: &str = "Compare";
pub const CHECKS_MODE: &str = "Checks";
pub const GROUP_MODE: &str = "Group";
pub const RULES_MODE: &str = "Rules";
/// The Export button (the rows shown, or a comparison's report).
pub const EXPORT_BUTTON: &str = "Export";

/// What the window shows, as the mode switch names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    View,
    Compare,
    Checks,
}

pub(super) fn draw(ui: &mut egui::Ui, app: &mut RowrayApp, actions: &mut Vec<Action>) {
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if ghost(ui, kit::Icon::Sidebar, super::SIDEBAR)
            .on_hover_text("Show or hide the sidebar")
            .clicked()
        {
            actions.push(Action::ToggleSidebar);
        }
        let shortcut = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::O,
        ));
        if kit::button(ui, Some(kit::Icon::File), OPEN_BUTTON, None, false)
            .on_hover_text(format!("Open a file ({shortcut})"))
            .clicked()
        {
            actions.push(Action::OpenDialog);
        }
        mode_switch(ui, app, actions);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            settings(ui, app, actions);
            export(ui, app);
            crate::ui::body::with_file(app, |grid, view| {
                crate::ui::grid::edit_bar::buttons(ui, grid, view, false);
            });
            let shown = crate::ui::body::with_file(app, |grid, view| {
                crate::ui::grid::calm_search::show(ui, grid, view);
            });
            if shown.is_none() {
                crate::ui::grid::calm_search::placeholder(ui);
            }
        });
    });
}

/// A borderless icon button (the mockup's `.btn.ghost`).
fn ghost(ui: &mut egui::Ui, icon: kit::Icon, label: &str) -> egui::Response {
    let t = theme::tokens(ui);
    let (rect, r) = ui.allocate_exact_size(
        egui::vec2(kit::CONTROL_H + 6.0, kit::CONTROL_H),
        egui::Sense::click(),
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let fill = crate::ui::hover::fill(ui, &r, egui::Color32::TRANSPARENT, t.hover);
    ui.painter().rect_filled(rect, theme::ROUNDING, fill);
    kit::paint_icon(
        ui.painter(),
        icon,
        egui::Rect::from_center_size(rect.center(), egui::vec2(15.0, 15.0)),
        t.text,
    );
    r
}

/// Export: the rows shown of a file, or the report of a comparison.
fn export(ui: &mut egui::Ui, app: &mut RowrayApp) {
    let active = app.active;
    let file = active.and_then(|id| app.files.iter_mut().find(|f| f.id == id));
    if let Some(f) = file.filter(|f| f.state.source().is_some()) {
        if kit::button(ui, Some(kit::Icon::Export), EXPORT_BUTTON, None, false)
            .on_hover_text("Export the rows shown (filter and sort applied) to a new CSV file")
            .clicked()
        {
            f.grid.out.dialog = Some(crate::grid::out::Tab::Export);
        }
        return;
    }
    let doc = active.and_then(|id| app.compares.iter_mut().find(|c| c.id == id));
    let ready = doc
        .as_ref()
        .is_some_and(|d| d.done.is_some() && d.show_results);
    ui.add_enabled_ui(ready, |ui| {
        let r = kit::button(ui, Some(kit::Icon::Export), EXPORT_BUTTON, None, false)
            .on_hover_text("Save an HTML report or a CSV of the differences")
            .on_disabled_hover_text("Open a file or run a comparison first");
        if r.clicked()
            && let Some(d) = doc
        {
            d.report.open = true;
        }
    });
}

/// The mode of what is shown (`None` on the start screen).
fn current(app: &RowrayApp) -> Option<Mode> {
    if app.active_compare().is_some() {
        return Some(Mode::Compare);
    }
    let file = app.active_file()?;
    Some(match file.grid.page {
        Page::Data => Mode::View,
        Page::Health => Mode::Checks,
    })
}

fn mode_switch(ui: &mut egui::Ui, app: &mut RowrayApp, actions: &mut Vec<Action>) {
    let now = current(app);
    // The findings of the file the Checks mode would show, once checked.
    let findings = target_file(app)
        .and_then(|id| app.files.iter().find(|f| f.id == id))
        .and_then(|f| f.grid.health.result())
        .map(|c| c.findings.len());
    let segments = [
        kit::Segment {
            label: VIEW_MODE,
            on: now == Some(Mode::View),
            tip: "The rows of the file: search, filter, sort, totals",
            count: None,
            enabled: true,
        },
        kit::Segment {
            label: COMPARE_MODE,
            on: now == Some(Mode::Compare),
            tip: "Compare two files",
            count: None,
            enabled: true,
        },
        kit::Segment {
            label: CHECKS_MODE,
            on: now == Some(Mode::Checks),
            tip: "Broken rows, odd values and a profile of every column",
            count: findings,
            enabled: true,
        },
        kit::Segment {
            label: GROUP_MODE,
            on: false,
            tip: "Group by with totals: coming in a later version",
            count: None,
            enabled: false,
        },
        kit::Segment {
            label: RULES_MODE,
            on: false,
            tip: "Validation rules: coming in a later version",
            count: None,
            enabled: false,
        },
    ];
    let Some(k) = kit::segments(ui, &segments) else {
        return;
    };
    let Some(&mode) = [Mode::View, Mode::Compare, Mode::Checks].get(k) else {
        return;
    };
    switch(app, mode, actions);
}

/// The file View and Checks show: the one shown, else the last opened.
fn target_file(app: &RowrayApp) -> Option<u64> {
    app.active_file().or_else(|| app.files.last()).map(|f| f.id)
}

/// Shows `mode`: the file's rows or checks, or a comparison (a new one when there is
/// none, with the file shown as A).
fn switch(app: &mut RowrayApp, mode: Mode, actions: &mut Vec<Action>) {
    match mode {
        Mode::View | Mode::Checks => {
            let Some(id) = target_file(app) else {
                actions.push(Action::OpenDialog);
                return;
            };
            if let Some(f) = app.files.iter_mut().find(|f| f.id == id) {
                f.grid.page = if mode == Mode::View {
                    Page::Data
                } else {
                    Page::Health
                };
            }
            actions.push(Action::Select(id));
        }
        Mode::Compare => {
            if app.active_compare().is_some() {
                return;
            }
            match app.compares.last() {
                Some(doc) => actions.push(Action::Select(doc.id)),
                None => {
                    let a = app.active_file().map(|f| f.path.clone());
                    actions.push(Action::NewCompare(a, None));
                }
            }
        }
    }
}

/// The Settings menu behind a gear.
fn settings(ui: &mut egui::Ui, app: &RowrayApp, actions: &mut Vec<Action>) {
    let (rect, r) = ui.allocate_exact_size(
        egui::vec2(kit::CONTROL_H + 6.0, kit::CONTROL_H),
        egui::Sense::click(),
    );
    r.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, crate::ui::SETTINGS_LABEL)
    });
    let t = theme::tokens(ui);
    let fill = crate::ui::hover::fill(ui, &r, egui::Color32::TRANSPARENT, t.hover);
    ui.painter().rect_filled(rect, theme::ROUNDING, fill);
    kit::paint_icon(
        ui.painter(),
        kit::Icon::Gear,
        egui::Rect::from_center_size(rect.center(), egui::vec2(15.0, 15.0)),
        t.text,
    );
    let r = r.on_hover_text(super::super::tabs::SETTINGS_TIP);
    egui::Popup::menu(&r)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| super::super::tabs::settings_items(ui, app, actions));
}
