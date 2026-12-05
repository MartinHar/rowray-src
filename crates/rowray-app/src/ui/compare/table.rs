//! The difference table: Row A, Row B and Status stay at the left; then the compared
//! columns. A changed cell shows the old value struck through, then the new one; added and
//! removed rows are tinted and labelled. Only the rows on screen are read from the files.
//! Its own scrollbars work in rows (exact for millions of rows); the difference ruler at
//! the right marks where the differences are and jumps there when clicked.

use eframe::egui::{self, Align2, FontId, Rect, Role, Sense, Stroke, pos2, text::LayoutJob, vec2};
use rowray_core::Record;
use rowray_core::compare::Status;

use super::{read_row, status_colors, status_label};
use crate::compare::{Done, Mark};
use crate::grid::cell::{detail_text, grid_text};
use crate::theme::Tokens;
use crate::ui::format_count;
use crate::ui::grid::scrollbar;

/// Accessible name of the table.
pub const TABLE_LABEL: &str = "Differences";
/// Height of a row and of the header (tests point at rows with them).
pub const ROW_H: f32 = 25.0;
pub const HEADER_H: f32 = 29.0;
const RULER_W: f32 = 14.0;
const PAD: f32 = 8.0;
const FONT: f32 = 12.5;
const NUM_FONT: f32 = 11.5;
const STATUS_W: f32 = 96.0;
/// Rows of A read to size the columns.
const SIZE_SAMPLE: u64 = 100;
/// Most of a value shown in the tooltip.
const TOOLTIP_BYTES: usize = 2000;

struct Geo {
    header: Rect,
    body: Rect,
    num_w: f32,
    view_left: f32,
    view_w: f32,
    content_w: f32,
    full_rows: u64,
}

