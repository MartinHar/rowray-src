//! The tab bar (Split Desk, step 09b): Home, then one tab per open file (spinner while it
//! opens, × to close), a + button to open a file, and the Settings menu at the right
//! (theme, Show spaces, columns panel, About Rowray).

use eframe::egui::{self, Sense};

use crate::app::{Action, RowrayApp};
use crate::open_file::FileState;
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
            let title = file.title();
            let (open, close) = tab(
                ui,
                &t,
                app.active == Some(file.id),
                &title,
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
        let on_bar = theme::tokens(ui).line;
        if kit::icon_button_on(ui, kit::Icon::Plus, OPEN_TAB, true, on_bar)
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
    // The fill is painted before the tab's response exists, so hover is read from where
    // the tab was last frame (a one-frame lag nobody sees) and faded (DECISIONS 030).
    let id = ui.make_persistent_id(("tab", name, tip));
    let last: Option<egui::Rect> = ui.data(|d| d.get_temp(id));
    let over = !active && last.is_some_and(|r| ui.rect_contains_pointer(r));
    let lift = super::hover::amount_of(ui, id, over);
    let fill = if active {
        t.bg
    } else {
        super::hover::mix(egui::Color32::TRANSPARENT, t.line, lift * 0.7)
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
                let text_color = color.unwrap_or(if active {
                    t.text
                } else {
                    super::hover::mix(t.muted, t.text, lift)
                });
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
                    // On the grey bar (an inactive tab) the usual hover colour doesn't show.
                    let on = if active { t.hover } else { t.line };
                    let label = format!("Close {name}");
                    let button = kit::icon_button_on(ui, kit::Icon::Close, &label, true, on)
                        .on_hover_text(label);
                    close |= button.clicked();
                    close_rect = Some(button.rect);
                }
                clicked
            })
            .inner
        });
    // The whole tab is clickable. Registered after the × it lies on top of it and gets
    // its clicks, so a click on the × is read from the pointer position here.
    ui.data_mut(|d| d.insert_temp(id, r.response.rect));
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

/// Settings: layout, theme, accent, Show spaces, columns panel, About Rowray.
fn settings_menu(ui: &mut egui::Ui, app: &RowrayApp, actions: &mut Vec<Action>) {
    let r = bar_button(ui, SETTINGS_LABEL).on_hover_text(SETTINGS_TIP);
    egui::Popup::menu(&r)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| settings_items(ui, app, actions));
}

/// A borderless text button on the tab bar: muted text that darkens, and a fill that fades
/// in on hover (DECISIONS 030), in a colour that shows on the bar's grey.
fn bar_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let t = theme::tokens(ui);
    let font = egui::FontId::proportional(13.0);
    let g = ui.painter().layout_no_wrap(text.to_owned(), font, t.muted);
    let size = egui::vec2(g.size().x + 16.0, kit::SMALL_H + 4.0);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&r));
    let fill = if open {
        t.line
    } else {
        super::hover::fill(ui, &r, egui::Color32::TRANSPARENT, t.line)
    };
    let ink = super::hover::mix(t.muted, t.text, super::hover::amount(ui, &r));
    let p = ui.painter();
    p.rect_filled(rect, 5.0, fill);
    p.galley(rect.center() - g.size() / 2.0, g, ink);
    r
}

/// Tooltip of the Settings menu.
pub(super) const SETTINGS_TIP: &str =
    "Layout, theme, accent, Show spaces, the columns panel and About Rowray";

/// The items of the Settings menu (both layouts).
pub(super) fn settings_items(ui: &mut egui::Ui, app: &RowrayApp, actions: &mut Vec<Action>) {
    super::settings_menu::items(ui, app, actions);
}
