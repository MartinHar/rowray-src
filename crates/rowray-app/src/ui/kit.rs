//! Small widgets of the Split Desk look (DECISIONS 018), shared by the toolbar, the strip,
//! the columns panel, the tabs and the status bar: drawn icons (the fonts have none), a
//! bordered button with an icon and a count, compact toggles, an accent checkbox, a type
//! tag and a borderless chip. Each widget gives screen readers (and tests) its full name.

use eframe::egui::{self, Color32, Pos2, Rect, Response, Sense, Stroke, pos2, vec2};

use super::hover;
use crate::theme::{self, Tokens};

/// Height of buttons and fields.
pub const CONTROL_H: f32 = 26.0;
/// Height of small buttons and toggles.
pub const SMALL_H: f32 = 22.0;
/// Size of an icon.
const ICON: f32 = 14.0;

/// A drawn icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Search,
    Filter,
    Sort,
    File,
    Plus,
    Close,
    ChevronDown,
    Up,
    Down,
    Clock,
    List,
    Copy,
    Export,
    /// Two pages side by side.
    Compare,
    /// A window with a panel at the left (the sidebar toggle).
    Sidebar,
    /// A gear (Settings).
    Gear,
    /// A five-pointed star (saved comparisons).
    Star,
    /// Two sliders (options menus; not a chevron, so it never looks like Next).
    Sliders,
    /// A pencil (the Edit switch).
    Pencil,
}

/// Paints `icon` centred in `rect`.
pub fn paint_icon(painter: &egui::Painter, icon: Icon, rect: Rect, color: Color32) {
    let s = Stroke::new(1.4, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) / 2.0;
    let p = |x: f32, y: f32| pos2(c.x + x * r, c.y + y * r);
    match icon {
        Icon::Search => {
            painter.circle_stroke(p(-0.15, -0.15), r * 0.55, s);
            painter.line_segment([p(0.25, 0.25), p(0.8, 0.8)], s);
        }
        Icon::Filter => {
            let pts = vec![
                p(-0.85, -0.7),
                p(0.85, -0.7),
                p(0.15, 0.1),
                p(0.15, 0.75),
                p(-0.15, 0.6),
                p(-0.15, 0.1),
            ];
            painter.add(egui::Shape::closed_line(pts, s));
        }
        Icon::Sort => {
            painter.line_segment([p(-0.4, -0.8), p(-0.4, 0.8)], s);
            painter.line_segment([p(-0.4, -0.8), p(-0.75, -0.4)], s);
            painter.line_segment([p(-0.4, -0.8), p(-0.05, -0.4)], s);
            painter.line_segment([p(0.4, -0.8), p(0.4, 0.8)], s);
            painter.line_segment([p(0.4, 0.8), p(0.05, 0.4)], s);
            painter.line_segment([p(0.4, 0.8), p(0.75, 0.4)], s);
        }
        Icon::File => {
            let pts = vec![
                p(-0.6, -0.85),
                p(0.2, -0.85),
                p(0.6, -0.45),
                p(0.6, 0.85),
                p(-0.6, 0.85),
            ];
            painter.add(egui::Shape::closed_line(pts, s));
            painter.line_segment([p(0.2, -0.85), p(0.2, -0.45)], s);
            painter.line_segment([p(0.2, -0.45), p(0.6, -0.45)], s);
        }
        Icon::Plus => {
            painter.line_segment([p(-0.7, 0.0), p(0.7, 0.0)], s);
            painter.line_segment([p(0.0, -0.7), p(0.0, 0.7)], s);
        }
        Icon::Close => {
            painter.line_segment([p(-0.5, -0.5), p(0.5, 0.5)], s);
            painter.line_segment([p(0.5, -0.5), p(-0.5, 0.5)], s);
        }
        Icon::ChevronDown => chevron(painter, p(-0.5, -0.2), p(0.0, 0.3), p(0.5, -0.2), s),
        Icon::Sliders => {
            for (y, knob) in [(-0.38, 0.3), (0.38, -0.3)] {
                painter.line_segment([p(-0.8, y), p(0.8, y)], s);
                painter.circle_filled(p(knob, y), r * 0.24, color);
            }
        }
        Icon::Pencil => {
            // A slanted body with a pointed tip at the lower left.
            let body = [
                p(0.85, -0.55),
                p(0.55, -0.85),
                p(-0.55, 0.25),
                p(-0.25, 0.55),
            ];
            painter.add(egui::Shape::closed_line(body.to_vec(), s));
            painter.add(egui::Shape::closed_line(
                vec![p(-0.55, 0.25), p(-0.25, 0.55), p(-0.85, 0.85)],
                s,
            ));
        }
        Icon::Up => chevron(painter, p(-0.55, 0.25), p(0.0, -0.3), p(0.55, 0.25), s),
        Icon::Down => chevron(painter, p(-0.55, -0.25), p(0.0, 0.3), p(0.55, -0.25), s),
        Icon::List => {
            for y in [-0.55, 0.0, 0.55] {
                painter.line_segment([p(-0.75, y), p(0.75, y)], s);
            }
        }
        Icon::Copy => {
            let back = egui::Rect::from_min_max(p(-0.85, -0.85), p(0.35, 0.35));
            let front = egui::Rect::from_min_max(p(-0.35, -0.35), p(0.85, 0.85));
            painter.rect_stroke(back, 1.5, s, egui::StrokeKind::Middle);
            painter.rect_filled(front, 1.5, Color32::TRANSPARENT);
            painter.rect_stroke(front, 1.5, s, egui::StrokeKind::Middle);
        }
        Icon::Export => {
            painter.line_segment([p(0.0, 0.35), p(0.0, -0.85)], s);
            chevron(painter, p(-0.4, -0.45), p(0.0, -0.85), p(0.4, -0.45), s);
            let tray = vec![p(-0.75, 0.05), p(-0.75, 0.85), p(0.75, 0.85), p(0.75, 0.05)];
            painter.add(egui::Shape::line(tray, s));
        }
        Icon::Compare => {
            for x in [-0.75, 0.15] {
                let page = Rect::from_min_max(p(x, -0.75), p(x + 0.6, 0.75));
                painter.rect_stroke(page, 1.0, s, egui::StrokeKind::Middle);
            }
        }
        Icon::Sidebar => {
            let frame = Rect::from_min_max(p(-0.85, -0.7), p(0.85, 0.7));
            painter.rect_stroke(frame, 1.5, s, egui::StrokeKind::Middle);
            painter.line_segment([p(-0.3, -0.7), p(-0.3, 0.7)], s);
        }
        Icon::Star => {
            let pts: Vec<Pos2> = (0..10)
                .map(|k| {
                    let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
                    let rr = if k % 2 == 0 { 0.9 } else { 0.4 };
                    p(a.cos() * rr, a.sin() * rr + 0.08)
                })
                .collect();
            painter.add(egui::Shape::closed_line(pts, s));
        }
        Icon::Gear => {
            painter.circle_stroke(c, r * 0.32, s);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let (sin, cos) = a.sin_cos();
                painter.line_segment([p(cos * 0.5, sin * 0.5), p(cos * 0.85, sin * 0.85)], s);
            }
            painter.circle_stroke(c, r * 0.58, s);
        }
        Icon::Clock => {
            painter.circle_stroke(c, r * 0.8, s);
            painter.line_segment([c, p(0.0, -0.5)], s);
            painter.line_segment([c, p(0.35, 0.2)], s);
        }
    }
}

