//! The grid's own scrollbars (Braceray's pattern): the vertical one works in rows, so its
//! position stays exact for millions of rows; the horizontal one in points.

use eframe::egui::{self, Rect, Role, Sense, pos2, vec2};

/// Thickness of a scrollbar.
pub const SIZE: f32 = 12.0;
/// Accessible name of the vertical scrollbar.
pub const VERTICAL_LABEL: &str = "Rows scrollbar";
/// Accessible name of the horizontal scrollbar.
pub const HORIZONTAL_LABEL: &str = "Columns scrollbar";
/// Shortest thumb.
const MIN_THUMB: f32 = 24.0;

/// Vertical scrollbar in `track`: `scroll` is the top row, `full_rows` rows fit.
pub fn vertical(
    ui: &mut egui::Ui,
    track: Rect,
    scroll: &mut f64,
    total: u64,
    full_rows: u64,
    id: egui::Id,
) {
    if total <= full_rows || track.height() <= 0.0 {
        return;
    }
    let max = total.saturating_sub(full_rows) as f64;
    let r = ui.interact(track, id, Sense::click_and_drag());
    r.widget_info(|| egui::WidgetInfo::labeled(Role::ScrollBar, true, VERTICAL_LABEL));
    let thumb_h =
        (track.height() * full_rows as f32 / total as f32).clamp(MIN_THUMB, track.height());
    let free = (track.height() - thumb_h).max(1.0);
    if let Some(p) = r.interact_pointer_pos()
        && (r.dragged() || r.clicked() || r.is_pointer_button_down_on())
    {
        let f = ((p.y - track.top() - thumb_h / 2.0) / free).clamp(0.0, 1.0);
        *scroll = f64::from(f) * max;
    }
    let f = (scroll.clamp(0.0, max) / max) as f32;
    let thumb = Rect::from_min_size(
        pos2(track.left() + 2.0, track.top() + f * free),
        vec2(SIZE - 4.0, thumb_h),
    );
    paint(ui, &r, thumb);
}

/// Horizontal scrollbar in `track`: `scroll_x` points of `content` wide content, `view`
/// points visible.
pub fn horizontal(
    ui: &mut egui::Ui,
    track: Rect,
    scroll_x: &mut f32,
    content: f32,
    view: f32,
    id: egui::Id,
) {
    if content <= view || track.width() <= 0.0 {
        return;
    }
    let max = content - view;
    let r = ui.interact(track, id, Sense::click_and_drag());
    r.widget_info(|| egui::WidgetInfo::labeled(Role::ScrollBar, true, HORIZONTAL_LABEL));
    let thumb_w = (track.width() * view / content).clamp(MIN_THUMB, track.width());
    let free = (track.width() - thumb_w).max(1.0);
    if let Some(p) = r.interact_pointer_pos()
        && (r.dragged() || r.clicked() || r.is_pointer_button_down_on())
    {
        let f = ((p.x - track.left() - thumb_w / 2.0) / free).clamp(0.0, 1.0);
        *scroll_x = f * max;
    }
    let f = scroll_x.clamp(0.0, max) / max;
    let thumb = Rect::from_min_size(
        pos2(track.left() + f * free, track.top() + 2.0),
        vec2(thumb_w, SIZE - 4.0),
    );
    paint(ui, &r, thumb);
}

fn paint(ui: &egui::Ui, r: &egui::Response, thumb: Rect) {
    let v = ui.visuals();
    let color = if r.hovered() || r.dragged() {
        v.widgets.hovered.fg_stroke.color.gamma_multiply(0.6)
    } else {
        v.widgets.inactive.fg_stroke.color.gamma_multiply(0.35)
    };
    ui.painter().rect_filled(thumb, 4.0, color);
}
