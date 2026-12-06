//! The tab bar (Split Desk, step 09b): Home, then one tab per open file (spinner while it
//! opens, × to close), a + button to open a file, and the Settings menu at the right
//! (theme, Show spaces, columns panel, About Rowray).

use eframe::egui::{self, Sense};

use crate::app::{Action, RowrayApp};
use crate::open_file::FileState;
use crate::settings::{LayoutChoice, ThemeChoice};
use crate::theme;
use crate::ui::kit;

/// Label of the Home tab.
pub const HOME_TAB: &str = "Home";
/// The + button that opens a file.
pub const OPEN_TAB: &str = "Open a file";
/// The settings menu.
pub const SETTINGS_LABEL: &str = "Settings";
/// Widest file tab, in points.
const TAB_MAX: f32 = 220.0;
/// Height of a tab.
const TAB_HEIGHT: f32 = 28.0;

pub(super) fn draw(ui: &mut egui::Ui, app: &RowrayApp, actions: &mut Vec<Action>) {
    let t = theme::tokens(ui);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if tab(ui, &t, app.active.is_none(), HOME_TAB, None, None).0 {
            actions.push(Action::ShowHome);
        }
        for file in &app.files {
            let busy = file.state.is_busy();
            let color = match file.state {
                FileState::Failed { .. } => Some(t.error),
                FileState::Cancelled => Some(t.muted),
                _ => None,
            };
            let (open, close) = tab(
                ui,
                &t,
                app.active == Some(file.id),
                &file.name,
                Some(&file.path.display().to_string()),
                Some((kit::Icon::File, busy, color)),
            );
            if open {
                actions.push(Action::Select(file.id));
            }
            if close {
                actions.push(Action::Close(file.id));
            }
        }
        for doc in &app.compares {
            let busy = doc.running().is_some()
                || [&doc.a, &doc.b]
                    .into_iter()
                    .flatten()
                    .any(|f| f.state.is_busy());
            let name = doc.name();
            let (open, close) = tab(
                ui,
                &t,
                app.active == Some(doc.id),
                &name,
                Some(&format!("Comparison of {name}")),
                Some((kit::Icon::Compare, busy, None)),
            );
            if open {
                actions.push(Action::Select(doc.id));
            }
            if close {
                actions.push(Action::Close(doc.id));
            }
        }
        ui.add_space(4.0);
        let shortcut = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::O,
        ));
        if kit::icon_button(ui, kit::Icon::Plus, OPEN_TAB, true)
            .on_hover_text(format!("{OPEN_TAB} ({shortcut})"))
            .clicked()
        {
            actions.push(Action::OpenDialog);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(4.0);
            settings_menu(ui, app, actions);
        });
    });
}

/// One tab; returns (clicked, close clicked). `file` is (icon, busy, name colour) for file and
/// comparison tabs.
fn tab(
    ui: &mut egui::Ui,
    t: &theme::Tokens,
    active: bool,
    name: &str,
    tip: Option<&str>,
    file: Option<(kit::Icon, bool, Option<egui::Color32>)>,
) -> (bool, bool) {
    let fill = if active {
        t.bg
    } else {
        egui::Color32::TRANSPARENT
    };
    let stroke = if active {
        egui::Stroke::new(1.0, t.line)
    } else {
        egui::Stroke::NONE
    };
    let mut close = false;
    let mut close_rect = None;
    let r = egui::Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(egui::CornerRadius {
            nw: 7,
            ne: 7,
            sw: 0,
            se: 0,
        })
        .inner_margin(egui::Margin::symmetric(14, 0))
        .show(ui, |ui| {
            ui.set_height(TAB_HEIGHT);
            ui.set_max_width(TAB_MAX);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (icon, busy, color) = file.unwrap_or((kit::Icon::File, false, None));
                let text_color = color.unwrap_or(if active { t.text } else { t.muted });
                if busy {
                    ui.add(egui::Spinner::new().size(12.0));
                } else if file.is_some() {
                    kit::icon(ui, icon, text_color);
                }
                let label = ui.add(
                    egui::Label::new(egui::RichText::new(name).size(12.5).color(text_color))
                        .truncate()
                        .sense(Sense::click()),
                );
                label.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Tab, true, active, name)
                });
                let label = match tip {
                    Some(tip) => label.on_hover_text(tip),
                    None => label,
                };
                let clicked = label.clicked();
                if file.is_some() {
                    let button =
                        kit::icon_button(ui, kit::Icon::Close, &format!("Close {name}"), true)
                            .on_hover_text(format!("Close {name}"));
                    close |= button.clicked();
                    close_rect = Some(button.rect);
                }
                clicked
            })
            .inner
        });
    // The whole tab is clickable. Registered after the × it lies on top of it and gets
    // its clicks, so a click on the × is read from the pointer position here.
    let whole = r.response.interact(Sense::click());
    let on_close = close_rect.is_some_and(|rect| {
        whole
            .interact_pointer_pos()
            .is_some_and(|p| rect.contains(p))
    });
    if whole.clicked() && on_close {
        close = true;
    }
    // The middle button closes a file tab, as in browsers.
    if file.is_some() && whole.middle_clicked() {
        close = true;
    }
    ((r.inner || whole.clicked()) && !close, close)
}