fn chevron(painter: &egui::Painter, a: Pos2, b: Pos2, c: Pos2, s: Stroke) {
    painter.line_segment([a, b], s);
    painter.line_segment([b, c], s);
}

/// An icon on its own, as part of a row of widgets.
pub fn icon(ui: &mut egui::Ui, icon: Icon, color: Color32) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ICON, ICON), Sense::hover());
    paint_icon(ui.painter(), icon, rect, color);
    r
}

/// Bordered button: an optional icon, the text, an optional count tag. `selected` tints it.
/// Its accessible name is `text` (the count is part of its value).
pub fn button(
    ui: &mut egui::Ui,
    icon: Option<Icon>,
    text: &str,
    count: Option<usize>,
    selected: bool,
) -> Response {
    let t = theme::tokens(ui);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), t.text);
    let count_text = count.filter(|&n| n > 0).map(|n| n.to_string());
    let count_galley = count_text.as_ref().map(|c| {
        ui.painter()
            .layout_no_wrap(c.clone(), egui::FontId::proportional(11.0), t.muted)
    });
    let mut w = 9.0 + galley.size().x + 9.0;
    if icon.is_some() {
        w += ICON + 6.0;
    }
    if let Some(g) = &count_galley {
        w += g.size().x + 12.0 + 6.0;
    }
    let (rect, r) = ui.allocate_exact_size(vec2(w, CONTROL_H), Sense::click());
    let enabled = ui.is_enabled();
    r.widget_info(|| {
        let mut info = egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, text);
        info.current_text_value = count_text.clone();
        info
    });
    if ui.is_rect_visible(rect) {
        let fill = if selected {
            hover::fill(ui, &r, t.selected, t.selected)
        } else {
            hover::fill(ui, &r, t.bg, t.hover)
        };
        let stroke = if selected { t.accent } else { t.line };
        let p = ui.painter();
        p.rect(
            rect,
            theme::ROUNDING,
            fill,
            Stroke::new(1.0, stroke),
            egui::StrokeKind::Inside,
        );
        let ink = if enabled { t.text } else { t.muted };
        let mut x = rect.left() + 9.0;
        if let Some(i) = icon {
            let ir =
                Rect::from_center_size(pos2(x + ICON / 2.0, rect.center().y), vec2(ICON, ICON));
            paint_icon(p, i, ir, ink);
            x += ICON + 6.0;
        }
        p.galley(
            pos2(x, rect.center().y - galley.size().y / 2.0),
            galley.clone(),
            ink,
        );
        x += galley.size().x + 6.0;
        if let Some(g) = count_galley {
            let tr = Rect::from_min_size(
                pos2(x, rect.center().y - 9.0),
                vec2(g.size().x + 12.0, 18.0),
            );
            p.rect_filled(tr, 4.0, if selected { t.bg } else { t.hover });
            p.galley(tr.center() - g.size() / 2.0, g, t.muted);
        }
    }
    r
}

