//! The difference table: Row A, Row B and Status stay at the left; then the compared
//! columns, in one of two arrangements (DECISIONS 025):
//! - **One table**: a changed cell shows the old value struck through, then the new one.
//! - **Side by side**: A's columns in the left pane, B's in the right, scrolled together;
//!   a changed cell is tinted in both, the missing half of an added or removed row is empty.
//!
//! Added and removed rows are tinted and labelled. Only the rows on screen are read from the
//! files. Its own scrollbars work in rows (exact for millions of rows); the difference
//! ruler at the right marks where the differences are and jumps there when clicked
//! ([`super::table_parts`]).

use eframe::egui::{self, Align2, FontId, Rect, Role, Sense, Stroke, pos2, text::LayoutJob, vec2};
use rowray_core::Record;
use rowray_core::compare::{Comparison, DiffRow, Status};

use super::table_parts::{cell_font, fit_widths, grips, input, ruler};
use super::{read_row, status_colors, status_label};
use crate::compare::Done;
use crate::grid::cell::{detail_text, grid_text};
use crate::theme::Tokens;
use crate::ui::format_count;
use crate::ui::grid::scrollbar;

/// Accessible name of the table.
pub const TABLE_LABEL: &str = "Differences";
/// Height of a row and of the header (tests point at rows with them).
pub const ROW_H: f32 = 25.0;
pub const HEADER_H: f32 = 29.0;
pub(super) const RULER_W: f32 = 14.0;
pub(super) const PAD: f32 = 8.0;
const FONT: f32 = 12.5;
const NUM_FONT: f32 = 11.5;
const STATUS_W: f32 = 96.0;
/// Gap between the A and B panes (side by side).
const DIVIDER: f32 = 3.0;
/// Width of the A / B tag at the start of a pane's header.
const PANE_TAG_W: f32 = 26.0;
/// Rows of A read to size the columns.
pub(super) const SIZE_SAMPLE: u64 = 100;
/// Most of a value shown in the tooltip.
const TOOLTIP_BYTES: usize = 2000;

/// Which file a pane shows (side by side), or both (one table).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    Both,
    A,
    B,
}

/// Geometry of one frame.
pub(super) struct Geo {
    pub(super) header: Rect,
    pub(super) body: Rect,
    num_w: f32,
    /// Left edge of the compared columns.
    view_left: f32,
    /// The panes: (left edge, width, side).
    pub(super) panes: Vec<(f32, f32, Side)>,
    /// Width of all compared columns (one pane's content).
    content_w: f32,
    pub(super) full_rows: u64,
}

/// Room at the start of a side-by-side pane for its A or B tag.
pub(super) fn gutter(side: Side) -> f32 {
    if side == Side::Both { 0.0 } else { PANE_TAG_W }
}

/// What a row's cells are drawn with.
struct Ctx<'a> {
    t: &'a Tokens,
    done: &'a Done,
    c: &'a Comparison,
    font: &'a FontId,
    mono: &'a FontId,
    char_w: f32,
    hover: Option<egui::Pos2>,
}