pub(super) fn draw(ui: &mut egui::Ui, t: &Tokens, done: &mut Done, id: u64) {
    let font = FontId::proportional(FONT);
    let num_font = FontId::monospace(NUM_FONT);
    let mono = FontId::monospace(NUM_FONT + 0.5);
    let char_w = ui.fonts_mut(|f| f.glyph_width(&font, '0')).max(1.0);
    let num_char_w = ui.fonts_mut(|f| f.glyph_width(&num_font, '0')).max(1.0);
    if done.widths.is_empty() {
        done.widths = widths(done, char_w);
    }
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    response.widget_info(|| egui::WidgetInfo::labeled(Role::Table, true, TABLE_LABEL));
    let c = std::sync::Arc::clone(&done.comparison);
    let total = done.view.len();
    let geo = geometry(rect, done, num_char_w);

    input(ui, done, &response, &geo, total);
    let max_scroll = total.saturating_sub(geo.full_rows) as f64;
    let vtrack = Rect::from_min_max(
        pos2(geo.body.right(), geo.body.top()),
        pos2(geo.body.right() + scrollbar::SIZE, geo.body.bottom()),
    );
    scrollbar::vertical(
        ui,
        vtrack,
        &mut done.view.scroll,
        total,
        geo.full_rows,
        egui::Id::unique(("diff-vbar", id)),
    );
    done.view.scroll = done.view.scroll.clamp(0.0, max_scroll.max(0.0));
    if geo.content_w > geo.view_w {
        scrollbar::horizontal(
            ui,
            Rect::from_min_max(
                pos2(geo.view_left, geo.body.bottom()),
                pos2(geo.body.right(), rect.bottom()),
            ),
            &mut done.view.scroll_x,
            geo.content_w,
            geo.view_w,
            egui::Id::unique(("diff-hbar", id)),
        );
    }
    done.view.scroll_x = done
        .view
        .scroll_x
        .clamp(0.0, (geo.content_w - geo.view_w).max(0.0));
    ruler(ui, t, done, &c, rect, &geo, id);

    let painter = ui.painter_at(Rect::from_min_max(rect.min, geo.body.max));
    header(&painter, t, done, &geo, &font);
    if total == 0 {
        painter.text(
            geo.body.center_top() + vec2(0.0, 30.0),
            Align2::CENTER_CENTER,
            "No rows to show with these filters.",
            font.clone(),
            t.muted,
        );
        return;
    }
    let first = done.view.scroll.floor() as u64;
    let offset = ((done.view.scroll - first as f64) as f32) * ROW_H;
    let count = ((geo.body.height() / ROW_H).ceil() as u64 + 1).min(total.saturating_sub(first));
    let hover = response.hover_pos();
    let mut tooltip = None;
    let (mut ra, mut rb) = (Record::default(), Record::default());
    let body = painter.with_clip_rect(geo.body);
    for k in 0..count {
        let pos = first + k;
        let Some(row) = done.view.row(&c, pos).copied() else {
            break;
        };
        let top = geo.body.top() + k as f32 * ROW_H - offset;
        let row_rect =
            Rect::from_min_size(pos2(geo.body.left(), top), vec2(geo.body.width(), ROW_H));
        let (ink, tint) = status_colors(t, row.status());
        if matches!(row.status(), Status::Added | Status::Removed) {
            body.rect_filled(row_rect, 0.0, tint);
            if hover.is_some_and(|h| row_rect.contains(h) && geo.body.contains(h)) {
                tooltip = super::explain::unmatched(done, &row);
            }
        }
        if done.view.cursor == Some(pos) {
            body.rect_filled(row_rect, 0.0, t.selected);
        }
        body.hline(row_rect.x_range(), row_rect.bottom() - 0.5, (1.0, t.gline));
        match row.a() {
            Some(r) => read_row(&done.a.0, &done.a.1, r, &mut ra),
            None => ra = Record::default(),
        }
        match row.b() {
            Some(r) => read_row(&done.b.0, &done.b.1, r, &mut rb),
            None => rb = Record::default(),
        }
        // Frozen: Row A, Row B, Status.
        let y = row_rect.center().y;
        let mut x = geo.body.left();
        for n in [row.a(), row.b()] {
            let text = n.map_or("—".to_owned(), |n| format_count(n + 1));
            body.text(
                pos2(x + geo.num_w - PAD, y),
                Align2::RIGHT_CENTER,
                text,
                num_font.clone(),
                t.muted,
            );
            x += geo.num_w;
        }
        body.text(
            pos2(x + PAD, y),
            Align2::LEFT_CENTER,
            status_label(row.status()),
            font.clone(),
            ink,
        );
        // Compared columns.
        let scroll = painter.with_clip_rect(Rect::from_min_max(
            pos2(geo.view_left, geo.body.top()),
            geo.body.max,
        ));
        let mut cx = geo.view_left - done.view.scroll_x;
        for (k, p) in done.options.columns.pairs.iter().enumerate() {
            let w = done.widths.get(k).copied().unwrap_or(100.0);
            let cell = Rect::from_min_size(pos2(cx, top), vec2(w, ROW_H));
            cx += w;
            if cell.right() < geo.view_left || cell.left() > geo.body.right() {
                continue;
            }
            let max_chars = (w / char_w) as usize + 2;
            let clip = scroll.with_clip_rect(
                cell.shrink2(vec2(PAD / 2.0, 0.0))
                    .intersect(scroll.clip_rect()),
            );
            let (va, vb) = (ra.get(p.a), rb.get(p.b));
            if row.status() == Status::Changed && c.is_changed(&row, k) {
                scroll.rect_filled(cell.shrink(1.0), 2.0, t.changed_bg);
                let mut job = LayoutJob::default();
                let old = grid_text(va.unwrap_or_default(), max_chars);
                let new = grid_text(vb.unwrap_or_default(), max_chars);
                job.append(
                    &old.text,
                    0.0,
                    egui::TextFormat {
                        font_id: cell_font(&old, &font, &mono),
                        color: t.muted,
                        strikethrough: Stroke::new(1.0, t.muted),
                        ..Default::default()
                    },
                );
                job.append(
                    &new.text,
                    6.0,
                    egui::TextFormat {
                        font_id: cell_font(&new, &font, &mono),
                        color: t.text,
                        ..Default::default()
                    },
                );
                let galley = clip.layout_job(job);
                clip.galley(
                    pos2(cell.left() + PAD, y - galley.size().y / 2.0),
                    galley,
                    t.text,
                );
                if hover.is_some_and(|h| cell.contains(h) && geo.body.contains(h)) {
                    let a = detail_text(va.unwrap_or_default(), TOOLTIP_BYTES).0;
                    let b = detail_text(vb.unwrap_or_default(), TOOLTIP_BYTES).0;
                    let missing =
                        |v: Option<&[u8]>| if v.is_none() { " (missing field)" } else { "" };
                    let text = format!("A: {a}{}\nB: {b}{}", missing(va), missing(vb));
                    tooltip = Some((text, true));
                }
            } else {
                let v = vb.or(va).unwrap_or_default();
                let text = grid_text(v, max_chars);
                let f = cell_font(&text, &font, &mono);
                clip.text(
                    pos2(cell.left() + PAD, y),
                    Align2::LEFT_CENTER,
                    text.text,
                    f,
                    t.text,
                );
            }
        }
    }
    if let Some((tip, mono)) = tooltip {
        // Monospace when the text may hold marks only that font has (cell values).
        let text = egui::RichText::new(tip);
        response.on_hover_text_at_pointer(if mono { text.monospace() } else { text });
    }
}

