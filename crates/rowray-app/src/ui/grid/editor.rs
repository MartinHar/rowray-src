//! Editing cells in the grid (step 20). With the tab's Edit switch on (and the file fully
//! counted): double-click, Enter or F2 edits the cursor's cell, and typing a character
//! starts editing with it. In the editor Enter commits and moves down, Tab right,
//! Shift+Enter / Shift+Tab back, Esc cancels, Alt/Option+Enter puts in a line break.
//! Delete / Backspace clears the selected cells (one undo step); Cmd/Ctrl+Z undoes,
//! Cmd/Ctrl+Shift+Z and Ctrl+Y redo. Values are kept exactly as typed.

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, Rect, pos2, vec2};

use super::{Col, Geometry, PAD, View};
use crate::grid::GridState;
use crate::grid::edit::CellEditor;
use crate::grid::selection::{Kind, Mode};

/// Accessible name of the cell editor.
pub const EDITOR_LABEL: &str = "Cell value";
/// Longest value edited in the grid.
pub const MAX_EDIT_BYTES: usize = 64 << 10;
/// Most cells Delete clears at once.
pub const MAX_CLEAR_CELLS: u64 = super::rows_edit::MAX_CELLS;

/// Where the cursor goes after a commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum After {
    Stay,
    Down,
    Up,
    Right,
    Left,
}

/// Editing is possible now: the switch is on and the full index is there.
pub(super) fn can_edit(grid: &GridState, view: &View<'_>) -> bool {
    grid.edit.on && view.shared.is_some() && grid.edit.bulk.is_none()
}

/// Grid keys of edit mode, before the grid's own (which then don't see them). Only while
/// no editor is open and the grid has the keyboard.
pub(super) fn keys(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>) {
    if !can_edit(grid, view)
        || grid.edit.editor.is_some()
        || grid.out.dialog.is_some()
        || grid.edit.confirm.is_some()
        || grid.edit.rename.is_some()
    {
        return;
    }
    super::rows_edit::keys(ctx, grid, view);
    let (mut open, mut typed, mut clear, mut undo, mut redo) = (false, None, false, false, false);
    ctx.input_mut(|i| {
        redo = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
            || (!cfg!(target_os = "macos") && i.consume_key(Modifiers::CTRL, Key::Y));
        undo = i.consume_key(Modifiers::COMMAND, Key::Z);
        open =
            i.consume_key(Modifiers::NONE, Key::Enter) || i.consume_key(Modifiers::NONE, Key::F2);
        clear = i.consume_key(Modifiers::NONE, Key::Delete)
            || i.consume_key(Modifiers::NONE, Key::Backspace);
        if !open && !i.modifiers.command && !i.modifiers.ctrl {
            let text: String = i
                .events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Text(t) => Some(t.as_str()),
                    _ => None,
                })
                .collect();
            if !text.is_empty() {
                i.events.retain(|e| !matches!(e, egui::Event::Text(_)));
                // Space types a space here, not the details toggle.
                i.consume_key(Modifiers::NONE, Key::Space);
                i.consume_key(Modifiers::SHIFT, Key::Space);
                typed = Some(text);
            }
        }
    });
    if undo {
        undo_redo(grid, view, false);
    } else if redo {
        undo_redo(grid, view, true);
    }
    if clear {
        clear_selection(ctx, grid, view);
    }
    if open || typed.is_some() {
        open_at_cursor(grid, view, typed);
    }
}

