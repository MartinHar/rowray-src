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
}

/// A macOS-style segmented control (Native Calm): a grey track, the chosen segment raised
/// in white. Each segment is a tab for screen readers. Returns the segment clicked.
pub fn segments(ui: &mut egui::Ui, items: &[Segment<'_>]) -> Option<usize> {
    let t = theme::tokens(ui);
    let font = egui::FontId::proportional(12.5);
    let galleys: Vec<_> = items
        .iter()
        .map(|s| {
            let ink = if s.on { t.text } else { t.muted };
            let g = ui
                .painter()
                .layout_no_wrap(s.label.to_owned(), font.clone(), ink);
            let c = s.count.filter(|&n| n > 0).map(|n| {
                ui.painter().layout_no_wrap(
                    n.to_string(),
                    egui::FontId::proportional(11.0),
                    t.muted,
                )
            });
            (g, c)
        })
        .collect();
    let widths: Vec<f32> = galleys
        .iter()
        .map(|(g, c)| g.size().x + 22.0 + c.as_ref().map_or(0.0, |c| c.size().x + 14.0))
        .collect();
    let total = widths.iter().sum::<f32>() + 4.0;
    let (track, _) = ui.allocate_exact_size(vec2(total, CONTROL_H), Sense::hover());
    ui.painter().rect_filled(track, 7.0, t.hover);
    let mut x = track.left() + 2.0;
    let mut clicked = None;
    for (k, (s, (g, c))) in items.iter().zip(galleys).enumerate() {
        let rect =
            Rect::from_min_size(pos2(x, track.top() + 2.0), vec2(widths[k], CONTROL_H - 4.0));
        x += widths[k];
        let id = ui.scope_id().with(("segment", s.label));
        let r = ui.interact(rect, id, Sense::click());
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, s.on, s.label));
        let p = ui.painter();
        if s.on {
            p.rect(
                rect,
                5.0,
                t.bg,
                Stroke::new(1.0, t.line),
                egui::StrokeKind::Inside,
            );
        } else if r.hovered() {
            p.rect_filled(rect, 5.0, t.line.gamma_multiply(0.5));
        }
        let ink = if s.on { t.text } else { t.muted };
        let gx = rect.left() + 11.0;
        p.galley(pos2(gx, rect.center().y - g.size().y / 2.0), g.clone(), ink);
        if let Some(c) = c {
            let tr = Rect::from_min_size(
                pos2(gx + g.size().x + 5.0, rect.center().y - 8.0),
                vec2(c.size().x + 9.0, 16.0),
            );
            p.rect_filled(tr, 4.0, t.warn_bg);
            p.galley(tr.center() - c.size() / 2.0, c, t.warn);
        }
        if r.on_hover_text(s.tip).clicked() {
            clicked = Some(k);
        }
    }
    clicked
}
