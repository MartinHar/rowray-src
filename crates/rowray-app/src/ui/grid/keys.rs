//! Keyboard of the grid and keeping the cursor in view.
//!
//! Arrows move one cell; Page Up / Down one screen; Home / End to the first / last column;
//! Cmd/Ctrl+Home / End (and Cmd+↑ / ↓ on macOS) to the first / last row; Space shows or
//! hides the cell details; Cmd/Ctrl+G opens Go to row. With Shift the moves stretch the
//! selection; Cmd/Ctrl+A selects everything; Esc selects only the cursor's cell.
//! Cmd/Ctrl+C copies the selection as TSV (as spreadsheets do); Cmd/Ctrl+Shift+C copies it
//! as a Markdown table with the column names (for Jira).

use eframe::egui::{self, Key, Modifiers};

use rowray_core::CopyFormat;

use crate::grid::out::CopyAsk;
use crate::grid::selection::{Kind, Mode};
use crate::grid::{GoTo, GridState};

/// The grid takes keys when no text field has them and no menu is open.
pub(super) fn has_keyboard(ctx: &egui::Context) -> bool {
    !ctx.egui_wants_keyboard_input() && !egui::Popup::is_any_open(ctx)
}

/// A cursor move.
#[derive(Debug, Clone, Copy)]
enum Move {
    Rows(i64),
    Cols(i64),
    FirstRow,
    LastRow,
    FirstCol,
    LastCol,
}

pub(super) fn keyboard(
    ctx: &egui::Context,
    grid: &mut GridState,
    page: u64,
    total: u64,
    cols: usize,
) {
    // (move, stretch the selection)
    let mut moves: Vec<(Move, bool)> = Vec::new();
    let mut toggle_detail = false;
    let mut goto = false;
    let mut all = false;
    let mut escape = false;
    let mut copy = None;
    if grid.out.dialog.is_some() {
        return;
    }
    ctx.input_mut(|i| {
        let page = i64::try_from(page).unwrap_or(1);
        let plain: [(Key, Move); 8] = [
            (Key::ArrowUp, Move::Rows(-1)),
            (Key::ArrowDown, Move::Rows(1)),
            (Key::ArrowLeft, Move::Cols(-1)),
            (Key::ArrowRight, Move::Cols(1)),
            (Key::PageUp, Move::Rows(-page)),
            (Key::PageDown, Move::Rows(page)),
            (Key::Home, Move::FirstCol),
            (Key::End, Move::LastCol),
        ];
        let command: [(Key, Move); 4] = [
            (Key::Home, Move::FirstRow),
            (Key::End, Move::LastRow),
            (Key::ArrowUp, Move::FirstRow),
            (Key::ArrowDown, Move::LastRow),
        ];
        // Command keys first, so Cmd+↑ isn't taken as a plain ↑.
        for (key, m) in command {
            while i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, key) {
                moves.push((m, true));
            }
            while i.consume_key(Modifiers::COMMAND, key) {
                moves.push((m, false));
            }
        }
        for (key, m) in plain {
            while i.consume_key(Modifiers::SHIFT, key) {
                moves.push((m, true));
            }
            while i.consume_key(Modifiers::NONE, key) {
                moves.push((m, false));
            }
        }
        toggle_detail = i.consume_key(Modifiers::NONE, Key::Space);
        goto = i.consume_key(Modifiers::COMMAND, Key::G);
        all = i.consume_key(Modifiers::COMMAND, Key::A);
        escape = i.consume_key(Modifiers::NONE, Key::Escape);
        // Cmd/Ctrl+C reaches egui as a Copy event, not as a key.
        if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::C) {
            copy = Some(CopyAsk {
                format: CopyFormat::Markdown,
                headers: true,
            });
        } else if i.events.iter().any(|e| matches!(e, egui::Event::Copy)) {
            copy = Some(CopyAsk {
                format: CopyFormat::Tsv,
                headers: false,
            });
        }
    });
    if copy.is_some() {
        grid.out.ask_copy = copy;
    }
    if all {
        grid.selection.select_all();
    }
    if escape && let Some((r, c)) = grid.cursor {
        grid.selection.click(Kind::Cell, r, c, Mode::Replace);
    }
    if toggle_detail {
        grid.detail_open = !grid.detail_open;
    }
    if goto {
        grid.goto = Some(GoTo {
            focus: true,
            ..GoTo::default()
        });
    }
    if total == 0 || cols == 0 {
        return;
    }
    let last_row = total - 1;
    let last_col = cols - 1;
    for (m, stretch) in moves {
        let (r, c) = grid
            .cursor
            .unwrap_or((grid.scroll.floor().max(0.0) as u64, 0));
        let (r, c) = (r.min(last_row), c.min(last_col));
        let (nr, nc) = match m {
            Move::Rows(d) => (offset(r, d).min(last_row), c),
            Move::Cols(d) => (r, (offset(c as u64, d) as usize).min(last_col)),
            Move::FirstRow => (0, c),
            Move::LastRow => (last_row, c),
            Move::FirstCol => (r, 0),
            Move::LastCol => (r, last_col),
        };
        if stretch {
            if grid.selection.is_empty() {
                grid.selection.click(Kind::Cell, r, c, Mode::Replace);
            }
            grid.selection.click(Kind::Cell, nr, nc, Mode::Extend);
        } else {
            grid.selection.click(Kind::Cell, nr, nc, Mode::Replace);
        }
        grid.cursor = Some((nr, nc));
        grid.scroll_to = Some(nr);
        grid.scroll_to_col = Some(nc);
    }
}

fn offset(v: u64, d: i64) -> u64 {
    if d < 0 {
        v.saturating_sub(d.unsigned_abs())
    } else {
        v.saturating_add(d.unsigned_abs())
    }
}

/// Applies `scroll_to` and `scroll_to_col`. `view_w`: width of the scrolling columns'
/// area; frozen columns are always in view.
pub(super) fn bring_into_view(grid: &mut GridState, full_rows: u64, frozen: usize, view_w: f32) {
    if let Some(r) = grid.scroll_to.take() {
        let r = r as f64;
        if r < grid.scroll {
            grid.scroll = r;
        } else if r + 1.0 > grid.scroll + full_rows as f64 {
            grid.scroll = r + 1.0 - full_rows as f64;
        }
    }
    if let Some(c) = grid.scroll_to_col.take()
        && c >= frozen
    {
        let left = grid.layout.span_width(frozen..c);
        let w = grid.layout.span_width(c..c + 1);
        if left < grid.scroll_x {
            grid.scroll_x = left;
        } else if left + w > grid.scroll_x + view_w {
            grid.scroll_x = left + w - view_w;
        }
    }
}