/// Opens the editor on the cursor's cell (with `typed` replacing its value).
pub(super) fn open_at_cursor(grid: &mut GridState, view: &View<'_>, typed: Option<String>) {
    let Some((pos, c)) = grid.cursor else {
        return;
    };
    let Some(&column) = grid.layout.visible().get(c) else {
        return;
    };
    let row = grid.file_row(pos);
    if row >= grid.edit.row_count(view.index) {
        return;
    }
    let rows = grid.edit.rows(view.source, view.index);
    let edited = rows.is_changed(row, column);
    let cut = rows
        .source_row(row)
        .is_some_and(|r| crate::grid::row_is_cut(view.index, r));
    if !edited && cut {
        grid.edit.note = Some("This row is too long to edit here.".into());
        return;
    }
    let value = grid
        .cell_bytes(view.source, view.index, pos, column)
        .unwrap_or_default();
    if value.len() > MAX_EDIT_BYTES {
        grid.edit.note = Some(format!(
            "This cell is too long to edit here (over {} KB).",
            MAX_EDIT_BYTES >> 10
        ));
        return;
    }
    let Ok(text) = String::from_utf8(value) else {
        grid.edit.note = Some(
            "This cell holds bytes that aren't valid text; editing it would change them.".into(),
        );
        return;
    };
    grid.edit.note = None;
    grid.edit.editor = Some(CellEditor {
        row,
        column,
        typed: typed.is_some(),
        text: typed.unwrap_or(text),
        focus: true,
    });
}

/// Draws the open editor over its cell and handles its keys. `cols`: the columns on
/// screen; the editor closes (committing) when its cell scrolls away.
pub(super) fn show(
    ui: &mut egui::Ui,
    grid: &mut GridState,
    view: &View<'_>,
    g: &Geometry,
    cols: &[Col],
    first: u64,
    offset: f32,
) {
    let Some(ed) = grid.edit.editor.clone() else {
        return;
    };
    if !can_edit(grid, view) {
        grid.edit.editor = None;
        return;
    }
    let pos = grid.view.position_of(ed.row);
    let col = cols.iter().find(|c| c.id == ed.column);
    let (Some(pos), Some(col)) = (pos, col) else {
        commit(grid, view, After::Stay);
        return;
    };
    let k = pos as f32 - first as f32;
    let top = g.body.top() + k * g.row_h - offset;
    if top < g.body.top() - g.row_h || top > g.body.bottom() {
        commit(grid, view, After::Stay);
        return;
    }
    let lines = ed.text.lines().count().clamp(1, 6) as f32;
    let rect = Rect::from_min_size(
        pos2(col.x, top),
        vec2(col.w.max(140.0), g.row_h.max(lines * 16.0 + 8.0)),
    )
    .intersect(g.body.expand2(vec2(0.0, g.row_h * 5.0)));

    let id = egui::Id::unique(("cell-editor", view.file_id));
    let has_focus = ui.memory(|m| m.has_focus(id));
    let mut after = None;
    let mut cancel = false;
    if has_focus {
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                cancel = true;
            } else if i.consume_key(Modifiers::SHIFT, Key::Enter) {
                after = Some(After::Up);
            } else if i.consume_key(Modifiers::NONE, Key::Enter) {
                after = Some(After::Down);
            } else if i.consume_key(Modifiers::SHIFT, Key::Tab) {
                after = Some(After::Left);
            } else if i.consume_key(Modifiers::NONE, Key::Tab) {
                after = Some(After::Right);
            }
        });
    }
    let t = crate::theme::tokens(ui);
    let mut text = ed.text.clone();
    let resp = ui
        .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            egui::Frame::new()
                .fill(t.panel)
                .stroke((2.0, t.accent))
                .show(ui, |ui| {
                    ui.add_sized(
                        rect.size() - vec2(4.0, 4.0),
                        egui::TextEdit::multiline(&mut text)
                            .id(id)
                            .frame(egui::Frame::NONE)
                            .margin(egui::Margin::symmetric(PAD as i8 - 2, 4))
                            .return_key(KeyboardShortcut::new(Modifiers::ALT, Key::Enter))
                            .cursor_at_end(ed.typed),
                    )
                })
                .inner
        })
        .inner;
    resp.widget_info(|| {
        egui::WidgetInfo::text_edit(true, ed.text.as_str(), text.as_str(), EDITOR_LABEL)
    });
    if let Some(e) = &mut grid.edit.editor {
        e.text = text;
        if e.focus {
            resp.request_focus();
            e.focus = false;
            if !e.typed {
                select_all(ui, id, &e.text);
            }
            return;
        }
    }
    if cancel {
        grid.edit.editor = None;
        return;
    }
    if let Some(a) = after {
        commit(grid, view, a);
    } else if resp.lost_focus() {
        commit(grid, view, After::Stay);
    }
}

