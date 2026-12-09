//! Edit mode on rows and blocks of cells (step 21): insert, duplicate and delete rows,
//! paste, fill down; their shortcuts, menu items and questions. Each is one undo step;
//! big ones run on a worker (`grid::bulk`).

use eframe::egui::{self, Key, Modifiers};
use rowray_core::edit::{CellSet, MAX_ROWS, empty_line, encode_fields, parse_paste};
use rowray_core::{FieldParser, Record};

use super::View;
use crate::grid::GridState;
use crate::grid::bulk;
use crate::grid::edit::{CONFIRM_ROWS, Change, Confirm};
use crate::grid::selection::{Kind, Mode};
use crate::ui::{dialog, format_count, kit};

/// Menu items and buttons.
pub const INSERT_ABOVE: &str = "Insert row above";
pub const INSERT_BELOW: &str = "Insert row below";
pub const DUPLICATE: &str = "Duplicate rows";
pub const DELETE_ROWS: &str = "Delete rows";
pub const FILL_DOWN: &str = "Fill down";
pub const FIND_REPLACE: &str = "Find and replace…";
pub const DELETE: &str = "Delete";
pub const ADD_AND_PASTE: &str = "Add rows and paste";
pub const CANCEL: &str = "Cancel";

/// Most rows one insert or duplicate adds.
pub const MAX_NEW_ROWS: u64 = 100_000;

/// Most cells one paste, fill or clear sets.
pub const MAX_CELLS: u64 = 1_000_000;

/// The commands, from keys or the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RowCommand {
    InsertAbove,
    InsertBelow,
    Duplicate,
    Delete,
    FillDown,
    Replace,
}

/// The shortcuts of edit mode for rows, paste and fill (before the grid's own keys).
pub(super) fn keys(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>) {
    let cmd = Modifiers::COMMAND;
    let mut command = None;
    let mut pasted = None;
    ctx.input_mut(|i| {
        if i.consume_key(cmd | Modifiers::SHIFT, Key::Equals)
            || i.consume_key(cmd | Modifiers::SHIFT, Key::Plus)
            || i.consume_key(cmd, Key::Plus)
        {
            command = Some(RowCommand::InsertAbove);
        } else if i.consume_key(cmd, Key::Minus) {
            command = Some(RowCommand::Delete);
        } else if i.consume_key(cmd | Modifiers::SHIFT, Key::D) {
            command = Some(RowCommand::Duplicate);
        } else if i.consume_key(cmd, Key::D) {
            command = Some(RowCommand::FillDown);
        }
        let mut text = None;
        i.events.retain(|e| match e {
            egui::Event::Paste(t) => {
                text = Some(t.clone());
                false
            }
            _ => true,
        });
        pasted = text;
    });
    if let Some(c) = command {
        run(ctx, grid, view, c);
    }
    if let Some(text) = pasted {
        paste(ctx, grid, view, &text);
    }
}

/// The edit items of the cells' right-click menu.
pub(super) fn menu_items(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    let ctx = ui.ctx().clone();
    let keys = |m, k| ctx.format_shortcut(&egui::KeyboardShortcut::new(m, k));
    let cmd = Modifiers::COMMAND;
    let shift = Modifiers::SHIFT;
    let items = [
        (
            INSERT_ABOVE,
            keys(cmd | shift, Key::Equals),
            RowCommand::InsertAbove,
        ),
        (INSERT_BELOW, String::new(), RowCommand::InsertBelow),
        (DUPLICATE, keys(cmd | shift, Key::D), RowCommand::Duplicate),
        (DELETE_ROWS, keys(cmd, Key::Minus), RowCommand::Delete),
        (FILL_DOWN, keys(cmd, Key::D), RowCommand::FillDown),
        (
            FIND_REPLACE,
            ctx.format_shortcut(&super::replace::shortcut()),
            RowCommand::Replace,
        ),
    ];
    for (label, shortcut, command) in items {
        if ui
            .add(egui::Button::new(label).shortcut_text(shortcut))
            .clicked()
        {
            run(&ctx, grid, view, command);
            ui.close();
        }
    }
}

pub(super) fn run(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>, c: RowCommand) {
    if view.index.row_count() >= MAX_ROWS {
        grid.edit.note = Some("This file has too many rows to add or delete rows.".into());
        return;
    }
    match c {
        RowCommand::InsertAbove => insert(ctx, grid, view, false),
        RowCommand::InsertBelow => insert(ctx, grid, view, true),
        RowCommand::Duplicate => duplicate(ctx, grid, view),
        RowCommand::Delete => delete(grid, view),
        RowCommand::FillDown => fill_down(ctx, grid, view),
        RowCommand::Replace => super::replace::open(grid),
    }
}

/// Grid positions of the selected rows (or the cursor's), in view order.
fn selected_positions(grid: &GridState, view: &View<'_>) -> Vec<u64> {
    let total = grid.row_total(view.index);
    let mut pos: Vec<u64> = grid
        .selection
        .blocks(grid.layout.visible(), total)
        .iter()
        .flat_map(|b| b.rows.clone())
        .collect();
    if pos.is_empty()
        && let Some((r, _)) = grid.cursor
        && r < total
    {
        pos.push(r);
    }
    pos.sort_unstable();
    pos.dedup();
    pos
}

