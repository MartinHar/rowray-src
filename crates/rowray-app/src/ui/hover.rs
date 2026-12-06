//! Hover and press feedback for the kit (DECISIONS 030): a short fade instead of an
//! instant switch, and a slightly stronger fill while the pointer is held down. Every
//! custom-painted control takes its fill from here, so they all move the same way.

use eframe::egui::{self, Color32, Response};

/// Fade time in seconds (in and out). Short enough to feel instant, long enough to see.
const FADE: f32 = 0.12;

/// How far `r` is hovered, 0 to 1, faded over time (0 when disabled).
pub fn amount(ui: &egui::Ui, r: &Response) -> f32 {
    let on = r.hovered() && ui.is_enabled();
    ui.ctx()
        .animate_bool_with_time(r.id.with("hover-fade"), on, FADE)
}

/// How far `id` is hovered, 0 to 1, faded over time; `on` is whether it is hovered now.
/// For containers whose fill is painted before their response exists (the tabs).
pub fn amount_of(ui: &egui::Ui, id: egui::Id, on: bool) -> f32 {
    ui.ctx()
        .animate_bool_with_time(id.with("hover-fade"), on && ui.is_enabled(), FADE)
}

/// `base` faded toward `hover` as `r` is hovered; a little further while pressed.
pub fn fill(ui: &egui::Ui, r: &Response, base: Color32, hover: Color32) -> Color32 {
    let t = amount(ui, r);
    let c = mix(base, hover, t);
    if r.is_pointer_button_down_on() && ui.is_enabled() {
        mix(c, Color32::from_black_alpha(255), 0.06)
    } else {
        c
    }
}

/// Linear mix of two colours (alpha too); `t` 0 gives `a`, 1 gives `b`.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}
