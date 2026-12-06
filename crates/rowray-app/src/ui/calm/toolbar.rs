//! The Native Calm window toolbar: the sidebar toggle, Open, the mode switch (View,
//! Compare, Checks; Group and Rules join with steps 17 and 16), the inspector toggle and
//! Settings.

use eframe::egui;

use crate::app::{Action, RowrayApp};
use crate::grid::Page;
use crate::ui::kit;

/// The Open button.
pub const OPEN_BUTTON: &str = "Open";
/// The modes of the switch.
pub const VIEW_MODE: &str = "View";
pub const COMPARE_MODE: &str = "Compare";
pub const CHECKS_MODE: &str = "Checks";

/// What the window shows, as the mode switch names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    View,
    Compare,
    Checks,
}

pub(super) fn draw(ui: &mut egui::Ui, app: &mut RowrayApp, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if kit::icon_toggle(
            ui,
            kit::Icon::Sidebar,
            app.settings.sidebar_visible,
            super::SIDEBAR,
            true,
        )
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
        ui.add_space(4.0);
        mode_switch(ui, app, actions);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            settings(ui, app, actions);
            if kit::icon_toggle(
                ui,
                kit::Icon::Inspector,
                app.settings.inspector_visible,
                super::INSPECTOR,
                true,
            )
            .on_hover_text("Show or hide the column inspector")
            .clicked()
            {
                actions.push(Action::ToggleInspector);
            }
        });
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
        },
        kit::Segment {
            label: COMPARE_MODE,
            on: now == Some(Mode::Compare),
            tip: "Compare two files",
            count: None,
        },
        kit::Segment {
            label: CHECKS_MODE,
            on: now == Some(Mode::Checks),
            tip: "Broken rows, odd values and a profile of every column",
            count: findings,
        },
    ];
    let Some(k) = kit::segments(ui, &segments) else {
        return;
    };
    let mode = [Mode::View, Mode::Compare, Mode::Checks][k];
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
        egui::vec2(kit::SMALL_H + 4.0, kit::SMALL_H + 4.0),
        egui::Sense::click(),
    );
    r.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, crate::ui::SETTINGS_LABEL)
    });
    let t = crate::theme::tokens(ui);
    if r.hovered() {
        ui.painter().rect_filled(rect, 4.0, t.hover);
    }
    kit::paint_icon(
        ui.painter(),
        kit::Icon::Gear,
        egui::Rect::from_center_size(rect.center(), egui::vec2(14.0, 14.0)),
        t.text,
    );
    let r = r.on_hover_text(super::super::tabs::SETTINGS_TIP);
    egui::Popup::menu(&r).show(|ui| super::super::tabs::settings_items(ui, app, actions));
}
