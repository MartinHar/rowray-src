//! The Settings menu of both layouts (DECISIONS 027): segmented Layout and Theme, accent
//! swatches, switch rows for Show spaces and the panels, then About Rowray.

use eframe::egui::{self, Color32, Rect, Sense, Stroke, pos2, vec2};

use super::segments::{Segment, segments};
use crate::accent;
use crate::app::{Action, RowrayApp};
use crate::settings::{AccentChoice, LayoutChoice, ThemeChoice};
use crate::theme::{self, Tokens};

/// Width of the menu's content.
const WIDTH: f32 = 248.0;
/// Height of a switch or link row.
const ROW_H: f32 = 28.0;
/// Diameter of an accent swatch.
const SWATCH: f32 = 18.0;

/// Settings switch: journal unsaved edits for crash recovery.
pub const KEEP_UNSAVED: &str = "Keep unsaved edits after a crash";
/// Label of the accent swatches group.
pub const ACCENT_LABEL: &str = "Accent";

/// The menu stays open while trying themes and accents; it closes on a click outside,
/// Escape, a layout change or About.
pub fn config() -> egui::containers::menu::MenuConfig {
    egui::containers::menu::MenuConfig::new()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
}

/// The items of the Settings menu (both layouts).
pub fn items(ui: &mut egui::Ui, app: &RowrayApp, actions: &mut Vec<Action>) {
    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing.y = 4.0;
    let s = &app.settings;

    caption(ui, "Layout");
    let layouts: Vec<Segment<'_>> = LayoutChoice::ALL
        .iter()
        .map(|&choice| Segment {
            label: choice.label(),
            on: s.window_layout == choice,
            tip: match choice {
                LayoutChoice::SplitDesk => "Tabs, a compare-first Home and the columns panel",
                LayoutChoice::NativeCalm => {
                    "A sidebar of files, View / Compare / Checks and a column inspector"
                }
            },
            count: None,
            enabled: true,
        })
        .collect();
    if let Some(k) = segments(ui, &layouts) {
        let choice = LayoutChoice::ALL[k];
        if choice != s.window_layout {
            actions.push(Action::SetLayout(choice));
            ui.close();
        }
    }

    ui.add_space(6.0);
    caption(ui, "Theme");
    let themes: Vec<Segment<'_>> = ThemeChoice::ALL
        .iter()
        .map(|&choice| Segment {
            label: choice.label(),
            on: s.theme == choice,
            tip: match choice {
                ThemeChoice::System => "Follow the system's light or dark setting",
                ThemeChoice::Light => "Always light",
                ThemeChoice::Dark => "Always dark",
            },
            count: None,
            enabled: true,
        })
        .collect();
    if let Some(k) = segments(ui, &themes) {
        actions.push(Action::SetTheme(ThemeChoice::ALL[k]));
    }

    ui.add_space(6.0);
    caption(ui, ACCENT_LABEL);
    if let Some(choice) = swatches(ui, s.accent) {
        actions.push(Action::SetAccent(choice));
    }

    divider(ui);
    let shortcut = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
        egui::Modifiers::COMMAND,
        egui::Key::Period,
    ));
    if switch_row(ui, super::grid::SHOW_SPACES, Some(&shortcut), s.show_spaces)
        .on_hover_text(
            "Spaces at the start and end of values show as ·. Copy and search see the value as stored.",
        )
        .clicked()
    {
        actions.push(Action::ToggleSpaces);
    }
    if s.window_layout == LayoutChoice::SplitDesk {
        if switch_row(ui, super::columns::COLUMNS_HEADING, None, s.columns_visible)
            .on_hover_text("The list of columns at the left")
            .clicked()
        {
            actions.push(Action::ToggleColumns);
        }
    } else {
        if switch_row(ui, super::calm::SIDEBAR, None, s.sidebar_visible)
            .on_hover_text("Files, Recent, Saved comparisons and the columns at the left")
            .clicked()
        {
            actions.push(Action::ToggleSidebar);
        }
        if switch_row(ui, super::calm::INSPECTOR, None, s.inspector_visible)
            .on_hover_text("The selected column's totals and actions at the right")
            .clicked()
        {
            actions.push(Action::ToggleInspector);
        }
    }

    if switch_row(ui, KEEP_UNSAVED, None, s.keep_unsaved_edits)
        .on_hover_text(
            "Unsaved edits are kept in a private file in the app's data folder, so they can be restored if the app or the computer stops. Removed on save or discard.",
        )
        .clicked()
    {
        actions.push(Action::ToggleKeepUnsaved);
    }

    divider(ui);
    if link_row(ui, super::about::TITLE).clicked() {
        actions.push(Action::ShowAbout);
        ui.close();
    }
}

