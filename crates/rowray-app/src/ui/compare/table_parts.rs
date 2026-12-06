//! Parts of the difference table ([`super::table`]): keys, wheel and clicks, the
//! difference ruler, column widths and the cell font.

use eframe::egui::{self, FontId, Rect, Role, Sense, pos2, vec2};
use rowray_core::Record;

use super::read_row;
use super::table::{Geo, PAD, ROW_H, RULER_W, SIZE_SAMPLE};
use crate::compare::{Done, Mark};
use crate::theme::Tokens;

/// Wheel, clicks and keys: arrows, Page Up / Down, Home / End, F7 / Shift+F7.
pub(super) fn input(
    ui: &egui::Ui,
    done: &mut Done,
    response: &egui::Response,
    geo: &Geo,
    total: u64,
) {
    if ui.rect_contains_pointer(response.rect) {
        let (d, shift) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers.shift));
        if shift && d.x == 0.0 {
            done.view.scroll_x -= d.y;
        } else {
            done.view.scroll -= f64::from(d.y / ROW_H);
            done.view.scroll_x -= d.x;
        }
    }
    if response.clicked()
        && let Some(p) = response.interact_pointer_pos()
        && geo.body.contains(p)
    {
        let offset = ((done.view.scroll - done.view.scroll.floor()) as f32) * ROW_H;
        let k = ((p.y - geo.body.top() + offset) / ROW_H).floor().max(0.0) as u64;
        let pos = done.view.scroll.floor() as u64 + k;
        if pos < total {
            done.view.cursor = Some(pos);
        }
    }
    let ctx = ui.ctx();
    if !ctx.egui_wants_keyboard_input() && !egui::Popup::is_any_open(ctx) && total > 0 {
        let page = geo.full_rows.saturating_sub(1).max(1);
        let cur = done.view.cursor;
        let mut to: Option<u64> = None;
        let mut next: Option<bool> = None;
        ui.input_mut(|i| {
            use egui::{Key, Modifiers};
            // F7 / Shift+F7, and Option (Alt) + Down / Up: no Fn key needed on a Mac.
            if i.consume_key(Modifiers::SHIFT, Key::F7)
                || i.consume_key(Modifiers::ALT, Key::ArrowUp)
            {
                next = Some(false);
            }
            if i.consume_key(Modifiers::NONE, Key::F7)
                || i.consume_key(Modifiers::ALT, Key::ArrowDown)
            {
                next = Some(true);
            }
            let at = cur.unwrap_or(0);
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                to = Some(cur.map_or(0, |c| c + 1));
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                to = Some(at.saturating_sub(1));
            }
            if i.consume_key(Modifiers::NONE, Key::PageDown) {
                to = Some(at + page);
            }
            if i.consume_key(Modifiers::NONE, Key::PageUp) {
                to = Some(at.saturating_sub(page));
            }
            if i.consume_key(Modifiers::COMMAND, Key::ArrowUp)
                || i.consume_key(Modifiers::NONE, Key::Home)
            {
                to = Some(0);
            }
            if i.consume_key(Modifiers::COMMAND, Key::ArrowDown)
                || i.consume_key(Modifiers::NONE, Key::End)
            {
                to = Some(total - 1);
            }
        });
        if let Some(forward) = next
            && let Some(p) = done.view.next_difference(forward)
        {
            to = Some(p);
        }
        if let Some(p) = to {
            done.view.go_to(p.min(total - 1));
        }
    }
    if std::mem::take(&mut done.view.reveal)
        && let Some(c) = done.view.cursor
    {
        let top = done.view.scroll.ceil() as u64;
        if c < top {
            done.view.scroll = c as f64;
        } else if c >= top + geo.full_rows {
            done.view.scroll = (c + 1).saturating_sub(geo.full_rows) as f64;
        }
    }
}

/// The difference ruler: a band per 3 points marked with its strongest difference; a click
/// scrolls there.
pub(super) fn ruler(
    ui: &mut egui::Ui,
    t: &Tokens,
    done: &mut Done,
    c: &rowray_core::compare::Comparison,
    rect: Rect,
    geo: &Geo,
    id: u64,
) {
    let track = Rect::from_min_max(
        pos2(rect.right() - RULER_W, geo.body.top()),
        pos2(rect.right(), geo.body.bottom()),
    );
    let r = ui.interact(track, egui::Id::unique(("diff-ruler", id)), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(Role::ScrollBar, true, "Difference ruler"));
    let p = ui.painter();
    p.rect_filled(track, 0.0, t.panel);
    p.vline(track.left(), track.y_range(), (1.0, t.line));
    let bands = ((track.height() / 3.0) as usize).max(1);
    let total = done.view.len();
    for (k, m) in done.view.ruler(c, bands).iter().enumerate() {
        let Some(m) = m else { continue };
        let color = match m {
            Mark::Changed => t.changed,
            Mark::Added => t.added,
            Mark::Removed => t.removed,
        };
        let y = track.top() + k as f32 * track.height() / bands as f32;
        p.rect_filled(
            Rect::from_min_size(pos2(track.left() + 3.0, y), vec2(RULER_W - 6.0, 3.0)),
            1.0,
            color,
        );
    }
    if r.clicked()
        && let Some(pos) = r.interact_pointer_pos()
    {
        let f = ((pos.y - track.top()) / track.height()).clamp(0.0, 1.0);
        let row = (f64::from(f) * total as f64) as u64;
        done.view.scroll = row.saturating_sub(geo.full_rows / 2) as f64;
    }
}

/// Values with marks (line breaks, tabs, control characters) are drawn in monospace: only
/// that font has the marks (as in the main grid).
pub(super) fn cell_font(
    text: &crate::grid::cell::CellText,
    font: &FontId,
    mono: &FontId,
) -> FontId {
    if text.marks {
        mono.clone()
    } else {
        font.clone()
    }
}

/// Column widths from the header names and the first rows of A.
pub(super) fn widths(done: &Done, char_w: f32) -> Vec<f32> {
    let pairs = &done.options.columns.pairs;
    let mut chars: Vec<usize> = (0..pairs.len())
        .map(|k| super::results::pair_name(done, k).chars().count() + 4)
        .collect();
    let mut rec = Record::default();
    for row in 0..done.a.1.row_count().min(SIZE_SAMPLE) {
        read_row(&done.a.0, &done.a.1, row, &mut rec);
        for (k, p) in pairs.iter().enumerate() {
            let n = rec
                .get(p.a)
                .map_or(0, |v| String::from_utf8_lossy(v).chars().count());
            chars[k] = chars[k].max(n);
        }
    }
    chars
        .iter()
        .map(|&n| (n as f32 * 1.15 * char_w + 2.0 * PAD).clamp(70.0, 320.0))
        .collect()
}
