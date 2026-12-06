//! Option rows of the kit (DECISIONS 028): a radio or checkbox, its title and an optional
//! hint right under the title, aligned with it. The whole row is one target, so a click on
//! the text works too, and it reads as one radio button or checkbox to screen readers.

use eframe::egui::{self, Color32, Rect, Sense, Stroke, pos2, vec2};

use crate::theme::{self, Tokens};

/// Width of the mark column (mark and the gap after it).
pub const MARK_W: f32 = 26.0;
/// Size of a mark.
const MARK: f32 = 15.0;
/// Space above and below the text inside a row.
const PAD_Y: f32 = 4.0;

/// The kind of mark at the left of a row.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Radio,
    Check,
    /// No mark, text in line with marked rows (a command in a menu).
    Plain,
}

/// A radio row. Returns the row's response (clicked: choose it).
pub fn radio(ui: &mut egui::Ui, on: bool, title: &str, hint: &str) -> egui::Response {
    let t = theme::tokens(ui);
    row(ui, Mark::Radio, on, title, Some((hint, t.muted)))
}

/// A checkbox row; flips `on` when clicked.
pub fn check(ui: &mut egui::Ui, on: &mut bool, title: &str, hint: &str) -> egui::Response {
    let t = theme::tokens(ui);
    let mut r = row(ui, Mark::Check, *on, title, Some((hint, t.muted)));
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r
}

/// A row with a mark, a title and an optional hint (empty hint: none) in its own colour.
pub fn row(
    ui: &mut egui::Ui,
    mark: Mark,
    on: bool,
    title: &str,
    hint: Option<(&str, Color32)>,
) -> egui::Response {
    let t = theme::tokens(ui);
    let enabled = ui.is_enabled();
    let width = ui.available_width();
    let text_w = (width - MARK_W).max(40.0);
    let p = ui.painter().clone();
    let ink = if enabled { t.text } else { t.muted };
    let title_g = p.layout(
        title.to_owned(),
        egui::FontId::proportional(13.0),
        ink,
        text_w,
    );
    let hint_g = hint.filter(|(h, _)| !h.is_empty()).map(|(h, color)| {
        p.layout(
            h.to_owned(),
            egui::FontId::proportional(11.5),
            color,
            text_w,
        )
    });
    let text_h = title_g.size().y + hint_g.as_ref().map_or(0.0, |g| 2.0 + g.size().y);
    let (rect, r) = ui.allocate_exact_size(vec2(width, text_h + 2.0 * PAD_Y), Sense::click());
    match mark {
        Mark::Radio => r.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, on, title)
        }),
        Mark::Check => {
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, on, title))
        }
        Mark::Plain => {
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, title))
        }
    }
    if enabled {
        let fill = super::hover::fill(ui, &r, Color32::TRANSPARENT, t.hover);
        p.rect_filled(rect.expand2(vec2(6.0, 0.0)), theme::ROUNDING, fill);
    }
    let x = rect.left() + MARK_W;
    let title_top = rect.top() + PAD_Y;
    let first_line = title_g.rows.first().map_or(16.0, |row| row.height());
    let mark_rect = Rect::from_center_size(
        pos2(rect.left() + MARK / 2.0, title_top + first_line / 2.0),
        vec2(MARK, MARK),
    );
    let tt = if enabled { t } else { dimmed(t) };
    match mark {
        Mark::Radio => paint_radio(&p, mark_rect, on, &tt),
        Mark::Check => paint_check(&p, mark_rect, on, &tt),
        Mark::Plain => {}
    }
    let title_h = title_g.size().y;
    p.galley(pos2(x, title_top), title_g, ink);
    if let Some(g) = hint_g {
        p.galley(pos2(x, title_top + title_h + 2.0), g, t.muted);
    }
    r
}

/// A hint line under a custom row (one built with [`check_mark`]), aligned with its title.
pub fn hint_below(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: MARK_W as i8,
            ..Default::default()
        })
        .show(ui, |ui| {
            ui.add_space(-4.0);
            ui.add(egui::Label::new(
                egui::RichText::new(text).size(11.5).color(color),
            ));
        });
}

fn dimmed(t: Tokens) -> Tokens {
    Tokens {
        accent: t.muted,
        ..t
    }
}

/// The radio mark: an accent disc with a white dot when on, a ring when off.
pub fn paint_radio(p: &egui::Painter, rect: Rect, on: bool, t: &Tokens) {
    let c = rect.center();
    let r = rect.width() / 2.0;
    if on {
        p.circle_filled(c, r, t.accent);
        p.circle_filled(c, r * 0.38, t.on_accent);
    } else {
        p.circle_filled(c, r, t.bg);
        p.circle_stroke(c, r - 0.5, Stroke::new(1.0, t.muted));
    }
}

/// The checkbox mark: an accent box with a tick when on, an outline when off.
pub fn paint_check(p: &egui::Painter, rect: Rect, on: bool, t: &Tokens) {
    let b = Rect::from_center_size(rect.center(), vec2(14.0, 14.0));
    if on {
        p.rect_filled(b, 3.0, t.accent);
        let s = Stroke::new(1.8, t.on_accent);
        p.line_segment(
            [
                b.left_center() + vec2(3.0, 0.5),
                pos2(b.center().x - 1.0, b.bottom() - 4.0),
            ],
            s,
        );
        p.line_segment(
            [
                pos2(b.center().x - 1.0, b.bottom() - 4.0),
                b.right_top() + vec2(-3.0, 3.5),
            ],
            s,
        );
    } else {
        p.rect_filled(b, 3.0, t.bg);
        p.rect_stroke(b, 3.0, Stroke::new(1.0, t.muted), egui::StrokeKind::Inside);
    }
}