/// A small muted section caption.
fn caption(ui: &mut egui::Ui, text: &str) {
    let t = theme::tokens(ui);
    ui.add(egui::Label::new(
        egui::RichText::new(text).size(11.5).color(t.muted).strong(),
    ));
}

/// A thin line between groups, with breathing room.
fn divider(ui: &mut egui::Ui) {
    let t = theme::tokens(ui);
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, 1.0), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, t.line));
    ui.add_space(4.0);
}

/// A full-width row with a hover fill. Returns the row's response and rect.
fn row(ui: &mut egui::Ui, t: &Tokens) -> (egui::Response, Rect) {
    let (rect, r) = ui.allocate_exact_size(vec2(WIDTH, ROW_H), Sense::click());
    let fill = super::hover::fill(ui, &r, Color32::TRANSPARENT, t.hover);
    ui.painter()
        .rect_filled(rect.expand2(vec2(4.0, 0.0)), theme::ROUNDING, fill);
    (r, rect)
}

/// A row with `label` (and a muted `hint`) at the left and a switch at the right. The
/// whole row toggles; it reads as a checkbox to screen readers.
fn switch_row(ui: &mut egui::Ui, label: &str, hint: Option<&str>, on: bool) -> egui::Response {
    let t = theme::tokens(ui);
    let (r, rect) = row(ui, &t);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, label));
    let p = ui.painter();
    let font = egui::FontId::proportional(13.0);
    let g = p.layout_no_wrap(label.to_owned(), font, t.text);
    let gx = rect.left();
    let gw = g.size().x;
    p.galley(pos2(gx, rect.center().y - g.size().y / 2.0), g, t.text);
    if let Some(hint) = hint {
        let h = p.layout_no_wrap(hint.to_owned(), egui::FontId::proportional(11.5), t.muted);
        p.galley(
            pos2(gx + gw + 8.0, rect.center().y - h.size().y / 2.0),
            h,
            t.muted,
        );
    }
    // The switch: a pill with a knob, accent when on.
    let track =
        Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(30.0, 18.0));
    let how_on = ui.ctx().animate_bool(r.id, on);
    let fill = lerp_color(t.line, t.accent, how_on);
    p.rect_filled(track, 9.0, fill);
    let x = egui::lerp(track.left() + 9.0..=track.right() - 9.0, how_on);
    let knob = pos2(x, track.center().y);
    let knob_fill = if t.dark && how_on < 0.5 {
        t.muted
    } else {
        Color32::WHITE
    };
    p.circle_filled(knob, 7.0, knob_fill);
    r
}

/// A plain full-width row with `label`, like a menu item.
fn link_row(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let t = theme::tokens(ui);
    let (r, rect) = row(ui, &t);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let p = ui.painter();
    let g = p.layout_no_wrap(label.to_owned(), egui::FontId::proportional(13.0), t.text);
    p.galley(
        pos2(rect.left(), rect.center().y - g.size().y / 2.0),
        g,
        t.text,
    );
    r
}

/// The accent swatches: one circle per choice, the chosen one ringed. Returns the one
/// clicked.
fn swatches(ui: &mut egui::Ui, current: AccentChoice) -> Option<AccentChoice> {
    let t = theme::tokens(ui);
    let base = Tokens::of(theme::layout(ui.ctx()), t.dark);
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 9.0;
        for choice in AccentChoice::ALL {
            let (rect, r) =
                ui.allocate_exact_size(vec2(SWATCH + 4.0, SWATCH + 4.0), Sense::click());
            let on = choice == current;
            r.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, choice.label())
            });
            let color = accent::swatch(choice, &base);
            let p = ui.painter();
            let c = rect.center();
            if on {
                p.circle_stroke(c, SWATCH / 2.0 + 2.0, Stroke::new(1.5, color));
                p.circle_filled(c, SWATCH / 2.0 - 1.5, color);
            } else {
                let radius = SWATCH / 2.0 + crate::ui::hover::amount(ui, &r);
                p.circle_filled(c, radius, color);
            }
            if choice == AccentChoice::Default {
                // A small dot marks "the layout's own".
                p.circle_filled(c, 2.5, ink_on(color));
            }
            if r.on_hover_text(choice.label()).clicked() && !on {
                clicked = Some(choice);
            }
        }
    });
    clicked
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| egui::lerp(f32::from(x)..=f32::from(y), t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Ink that reads on `color`: white on a dark swatch, near-black on a light one.
fn ink_on(color: Color32) -> Color32 {
    let lum =
        0.299 * f32::from(color.r()) + 0.587 * f32::from(color.g()) + 0.114 * f32::from(color.b());
    if lum > 150.0 {
        Color32::from_rgb(0x1b, 0x1b, 0x24)
    } else {
        Color32::WHITE
    }
}
