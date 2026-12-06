//! Square icon buttons for a narrow toolbar (DECISIONS 029): the same look as the kit's
//! bordered and accent buttons without the text. The text stays the accessible name and
//! the start of the tooltip, and a count shows as a small tag.

use crate::ui::hover;
use eframe::egui::{self, Rect, Response, Sense, Stroke, pos2, vec2};

use crate::theme;
use crate::ui::kit::{self, CONTROL_H, Icon};

/// Size of the icon inside.
const ICON: f32 = 14.0;

/// A bordered icon button (Filter, Sort): `selected` fills it like a pressed toggle;
/// `count` (when over 0) shows at the right of the icon.
pub fn button(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    count: Option<usize>,
    selected: bool,
) -> Response {
    paint(ui, icon, label, count.filter(|&n| n > 0), selected, false)
}

/// The accent-filled icon button (the main action).
pub fn primary(ui: &mut egui::Ui, icon: Icon, label: &str) -> Response {
    paint(ui, icon, label, None, false, true)
}

fn paint(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    count: Option<usize>,
    selected: bool,
    primary: bool,
) -> Response {
    let t = theme::tokens(ui);
    let count_g = count.map(|n| {
        ui.painter()
            .layout_no_wrap(n.to_string(), egui::FontId::proportional(11.0), t.muted)
    });
    let w = CONTROL_H + count_g.as_ref().map_or(0.0, |g| g.size().x + 8.0);
    let (rect, r) = ui.allocate_exact_size(vec2(w, CONTROL_H), Sense::click());
    let enabled = ui.is_enabled();
    r.widget_info(|| {
        let mut info = egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, label);
        info.current_text_value = count.map(|n| n.to_string());
        info
    });
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let (fill, stroke, ink) = if primary {
            let toward = if t.dark {
                egui::Color32::WHITE
            } else {
                egui::Color32::BLACK
            };
            let fill = hover::fill(ui, &r, t.accent, hover::mix(t.accent, toward, 0.12));
            (fill, Stroke::NONE, t.on_accent)
        } else if selected {
            (t.selected, Stroke::new(1.0, t.accent), t.text)
        } else {
            (
                hover::fill(ui, &r, t.bg, t.hover),
                Stroke::new(1.0, t.line),
                t.text,
            )
        };
        p.rect(
            rect,
            theme::ROUNDING,
            fill,
            stroke,
            egui::StrokeKind::Inside,
        );
        let ir = Rect::from_center_size(
            pos2(rect.left() + CONTROL_H / 2.0, rect.center().y),
            vec2(ICON, ICON),
        );
        kit::paint_icon(p, icon, ir, ink);
        if let Some(g) = count_g {
            p.galley(
                pos2(
                    rect.left() + CONTROL_H - 4.0,
                    rect.center().y - g.size().y / 2.0,
                ),
                g,
                t.muted,
            );
        }
    }
    r
}