pub(super) fn draw(ui: &mut egui::Ui, t: &Tokens, done: &mut Done, id: u64, side_by_side: bool) {
    let font = FontId::proportional(FONT);
    let num_font = FontId::monospace(NUM_FONT);
    let mono = FontId::monospace(NUM_FONT + 0.5);
    let char_w = ui.fonts_mut(|f| f.glyph_width(&font, '0')).max(1.0);
    let num_char_w = ui.fonts_mut(|f| f.glyph_width(&num_font, '0')).max(1.0);
    if done.widths.is_empty() {
        done.widths = fit_widths(done, char_w, 0);
    }
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    response.widget_info(|| egui::WidgetInfo::labeled(Role::Table, true, TABLE_LABEL));
    let c = std::sync::Arc::clone(&done.comparison);
    let total = done.view.len();
    let geo = geometry(rect, done, num_char_w, side_by_side);

    grips(ui, done, &geo, char_w, id);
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
    let pane_w = geo.panes.first().map_or(0.0, |p| p.1 - gutter(p.2));
    if geo.content_w > pane_w {
        scrollbar::horizontal(
            ui,
            Rect::from_min_max(
                pos2(geo.view_left, geo.body.bottom()),
                pos2(geo.body.right(), rect.bottom()),
            ),
            &mut done.view.scroll_x,
            geo.content_w,
            pane_w,
            egui::Id::unique(("diff-hbar", id)),
        );
    }
    done.view.scroll_x = done
        .view
        .scroll_x
        .clamp(0.0, (geo.content_w - pane_w).max(0.0));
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
    let cx = Ctx {
        t,
        done,
        c: &c,
        font: &font,
        mono: &mono,
        char_w,
        hover: hover.filter(|h| geo.body.contains(*h)),
    };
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
            if cx.hover.is_some_and(|h| row_rect.contains(h)) {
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
        for &(left, w, side) in &geo.panes {
            let pane = painter.with_clip_rect(Rect::from_min_max(
                pos2(left, geo.body.top()),
                pos2(left + w, geo.body.bottom()),
            ));
            let tip = cells(&pane, &cx, &row, (&ra, &rb), left, top, side);
            tooltip = tip.or(tooltip);
        }
    }
    if side_by_side && let Some(&(left, _, _)) = geo.panes.get(1) {
        painter.rect_filled(
            Rect::from_min_max(
                pos2(left - DIVIDER, geo.header.top()),
                pos2(left, geo.body.bottom()),
            ),
            0.0,
            t.line,
        );
    }
    if let Some((tip, mono)) = tooltip {
        // Monospace when the text may hold marks only that font has (cell values).
        let text = egui::RichText::new(tip);
        response.on_hover_text_at_pointer(if mono { text.monospace() } else { text });
    }
}

/// The compared cells of one row in one pane; returns a tooltip for the cell under the
/// pointer.
fn cells(
    pane: &egui::Painter,
    cx: &Ctx<'_>,
    row: &DiffRow,
    (ra, rb): (&Record, &Record),
    left: f32,
    top: f32,
    side: Side,
) -> Option<(String, bool)> {
    let (t, done) = (cx.t, cx.done);
    let mut tooltip = None;
    let y = top + ROW_H / 2.0;
    let mut x = left + gutter(side) - done.view.scroll_x;
    let clip_rect = Rect::from_min_max(
        pos2(left + gutter(side), pane.clip_rect().top()),
        pane.clip_rect().max,
    )
    .intersect(pane.clip_rect());
    for (k, p) in done.options.columns.pairs.iter().enumerate() {
        let w = done.widths.get(k).copied().unwrap_or(100.0);
        let cell = Rect::from_min_size(pos2(x, top), vec2(w, ROW_H));
        x += w;
        if cell.right() < clip_rect.left() || cell.left() > clip_rect.right() {
            continue;
        }
        let max_chars = (w / cx.char_w) as usize + 2;
        let clip = pane.with_clip_rect(cell.shrink2(vec2(PAD / 2.0, 0.0)).intersect(clip_rect));
        let (va, vb) = (ra.get(p.a), rb.get(p.b));
        let changed = row.status() == Status::Changed && cx.c.is_changed(row, k);
        let hovered = cx
            .hover
            .is_some_and(|h| cell.contains(h) && clip_rect.contains(h));
        if changed {
            pane.rect_filled(cell.shrink(1.0), 2.0, t.changed_bg);
            if hovered {
                let a = detail_text(va.unwrap_or_default(), TOOLTIP_BYTES).0;
                let b = detail_text(vb.unwrap_or_default(), TOOLTIP_BYTES).0;
                let missing = |v: Option<&[u8]>| if v.is_none() { " (missing field)" } else { "" };
                tooltip = Some((
                    format!("A: {a}{}\nB: {b}{}", missing(va), missing(vb)),
                    true,
                ));
            }
        }
        let value = match side {
            Side::A => row.a().map(|_| va.unwrap_or_default()),
            Side::B => row.b().map(|_| vb.unwrap_or_default()),
            Side::Both if changed => {
                old_new(&clip, cx, va, vb, cell.left() + PAD, y, max_chars);
                continue;
            }
            Side::Both => Some(vb.or(va).unwrap_or_default()),
        };
        let Some(v) = value else { continue };
        let text = grid_text(v, max_chars);
        let f = cell_font(&text, cx.font, cx.mono);
        let ink = if changed && side == Side::A {
            t.muted
        } else {
            t.text
        };
        clip.text(
            pos2(cell.left() + PAD, y),
            Align2::LEFT_CENTER,
            text.text,
            f,
            ink,
        );
    }
    tooltip
}