/// Puts the cursor on logical row `row` (if shown), keeping the column.
fn go_to(grid: &mut GridState, row: u64) {
    let Some(pos) = grid.view.position_of(row) else {
        return;
    };
    let col = grid.cursor.map_or(0, |(_, c)| c);
    grid.selection.click(Kind::Row, pos, col, Mode::Replace);
    grid.cursor = Some((pos, col));
    grid.scroll_to = Some(pos);
}

fn insert(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>, below: bool) {
    let Some(shared) = view.shared else {
        return;
    };
    let pos = selected_positions(grid, view);
    let count = (pos.len() as u64).clamp(1, MAX_NEW_ROWS);
    let logical = grid.edit.row_count(view.index);
    let at = match (pos.first(), pos.last(), below) {
        (Some(&first), _, false) => grid.file_row(first),
        (_, Some(&last), true) => grid.file_row(last).saturating_add(1),
        _ => logical,
    }
    .min(logical);
    let fields = usize::try_from(view.index.expected_fields()).unwrap_or(1);
    let line = empty_line(fields, view.source.dialect().delimiter);
    let change = Change {
        insert: Some((at, vec![line; count as usize])),
        cells: Vec::new(),
    };
    bulk::apply(ctx, grid, shared, change, "Adding rows");
    go_to(grid, at);
}

fn duplicate(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>) {
    let Some(shared) = view.shared else {
        return;
    };
    let pos = selected_positions(grid, view);
    let Some(&last) = pos.last() else {
        return;
    };
    if pos.len() as u64 > MAX_NEW_ROWS {
        grid.edit.note = Some(format!(
            "Duplicate at most {} rows at a time.",
            format_count(MAX_NEW_ROWS)
        ));
        return;
    }
    let rows = grid.edit.rows(view.source, view.index);
    let delimiter = rows.delimiter();
    let (mut parser, mut record) = (FieldParser::new(delimiter), Record::default());
    // Each copy written from its cells as shown (also a broken row's).
    let lines: Vec<Box<[u8]>> = pos
        .iter()
        .map(|&p| {
            rows.read(grid.file_row(p), &mut parser, &mut record);
            encode_fields(record.iter(), delimiter)
        })
        .collect();
    let at = grid.file_row(last).saturating_add(1);
    let change = Change {
        insert: Some((at, lines)),
        cells: Vec::new(),
    };
    bulk::apply(ctx, grid, shared, change, "Duplicating rows");
    go_to(grid, at);
}

fn delete(grid: &mut GridState, view: &View<'_>) {
    let pos = selected_positions(grid, view);
    let rows: Vec<u64> = pos.iter().map(|&p| grid.file_row(p)).collect();
    if rows.is_empty() {
        return;
    }
    if rows.len() > CONFIRM_ROWS {
        grid.edit.confirm = Some(Confirm::DeleteRows(rows));
        return;
    }
    delete_now(grid, view, &rows);
}

fn delete_now(grid: &mut GridState, view: &View<'_>, rows: &[u64]) {
    let top = grid.cursor;
    if let Some(done) = grid.edit.delete_rows(view.index, rows)
        && let Some(ch) = &done.rows
    {
        grid.follow_rows(ch, true);
        grid.selection.clear();
        let total = grid.row_total(view.index);
        grid.cursor = top
            .filter(|_| total > 0)
            .map(|(r, c)| (r.min(total - 1), c));
    }
}

fn fill_down(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>) {
    let Some(shared) = view.shared else {
        return;
    };
    let total = grid.row_total(view.index);
    let blocks = grid.selection.blocks(grid.layout.visible(), total);
    let cells: u64 = blocks
        .iter()
        .map(|b| (b.rows.end - b.rows.start - 1).saturating_mul(b.fields.len() as u64))
        .sum();
    if cells > MAX_CELLS {
        grid.edit.note = Some(too_many("fill"));
        return;
    }
    let rows = grid.edit.rows(view.source, view.index);
    let (mut parser, mut record) = (FieldParser::new(rows.delimiter()), Record::default());
    let mut set: Vec<CellSet> = Vec::new();
    for b in &blocks {
        rows.read(grid.file_row(b.rows.start), &mut parser, &mut record);
        for &field in &b.fields {
            let value: Box<[u8]> = record.get(field).unwrap_or(&[]).into();
            for pos in b.rows.start + 1..b.rows.end {
                set.push((grid.file_row(pos), field, value.clone()));
            }
        }
    }
    let change = Change {
        insert: None,
        cells: set,
    };
    bulk::apply(ctx, grid, shared, change, "Filling down");
}

fn too_many(what: &str) -> String {
    format!(
        "Select at most {} cells to {what} at a time.",
        format_count(MAX_CELLS)
    )
}

