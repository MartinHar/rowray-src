//! The dialog kit (DECISIONS 028): one frame, header, section caption and footer for every
//! modal (Copy and export, Compare report, Save as profile, About), so margins and spacing
//! are the same everywhere.

use eframe::egui::{self, RichText};

use crate::theme;
use crate::ui::kit;

/// Inner margin of a dialog, all sides.
pub const MARGIN: i8 = 20;
/// Space between the header and the content, and before the footer.
pub const GAP: f32 = 16.0;
/// Space above a section caption.
const SECTION_GAP: f32 = 14.0;

/// Shows a modal dialog `width` points wide (content width) with the kit's frame.
pub fn show<R>(
    ctx: &egui::Context,
    id: egui::Id,
    width: f32,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::ModalResponse<R> {
    egui::Modal::new(id)
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let t = theme::tokens(ui);
            egui::Frame::new()
                .fill(t.bg)
                .stroke(egui::Stroke::new(1.0, t.line))
                .corner_radius(12)
                .shadow(ui.visuals().popup_shadow)
                .inner_margin(MARGIN)
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    add(ui)
                })
                .inner
        })
}

/// The title row: an icon, the title, and × at the right edge. Sets `close` when ×
/// is clicked.
pub fn header(ui: &mut egui::Ui, icon: Option<kit::Icon>, title: &str, close: &mut bool) {
    let t = theme::tokens(ui);
    ui.horizontal(|ui| {
        if let Some(icon) = icon {
            kit::icon(ui, icon, t.text);
        }
        ui.label(crate::fonts::bold(title).size(15.0).color(t.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::icon_button(ui, kit::Icon::Close, "Close", true).clicked() {
                *close = true;
            }
        });
    });
    ui.add_space(GAP - 6.0);
}

/// A small muted caption over a group of options. `first`: no space above.
pub fn section(ui: &mut egui::Ui, text: &str, first: bool) {
    let t = theme::tokens(ui);
    if !first {
        ui.add_space(SECTION_GAP - 6.0);
    }
    ui.label(crate::fonts::bold(text).size(11.5).color(t.muted));
}

/// A line of muted text under the content (what a choice means).
pub fn note(ui: &mut egui::Ui, text: &str) {
    let t = theme::tokens(ui);
    ui.label(RichText::new(text).size(11.5).color(t.muted));
}

/// The footer: a muted hint at the left (may be empty), the buttons at the right (added
/// right to left: the main button first).
pub fn footer(ui: &mut egui::Ui, hint: &str, buttons: impl FnOnce(&mut egui::Ui)) {
    let t = theme::tokens(ui);
    ui.add_space(GAP);
    ui.horizontal(|ui| {
        ui.set_min_height(kit::CONTROL_H + 4.0);
        if !hint.is_empty() {
            ui.label(RichText::new(hint).size(11.5).color(t.muted));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            buttons(ui);
        });
    });
}