/// Small bordered button (the mockup's `.btn.sm`: 22 px high, 12 px text), an optional
/// icon and the text. Its accessible name is `text`.
pub fn small_button(ui: &mut egui::Ui, icon: Option<Icon>, text: &str) -> Response {
    let t = theme::tokens(ui);
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        egui::FontId::proportional(12.0),
        Color32::PLACEHOLDER,
    );
    let mut w = 7.0 + galley.size().x + 7.0;
    if icon.is_some() {
        w += 13.0 + 6.0;
    }
    // A list of buttons can share one width by raising `interact_size.x`.
    let w = w.max(ui.spacing().interact_size.x);
    let (rect, r) = ui.allocate_exact_size(vec2(w, SMALL_H), Sense::click());
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    if ui.is_rect_visible(rect) {
        let fill = hover::fill(ui, &r, t.bg, t.hover);
        let p = ui.painter();
        p.rect(
            rect,
            theme::ROUNDING,
            fill,
            Stroke::new(1.0, t.line),
            egui::StrokeKind::Inside,
        );
        let ink = if enabled { t.text } else { t.muted };
        let mut x = rect.left() + 7.0;
        if let Some(i) = icon {
            let ir = Rect::from_center_size(pos2(x + 6.5, rect.center().y), vec2(13.0, 13.0));
            paint_icon(p, i, ir, ink);
            x += 13.0 + 6.0;
        }
        p.galley(
            pos2(x, rect.center().y - galley.size().y / 2.0),
            galley,
            ink,
        );
    }
    r
}

/// Accent-filled button (the dialog's main action): an optional icon and the text. Its
/// accessible name is `text`.
pub fn primary(ui: &mut egui::Ui, icon: Option<Icon>, text: &str) -> Response {
    let t = theme::tokens(ui);
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, t.on_accent);
    let mut w = 12.0 + galley.size().x + 12.0;
    if icon.is_some() {
        w += ICON + 6.0;
    }
    let (rect, r) = ui.allocate_exact_size(vec2(w, CONTROL_H), Sense::click());
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fill = if enabled {
            // Hover darkens the accent a little (lightens it in the dark theme).
            let toward = if t.dark {
                Color32::WHITE
            } else {
                Color32::BLACK
            };
            hover::fill(ui, &r, t.accent, hover::mix(t.accent, toward, 0.12))
        } else {
            t.muted
        };
        p.rect_filled(rect, theme::ROUNDING, fill);
        let mut x = rect.left() + 12.0;
        if let Some(i) = icon {
            let ir =
                Rect::from_center_size(pos2(x + ICON / 2.0, rect.center().y), vec2(ICON, ICON));
            paint_icon(p, i, ir, t.on_accent);
            x += ICON + 6.0;
        }
        p.galley(
            pos2(x, rect.center().y - galley.size().y / 2.0),
            galley,
            t.on_accent,
        );
    }
    r
}

/// Borderless small button with an icon only. Its accessible name is `label`.
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, label: &str, enabled: bool) -> Response {
    let hover = theme::tokens(ui).hover;
    icon_button_on(ui, icon, label, enabled, hover)
}

/// [`icon_button`] on a grey bar: `hover` is a fill that shows on that bar (the tab bar's
/// own grey is almost the usual hover colour).
pub fn icon_button_on(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    enabled: bool,
    hover: Color32,
) -> Response {
    let t = theme::tokens(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(SMALL_H, SMALL_H), Sense::click());
    let r = if enabled {
        r
    } else {
        r.on_disabled_hover_text(label)
    };
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
    if enabled {
        let fill = hover::fill(ui, &r, Color32::TRANSPARENT, hover);
        ui.painter().rect_filled(rect, 4.0, fill);
    }
    let ink = if enabled { t.text } else { t.line };
    paint_icon(
        ui.painter(),
        icon,
        Rect::from_center_size(rect.center(), vec2(12.0, 12.0)),
        ink,
    );
    r
}