/// Selects the whole value (as a spreadsheet does on F2/Enter, so typing replaces it).
fn select_all(ui: &egui::Ui, id: egui::Id, text: &str) {
    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
        let end = egui::text::CCursor::new(text.chars().count());
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                end,
            )));
        state.store(ui.ctx(), id);
    }
}

/// Puts the editor's value in its cell (one undo step) and moves the cursor.
fn commit(grid: &mut GridState, view: &View<'_>, after: After) {
    let Some(ed) = grid.edit.editor.take() else {
        return;
    };
    if grid.edit.set_cells(
        view.source,
        view.index,
        [(ed.row, ed.column, ed.text.into_bytes())],
    ) {
        grid.share_edits();
    }
    let total = grid.row_total(view.index);
    let cols = grid.layout.visible().len();
    let Some((r, c)) = grid.cursor.filter(|_| after != After::Stay) else {
        return;
    };
    let (r, c) = match after {
        After::Stay | After::Down => ((r + 1).min(total.saturating_sub(1)), c),
        After::Up => (r.saturating_sub(1), c),
        After::Right => (r, (c + 1).min(cols.saturating_sub(1))),
        After::Left => (r, c.saturating_sub(1)),
    };
    move_to(grid, r, c);
}

fn move_to(grid: &mut GridState, r: u64, c: usize) {
    grid.selection.click(Kind::Cell, r, c, Mode::Replace);
    grid.cursor = Some((r, c));
    grid.scroll_to = Some(r);
    grid.scroll_to_col = Some(c);
}

/// Empties the selected cells, as one undo step (on a worker when many).
fn clear_selection(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>) {
    let Some(shared) = view.shared else {
        return;
    };
    let total = grid.row_total(view.index);
    let blocks = grid.selection.blocks(grid.layout.visible(), total);
    let cells: u64 = blocks
        .iter()
        .map(|b| (b.rows.end - b.rows.start).saturating_mul(b.fields.len() as u64))
        .sum();
    if cells == 0 {
        return;
    }
    if cells > MAX_CLEAR_CELLS {
        grid.edit.note = Some(format!(
            "Select at most {} cells to clear them.",
            crate::ui::format_count(MAX_CLEAR_CELLS)
        ));
        return;
    }
    let mut set = Vec::new();
    for b in &blocks {
        for pos in b.rows.clone() {
            let row = grid.file_row(pos);
            for &field in &b.fields {
                set.push((row, field, Box::default()));
            }
        }
    }
    let change = crate::grid::edit::Change {
        insert: None,
        cells: set,
    };
    crate::grid::bulk::apply(ctx, grid, shared, change, "Clearing cells");
}

/// Undoes or redoes a step and puts the cursor on its first cell (if it is shown).
fn undo_redo(grid: &mut GridState, view: &View<'_>, redo: bool) {
    let applied = if redo {
        grid.edit.redo(view.source, view.index)
    } else {
        grid.edit.undo(view.source, view.index)
    };
    let Some(applied) = applied else {
        return;
    };
    match &applied.rows {
        Some((change, forward)) => grid.follow_rows(change, *forward),
        None => grid.share_edits(),
    }
    if let Some(moved) = &applied.columns {
        grid.follow_columns(&moved.map, moved.count);
    }
    let Some((row, field)) = applied.first else {
        return;
    };
    let pos = grid.view.position_of(row);
    let col = match field {
        Some(f) => grid.layout.visible().iter().position(|&id| id == f),
        None => Some(grid.cursor.map_or(0, |(_, c)| c)),
    };
    if let (Some(r), Some(c)) = (pos, col) {
        move_to(grid, r, c);
    }
}

/// Double-click on a cell in edit mode: edit it (the cursor is already on it).
pub(super) fn double_click(grid: &mut GridState, view: &View<'_>) -> bool {
    if !can_edit(grid, view) {
        return false;
    }
    open_at_cursor(grid, view, None);
    true
}
