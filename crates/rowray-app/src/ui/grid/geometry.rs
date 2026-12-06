//! Where things are in one frame of the grid: the header, the body, the row-number
//! column, frozen and scrolling columns; the columns on screen; the cell under a point.

use eframe::egui::{self, Rect, pos2, vec2};

use super::fit::number_width;
use super::{Col, HEADER_HEIGHT, scrollbar};
use crate::grid::ColumnLayout;

/// Geometry of one frame.
pub(super) struct Geometry {
    pub(super) rect: Rect,
    pub(super) header: Rect,
    pub(super) body: Rect,
    pub(super) num_w: f32,
    /// Frozen columns actually kept (fewer if they don't fit).
    pub(super) frozen: usize,
    /// Left edge of the scrolling columns.
    pub(super) view_left: f32,
    pub(super) view_w: f32,
    pub(super) scroll_w: f32,
    pub(super) full_rows: u64,
    /// Height of a row.
    pub(super) row_h: f32,
}

pub(super) fn geometry(
    rect: Rect,
    layout: &ColumnLayout,
    total: u64,
    num_char_w: f32,
    row_h: f32,
) -> Geometry {
    let num_w = number_width(total, num_char_w);
    let grid_w = (rect.width() - scrollbar::SIZE).max(0.0);
    let n = layout.visible().len();
    let mut frozen = layout.frozen();
    // Frozen columns that would leave too little room for the rest are let go.
    while frozen > 0 && num_w + layout.span_width(0..frozen) > grid_w - 120.0 {
        frozen -= 1;
    }
    let view_left = rect.left() + num_w + layout.span_width(0..frozen);
    let view_w = (rect.left() + grid_w - view_left).max(0.0);
    let scroll_w = layout.span_width(frozen..n);
    let hbar = scroll_w > view_w;
    let header = Rect::from_min_size(rect.min, vec2(grid_w, HEADER_HEIGHT));
    let body = Rect::from_min_max(
        pos2(rect.left(), header.bottom()),
        pos2(
            rect.left() + grid_w,
            (rect.bottom() - if hbar { scrollbar::SIZE } else { 0.0 }).max(header.bottom()),
        ),
    );
    let full_rows = ((body.height() / row_h).floor() as u64).max(1);
    Geometry {
        rect,
        header,
        body,
        num_w,
        frozen,
        view_left,
        view_w,
        scroll_w,
        full_rows,
        row_h,
    }
}

/// The visible columns that are on screen, frozen ones first.
pub(super) fn on_screen(layout: &ColumnLayout, g: &Geometry, scroll_x: f32) -> Vec<Col> {
    let mut cols = Vec::new();
    let mut x = g.rect.left() + g.num_w;
    for (pos, &id) in layout.visible().iter().enumerate().take(g.frozen) {
        let w = layout.width(id);
        cols.push(Col {
            pos,
            id,
            x,
            w,
            frozen: true,
        });
        x += w;
    }
    let right = g.body.right();
    let mut x = g.view_left - scroll_x;
    for (pos, &id) in layout.visible().iter().enumerate().skip(g.frozen) {
        let w = layout.width(id);
        if x + w > g.view_left && x < right {
            cols.push(Col {
                pos,
                id,
                x,
                w,
                frozen: false,
            });
        }
        x += w;
        if x >= right {
            break;
        }
    }
    cols
}

/// The cell under `p`: (data row, visible column position).
pub(super) fn cell_at(
    p: egui::Pos2,
    g: &Geometry,
    first: u64,
    offset: f32,
    cols: &[Col],
    total: u64,
) -> Option<(u64, usize)> {
    if !g.body.contains(p) {
        return None;
    }
    let k = ((p.y - g.body.top() + offset) / g.row_h).floor().max(0.0) as u64;
    let row = first + k;
    if row >= total {
        return None;
    }
    let frozen_hit = cols
        .iter()
        .find(|c| c.frozen && p.x >= c.x && p.x < c.x + c.w);
    let hit = frozen_hit.or_else(|| {
        cols.iter()
            .find(|c| !c.frozen && p.x >= g.view_left && p.x >= c.x && p.x < c.x + c.w)
    });
    Some((row, hit.map_or(0, |c| c.pos)))
}