/// Borderless small toggle with an icon; tinted while on. Its accessible name is `label`.
pub fn icon_toggle(
    ui: &mut egui::Ui,
    icon: Icon,
    on: bool,
    label: &str,
    enabled: bool,
) -> Response {
    let t = theme::tokens(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(SMALL_H, SMALL_H), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on, label));
    if on {
        ui.painter().rect_filled(rect, 4.0, t.selected);
    } else if enabled {
        let fill = hover::fill(ui, &r, Color32::TRANSPARENT, t.hover);
        ui.painter().rect_filled(rect, 4.0, fill);
    }
    let ink = match (enabled, on) {
        (false, _) => t.line,
        (true, true) => t.accent,
        (true, false) => t.text,
    };
    paint_icon(
        ui.painter(),
        icon,
        Rect::from_center_size(rect.center(), vec2(12.0, 12.0)),
        ink,
    );
    r
}

/// Compact toggle showing `short` (`Aa`, `.*`); its accessible name is `label`.
pub fn toggle(ui: &mut egui::Ui, on: &mut bool, short: &str, label: &str) -> Response {
    let t = theme::tokens(ui);
    let galley =
        ui.painter()
            .layout_no_wrap(short.to_owned(), egui::FontId::monospace(11.5), t.text);
    let w = (galley.size().x + 8.0).max(20.0);
    let (rect, mut r) = ui.allocate_exact_size(vec2(w, SMALL_H - 2.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    let state = *on;
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, state, label));
    let (fill, ink) = if state {
        (t.selected, t.accent)
    } else {
        let h = hover::amount(ui, &r);
        (
            hover::fill(ui, &r, Color32::TRANSPARENT, t.hover),
            hover::mix(t.muted, t.text, h),
        )
    };
    ui.painter().rect_filled(rect, 4.0, fill);
    if state {
        ui.painter().rect_stroke(
            rect,
            4.0,
            Stroke::new(1.0, t.accent.gamma_multiply(0.6)),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, ink);
    r
}

/// Accent checkbox (no text). `label` is its accessible name.
pub fn check(ui: &mut egui::Ui, on: &mut bool, label: &str) -> Response {
    let t = theme::tokens(ui);
    let (rect, mut r) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    let state = *on;
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, state, label));
    super::choice::paint_check(ui.painter(), rect, state, &t);
    r
}

/// A small grey tag (`ID`, `123`, a count).
pub fn tag(ui: &mut egui::Ui, t: &Tokens, text: &str) -> Response {
    let galley =
        ui.painter()
            .layout_no_wrap(text.to_owned(), egui::FontId::proportional(11.0), t.muted);
    let (rect, r) = ui.allocate_exact_size(vec2(galley.size().x + 12.0, 18.0), Sense::hover());
    ui.painter().rect_filled(rect, 4.0, t.hover);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, t.muted);
    r
}

/// Borderless chip (status bar): text that highlights on hover; returns its response.
pub fn chip(ui: &mut egui::Ui, text: egui::WidgetText) -> Response {
    let galley = text.into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Body,
    );
    let (rect, r) = ui.allocate_exact_size(galley.size() + vec2(12.0, 4.0), Sense::click());
    let t = theme::tokens(ui);
    let fill = hover::fill(ui, &r, Color32::TRANSPARENT, t.hover);
    ui.painter().rect_filled(rect, 4.0, fill);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, t.text);
    r
}

/// A small chevron for combo boxes (instead of egui's filled triangle).
pub fn combo_icon(ui: &egui::Ui, rect: Rect, _visuals: &egui::style::WidgetVisuals, _open: bool) {
    let t = theme::tokens(ui);
    let r = Rect::from_center_size(rect.center(), vec2(9.0, 9.0));
    paint_icon(ui.painter(), Icon::ChevronDown, r, t.muted);
}

/// Width a right-aligned group used last frame (`default` before the first).
pub fn stored_width(ui: &egui::Ui, id: egui::Id, default: f32) -> f32 {
    ui.data(|d| d.get_temp(id)).unwrap_or(default)
}

/// Remembers the width a right-aligned group used (repaints when it changed).
pub fn remember_width(ui: &egui::Ui, id: egui::Id, used: f32) {
    let old: Option<f32> = ui.data(|d| d.get_temp(id));
    if old.is_none_or(|w| (w - used).abs() > 1.0) {
        ui.data_mut(|d| d.insert_temp(id, used));
        ui.ctx().request_repaint();
    }
}

pub use super::segments::{Segment, segments};
pub use super::split_row::{line_room, split_row};