/// Values with marks (line breaks, tabs, control characters) are drawn in monospace: only
/// that font has the marks (as in the main grid).
fn cell_font(text: &crate::grid::cell::CellText, font: &FontId, mono: &FontId) -> FontId {
    if text.marks {
        mono.clone()
    } else {
        font.clone()
    }
}

/// Column widths from the header names and the first rows of A.
fn widths(done: &Done, char_w: f32) -> Vec<f32> {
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

fn geometry(rect: Rect, done: &Done, num_char_w: f32) -> Geo {
    let rows = done.a.1.row_count().max(done.b.1.row_count()).max(1);
    let digits = format_count(rows).chars().count() as f32;
    let num_w = (digits * num_char_w + 2.0 * PAD).max(48.0);
    let grid_w = (rect.width() - scrollbar::SIZE - RULER_W).max(0.0);
    let view_left = rect.left() + 2.0 * num_w + STATUS_W;
    let view_w = (rect.left() + grid_w - view_left).max(0.0);
    let content_w: f32 = done.widths.iter().sum();
    let hbar = content_w > view_w;
    let header = Rect::from_min_size(rect.min, vec2(grid_w, HEADER_H));
    let body = Rect::from_min_max(
        pos2(rect.left(), header.bottom()),
        pos2(
            rect.left() + grid_w,
            (rect.bottom() - if hbar { scrollbar::SIZE } else { 0.0 }).max(header.bottom()),
        ),
    );
    let full_rows = ((body.height() / ROW_H).floor() as u64).max(1);
    Geo {
        header,
        body,
        num_w,
        view_left,
        view_w,
        content_w,
        full_rows,
    }
}

fn header(painter: &egui::Painter, t: &Tokens, done: &Done, geo: &Geo, font: &FontId) {
    painter.rect_filled(geo.header, 0.0, t.head);
    painter.hline(
        geo.header.x_range(),
        geo.header.bottom() - 0.5,
        (1.0, t.line),
    );
    let bold = FontId::new(FONT, crate::fonts::bold_family());
    let y = geo.header.center().y;
    let mut x = geo.header.left();
    for (label, w) in [
        ("Row A", geo.num_w),
        ("Row B", geo.num_w),
        ("Status", STATUS_W),
    ] {
        painter.text(
            pos2(x + PAD, y),
            Align2::LEFT_CENTER,
            label,
            bold.clone(),
            t.muted,
        );
        x += w;
    }
    let clip = painter.with_clip_rect(Rect::from_min_max(
        pos2(geo.view_left, geo.header.top()),
        geo.header.max,
    ));
    let mut cx = geo.view_left - done.view.scroll_x;
    let keys: Vec<usize> = match &done.options.key {
        rowray_core::compare::CompareKey::Columns(k) => k.clone(),
        rowray_core::compare::CompareKey::RowNumber => Vec::new(),
    };
    for k in 0..done.options.columns.pairs.len() {
        let w = done.widths.get(k).copied().unwrap_or(100.0);
        let cell = Rect::from_min_size(pos2(cx, geo.header.top()), vec2(w, HEADER_H));
        cx += w;
        if cell.right() < geo.view_left || cell.left() > geo.header.right() {
            continue;
        }
        let c = clip.with_clip_rect(
            cell.shrink2(vec2(PAD / 2.0, 0.0))
                .intersect(clip.clip_rect()),
        );
        let ignored = done.options.ignored.contains(&k);
        let name = super::results::pair_name(done, k);
        let suffix = if keys.contains(&k) {
            "  key"
        } else if ignored {
            "  ignored"
        } else {
            ""
        };
        let r = c.text(
            pos2(cell.left() + PAD, y),
            Align2::LEFT_CENTER,
            &name,
            bold.clone(),
            if ignored { t.muted } else { t.text },
        );
        if !suffix.is_empty() {
            c.text(
                pos2(r.right(), y),
                Align2::LEFT_CENTER,
                suffix,
                font.clone(),
                t.muted,
            );
        }
        clip.vline(cell.right() - 0.5, cell.y_range(), (1.0, t.gline));
    }
}

/// Wheel, clicks and keys: arrows, Page Up / Down, Home / End, F7 / Shift+F7.
fn input(ui: &egui::Ui, done: &mut Done, response: &egui::Response, geo: &Geo, total: u64) {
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
fn ruler(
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