/// Settings: layout, theme, Show spaces, columns panel, About Rowray.
fn settings_menu(ui: &mut egui::Ui, app: &RowrayApp, actions: &mut Vec<Action>) {
    let w = &mut ui.visuals_mut().widgets;
    w.inactive.bg_stroke = egui::Stroke::NONE;
    w.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
    ui.menu_button(
        egui::RichText::new(SETTINGS_LABEL).color(theme::tokens(ui).muted),
        |ui| settings_items(ui, app, actions),
    )
    .response
    .on_hover_text(SETTINGS_TIP);
}

/// Tooltip of the Settings menu.
pub(super) const SETTINGS_TIP: &str =
    "Layout, theme, Show spaces, the columns panel and About Rowray";

/// The items of the Settings menu (both layouts).
pub(super) fn settings_items(ui: &mut egui::Ui, app: &RowrayApp, actions: &mut Vec<Action>) {
    {
        ui.label(egui::RichText::new("Layout").strong());
        for choice in LayoutChoice::ALL {
            let tip = match choice {
                LayoutChoice::SplitDesk => "Tabs, a compare-first Home and the columns panel",
                LayoutChoice::NativeCalm => {
                    "A sidebar of files, View / Compare / Checks and a column inspector"
                }
            };
            if ui
                .radio(app.settings.window_layout == choice, choice.label())
                .on_hover_text(tip)
                .clicked()
            {
                actions.push(Action::SetLayout(choice));
                ui.close();
            }
        }
        ui.separator();
        ui.label(egui::RichText::new("Theme").strong());
        for choice in ThemeChoice::ALL {
            if ui
                .radio(app.settings.theme == choice, choice.label())
                .clicked()
            {
                actions.push(Action::SetTheme(choice));
                ui.close();
            }
        }
        ui.separator();
        let mut spaces = app.settings.show_spaces;
        let shortcut = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::Period,
        ));
        if ui
            .checkbox(&mut spaces, super::grid::SHOW_SPACES)
            .on_hover_text(format!(
                "Spaces at the start and end of values show as · ({shortcut}). Copy and search see the value as stored."
            ))
            .changed()
        {
            actions.push(Action::ToggleSpaces);
        }
        if app.settings.window_layout == LayoutChoice::SplitDesk {
            let mut columns = app.settings.columns_visible;
            if ui
                .checkbox(&mut columns, super::columns::COLUMNS_HEADING)
                .on_hover_text("The list of columns at the left")
                .changed()
            {
                actions.push(Action::ToggleColumns);
            }
        } else {
            let mut sidebar = app.settings.sidebar_visible;
            if ui
                .checkbox(&mut sidebar, super::calm::SIDEBAR)
                .on_hover_text("Files, Recent, Saved comparisons and the columns at the left")
                .changed()
            {
                actions.push(Action::ToggleSidebar);
            }
            let mut inspector = app.settings.inspector_visible;
            if ui
                .checkbox(&mut inspector, super::calm::INSPECTOR)
                .on_hover_text("The selected column's totals and actions at the right")
                .changed()
            {
                actions.push(Action::ToggleInspector);
            }
        }
        ui.separator();
        if ui.button(super::about::TITLE).clicked() {
            actions.push(Action::ShowAbout);
            ui.close();
        }
    }
}