/// Pastes clipboard text at the cursor, or into every selected cell for one value.
pub(super) fn paste(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>, text: &str) {
    let Some(shared) = view.shared else {
        return;
    };
    let pasted = match parse_paste(text) {
        Ok(p) => p,
        Err(e) => {
            grid.edit.note = Some(e.to_string());
            return;
        }
    };
    let total = grid.row_total(view.index);
    let visible = grid.layout.visible().to_vec();
    let blocks = grid.selection.blocks(&visible, total);
    let selected: u64 = blocks
        .iter()
        .map(|b| (b.rows.end - b.rows.start).saturating_mul(b.fields.len() as u64))
        .sum();
    // One value on a selection: every selected cell gets it.
    if pasted.rows.len() == 1 && pasted.columns() == 1 && selected > 1 {
        if selected > MAX_CELLS {
            grid.edit.note = Some(too_many("paste into"));
            return;
        }
        let value = pasted.rows[0][0].clone();
        let cells = blocks
            .iter()
            .flat_map(|b| {
                b.rows
                    .clone()
                    .flat_map(move |p| b.fields.iter().map(move |&f| (p, f)))
            })
            .map(|(p, f)| (grid.file_row(p), f, value.clone()))
            .collect();
        let change = Change {
            insert: None,
            cells,
        };
        bulk::apply(ctx, grid, shared, change, "Pasting");
        return;
    }
    // A block from the top left of the selection (or the cursor).
    let (r0, c0) = match blocks.first() {
        Some(b) => (
            b.rows.start,
            visible.iter().position(|&f| f == b.fields[0]).unwrap_or(0),
        ),
        None => grid.cursor.unwrap_or((0, 0)),
    };
    let logical = grid.edit.row_count(view.index);
    let extra = (r0 + pasted.rows.len() as u64).saturating_sub(total);
    let mut cut = 0u64;
    let mut cells: Vec<CellSet> = Vec::new();
    for (k, values) in pasted.rows.iter().enumerate() {
        let pos = r0 + k as u64;
        // Rows past the end of the view are added at the end of the file.
        let row = if pos < total {
            grid.file_row(pos)
        } else {
            logical + (pos - total)
        };
        for (j, value) in values.iter().enumerate() {
            match visible.get(c0 + j) {
                Some(&field) => cells.push((row, field, value.clone())),
                None => cut += 1,
            }
        }
    }
    let note = (cut > 0).then(|| {
        format!(
            "{} pasted value{} past the last column {} left out.",
            format_count(cut),
            if cut == 1 { "" } else { "s" },
            if cut == 1 { "was" } else { "were" }
        )
    });
    if extra > MAX_NEW_ROWS {
        grid.edit.note = Some(format!(
            "The paste needs {} more rows; Rowray adds at most {} at a time.",
            format_count(extra),
            format_count(MAX_NEW_ROWS)
        ));
        return;
    }
    let insert = (extra > 0).then(|| {
        let fields = usize::try_from(view.index.expected_fields()).unwrap_or(1);
        let line = empty_line(fields, view.source.dialect().delimiter);
        (logical, vec![line; extra as usize])
    });
    let change = Change { insert, cells };
    if extra > 0 {
        grid.edit.confirm = Some(Confirm::AddRows {
            change,
            rows: extra,
            note,
        });
        return;
    }
    bulk::apply(ctx, grid, shared, change, "Pasting");
    grid.edit.note = note;
}

/// The question before a change, if one is waiting.
pub(super) fn confirm(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>) {
    let Some(question) = grid.edit.confirm.clone() else {
        return;
    };
    let mut yes = false;
    let mut closed = false;
    let wid = egui::Id::unique(("edit-confirm", view.file_id));
    let (title, text, button) = match &question {
        Confirm::DeleteRows(rows) => (
            "Delete rows",
            format!(
                "Delete {} rows? Undo brings them back.",
                format_count(rows.len() as u64)
            ),
            DELETE,
        ),
        Confirm::AddRows { rows, .. } => (
            "Paste",
            format!(
                "The paste goes past the last row. Add {} row{} at the end?",
                format_count(*rows),
                if *rows == 1 { "" } else { "s" }
            ),
            ADD_AND_PASTE,
        ),
    };
    dialog::show(ctx, wid, 380.0, |ui| {
        dialog::header(ui, Some(kit::Icon::Pencil), title, &mut closed);
        ui.label(text);
        dialog::footer(ui, "", |ui| {
            if kit::primary(ui, None, button).clicked() {
                yes = true;
            }
            if kit::button(ui, None, CANCEL, None, false).clicked() {
                closed = true;
            }
        });
    });
    if !(yes || closed) {
        return;
    }
    grid.edit.confirm = None;
    if !yes {
        return;
    }
    match question {
        Confirm::DeleteRows(rows) => delete_now(grid, view, &rows),
        Confirm::AddRows { change, note, .. } => {
            if let Some(shared) = view.shared {
                bulk::apply(ctx, grid, shared, change, "Pasting");
                grid.edit.note = note;
            }
        }
    }
}
