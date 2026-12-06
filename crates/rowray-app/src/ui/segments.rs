//! The segmented control of the kit ([`super::kit`]): View / Compare / Checks, Side by
//! side / One table, number formats.

use eframe::egui::{self, Rect, Sense, Stroke, pos2, vec2};

use super::kit::CONTROL_H;
use crate::theme;

/// One segment of [`segments`].
pub struct Segment<'a> {
    pub label: &'a str,
    pub on: bool,
    pub tip: &'a str,
    /// A count shown in a small tag after the label (`None` or 0: none).
    pub count: Option<usize>,
    /// Can be clicked (a mode not built yet shows greyed, DECISIONS 026).
    pub enabled: bool,
}

/// The segmented control of the mockup (`.seg`): a bordered box, segments divided by thin
/// lines, the chosen one filled with the accent. Each segment is a tab for screen readers.
/// Returns the segment clicked.
pub fn segments(ui: &mut egui::Ui, items: &[Segment<'_>]) -> Option<usize> {
    let t = theme::tokens(ui);
    let font = egui::FontId::proportional(12.5);
    let galleys: Vec<_> = items
        .iter()
        .map(|s| {
            let g = ui.painter().layout_no_wrap(
                s.label.to_owned(),
                font.clone(),
                egui::Color32::PLACEHOLDER,
            );
            let c = s.count.filter(|&n| n > 0).map(|n| {
                ui.painter()
                    .layout_no_wrap(n.to_string(), egui::FontId::proportional(11.0), t.warn)
            });
            (g, c)
        })
        .collect();
    let widths: Vec<f32> = galleys
        .iter()
        .map(|(g, c)| g.size().x + 20.0 + c.as_ref().map_or(0.0, |c| c.size().x + 14.0))
        .collect();
    let total = widths.iter().sum::<f32>() + 2.0;
    let (track, _) = ui.allocate_exact_size(vec2(total, CONTROL_H), Sense::hover());
    let radius = f32::from(theme::ROUNDING) + 1.0;
    ui.painter().rect_filled(track, radius, t.bg);
    let mut x = track.left() + 1.0;
    let mut clicked = None;
    let last = items.len().saturating_sub(1);
    for (k, (s, (g, c))) in items.iter().zip(galleys).enumerate() {
        let rect =
            Rect::from_min_size(pos2(x, track.top() + 1.0), vec2(widths[k], CONTROL_H - 2.0));
        x += widths[k];
        let id = ui.scope_id().with(("segment", s.label));
        let sense = if s.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let r = ui.interact(rect, id, sense);
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, s.enabled, s.on, s.label));
        let p = ui.painter();
        let corners = egui::CornerRadius {
            nw: if k == 0 { radius as u8 - 1 } else { 0 },
            sw: if k == 0 { radius as u8 - 1 } else { 0 },
            ne: if k == last { radius as u8 - 1 } else { 0 },
            se: if k == last { radius as u8 - 1 } else { 0 },
        };
        if s.on {
            p.rect_filled(rect, corners, t.accent);
        } else if s.enabled {
            let fill = crate::ui::hover::fill(ui, &r, egui::Color32::TRANSPARENT, t.hover);
            ui.painter().rect_filled(rect, corners, fill);
        }
        if k > 0 {
            p.vline(rect.left(), rect.y_range(), Stroke::new(1.0, t.line));
        }
        let ink = match (s.on, s.enabled) {
            (true, _) => t.on_accent,
            (false, true) => t.text,
            (false, false) => t.muted,
        };
        let gx = rect.left() + 10.0;
        p.galley(pos2(gx, rect.center().y - g.size().y / 2.0), g.clone(), ink);
        if let Some(c) = c {
            let tr = Rect::from_min_size(
                pos2(gx + g.size().x + 5.0, rect.center().y - 8.0),
                vec2(c.size().x + 9.0, 16.0),
            );
            p.rect_filled(tr, 4.0, t.warn_bg);
            p.galley(tr.center() - c.size() / 2.0, c, t.warn);
        }
        let r = r.on_hover_text(s.tip);
        if s.enabled && r.clicked() {
            clicked = Some(k);
        }
    }
    ui.painter().rect_stroke(
        track,
        radius,
        Stroke::new(1.0, t.line),
        egui::StrokeKind::Inside,
    );
    clicked
}