/// The old value struck through, then the new one (one table).
fn old_new(
    clip: &egui::Painter,
    cx: &Ctx<'_>,
    va: Option<&[u8]>,
    vb: Option<&[u8]>,
    x: f32,
    y: f32,
    max_chars: usize,
) {
    let t = cx.t;
    let mut job = LayoutJob::default();
    let old = grid_text(va.unwrap_or_default(), max_chars);
    let new = grid_text(vb.unwrap_or_default(), max_chars);
    job.append(
        &old.text,
        0.0,
        egui::TextFormat {
            font_id: cell_font(&old, cx.font, cx.mono),
            color: t.muted,
            strikethrough: Stroke::new(1.0, t.muted),
            ..Default::default()
        },
    );
    job.append(
        &new.text,
        6.0,
        egui::TextFormat {
            font_id: cell_font(&new, cx.font, cx.mono),
            color: t.text,
            ..Default::default()
        },
    );
    let galley = clip.layout_job(job);
    clip.galley(pos2(x, y - galley.size().y / 2.0), galley, t.text);
}

fn geometry(rect: Rect, done: &Done, num_char_w: f32, side_by_side: bool) -> Geo {
    let rows = done.a.1.row_count().max(done.b.1.row_count()).max(1);
    let digits = format_count(rows).chars().count() as f32;
    let num_w = (digits * num_char_w + 2.0 * PAD).max(48.0);
    let grid_w = (rect.width() - scrollbar::SIZE - RULER_W).max(0.0);
    let view_left = rect.left() + 2.0 * num_w + STATUS_W;
    let view_w = (rect.left() + grid_w - view_left).max(0.0);
    let panes = if side_by_side {
        let w = ((view_w - DIVIDER) / 2.0).max(0.0);
        vec![
            (view_left, w, Side::A),
            (view_left + w + DIVIDER, w, Side::B),
        ]
    } else {
        vec![(view_left, view_w, Side::Both)]
    };
    let content_w: f32 = done.widths.iter().sum();
    let hbar = panes.first().is_some_and(|p| content_w > p.1 - gutter(p.2));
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
        panes,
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
    let keys: Vec<usize> = match &done.options.key {
        rowray_core::compare::CompareKey::Columns(k) => k.clone(),
        rowray_core::compare::CompareKey::RowNumber => Vec::new(),
    };
    for &(left, w, side) in &geo.panes {
        let pane_rect = Rect::from_min_max(
            pos2(left, geo.header.top()),
            pos2(left + w, geo.header.bottom()),
        );
        // Side by side: an A or B tag at the pane's start; the names scroll under it.
        let tag = match side {
            Side::A => Some("A"),
            Side::B => Some("B"),
            Side::Both => None,
        };
        let names_left = left + gutter(side);
        let clip = painter.with_clip_rect(
            Rect::from_min_max(pos2(names_left, pane_rect.top()), pane_rect.max)
                .intersect(painter.clip_rect()),
        );
        let mut cx = names_left - done.view.scroll_x;
        for k in 0..done.options.columns.pairs.len() {
            let cw = done.widths.get(k).copied().unwrap_or(100.0);
            let cell = Rect::from_min_size(pos2(cx, geo.header.top()), vec2(cw, HEADER_H));
            cx += cw;
            if cell.right() < names_left || cell.left() > pane_rect.right() {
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
        if let Some(tag) = tag {
            let r = Rect::from_center_size(
                pos2(left + PANE_TAG_W / 2.0, y),
                vec2(PANE_TAG_W - 8.0, 18.0),
            );
            painter.rect_filled(r, 4.0, t.selected);
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                tag,
                bold.clone(),
                t.accent,
            );
        }
    }
}
