//! Column actions in Edit mode (step 22): insert a column left or right, delete columns,
//! rename a column (header menu, or double-click the header). Each is one undo step; the
//! grid's layout, formats, sort and filter follow the columns.

use eframe::egui;

use super::header::HeaderAction;
use super::{View, editor};
use crate::grid::GridState;
use crate::grid::edit::{ColumnMove, RenameColumn};
use crate::ui::{dialog, kit};

/// Header menu labels (tests click them by name).
pub const INSERT_LEFT: &str = "Insert column left";
/// Header menu: a new column right of this one.
pub const INSERT_RIGHT: &str = "Insert column right";
/// Header menu: delete the column (or the selected columns).
pub const DELETE_COLUMN: &str = "Delete column";
/// Header menu: rename the column.
pub const RENAME_COLUMN: &str = "Rename column…";
/// The rename window's button.
pub const RENAME: &str = "Rename";
/// The rename window's field (tests find it by this label).
pub const RENAME_LABEL: &str = "Column name";
/// The name a new column gets (then the rename window opens on it).
pub const NEW_COLUMN: &str = "New column";

/// What the header needs to offer column actions.
pub(super) struct ColumnEdit<'a> {
    /// Editing is on and possible now.
    pub(super) on: bool,
    /// The file has a header row (names can be changed).
    pub(super) has_header: bool,
    /// Column ids of the whole columns selected.
    pub(super) selected: &'a [usize],
}

impl ColumnEdit<'_> {
    /// The Edit part of the header menu for column `id`.
    pub(super) fn menu(&self, ui: &mut egui::Ui, id: usize) -> Option<HeaderAction> {
        if !self.on {
            return None;
        }
        let mut action = None;
        ui.separator();
        if ui.button(INSERT_LEFT).clicked() {
            action = Some(HeaderAction::InsertColumn(id, false));
        }
        if ui.button(INSERT_RIGHT).clicked() {
            action = Some(HeaderAction::InsertColumn(id, true));
        }
        let many = self.selected.len() > 1 && self.selected.contains(&id);
        let delete = if many {
            format!("Delete {} columns", self.selected.len())
        } else {
            DELETE_COLUMN.to_owned()
        };
        if ui.button(delete).clicked() {
            action = Some(HeaderAction::DeleteColumns(id));
        }
        let r = ui.add_enabled(self.has_header, egui::Button::new(RENAME_COLUMN));
        let r = if self.has_header {
            r
        } else {
            r.on_disabled_hover_text("This file is read without a header row.")
        };
        if r.clicked() {
            action = Some(HeaderAction::Rename(id));
        }
        action
    }
}

/// Column ids of the whole columns selected (empty if the selection isn't whole columns).
pub(super) fn selected_columns(grid: &GridState, view: &View<'_>) -> Vec<usize> {
    let total = grid.row_total(view.index);
    let blocks = grid.selection.blocks(grid.layout.visible(), total);
    if total == 0 || blocks.iter().any(|b| b.rows != (0..total)) {
        return Vec::new();
    }
    let mut ids: Vec<usize> = blocks.into_iter().flat_map(|b| b.fields).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Applies a column action from the header.
pub(super) fn apply(grid: &mut GridState, view: &View<'_>, action: HeaderAction) {
    if !editor::can_edit(grid, view) {
        return;
    }
    let (source, index) = (view.source, view.index);
    match action {
        HeaderAction::InsertColumn(id, right) => {
            let at = id + usize::from(right);
            if let Some(moved) = grid.edit.insert_column(source, index, at, NEW_COLUMN) {
                follow(grid, &moved);
                if index.has_header() {
                    grid.edit.rename = Some(RenameColumn::new(at, NEW_COLUMN));
                }
                if let Some(pos) = grid.layout.position(at) {
                    let row = grid.cursor.map_or(0, |(r, _)| r);
                    grid.cursor = Some((row, pos));
                    grid.scroll_to_col = Some(pos);
                }
            }
        }
        HeaderAction::DeleteColumns(id) => {
            let selected = selected_columns(grid, view);
            let ids = if selected.contains(&id) {
                selected
            } else {
                vec![id]
            };
            if ids.len() >= grid.layout.len() {
                grid.edit.note = Some("A file keeps at least one column.".into());
                return;
            }
            if let Some(moved) = grid.edit.delete_columns(source, index, &ids) {
                follow(grid, &moved);
            }
        }
        HeaderAction::Rename(id) if index.has_header() => {
            let name = grid
                .columns()
                .map_or_else(String::new, |c| c.name(id).to_owned());
            grid.edit.rename = Some(RenameColumn::new(id, &name));
        }
        _ => {}
    }
}

fn follow(grid: &mut GridState, moved: &ColumnMove) {
    grid.follow_columns(&moved.map, moved.count);
    grid.edit.editor = None;
}

/// The rename window, while one is open.
pub(super) fn rename_window(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>) {
    let Some(mut rename) = grid.edit.rename.take() else {
        return;
    };
    let (mut done, mut closed) = (false, false);
    let wid = egui::Id::unique(("rename-column", view.file_id));
    dialog::show(ctx, wid, 340.0, |ui| {
        dialog::header(ui, Some(kit::Icon::Pencil), "Rename column", &mut closed);
        let label = ui.label(RENAME_LABEL);
        let r = ui
            .add(
                egui::TextEdit::singleline(&mut rename.text)
                    .desired_width(f32::INFINITY)
                    .id(wid.with("field")),
            )
            .labelled_by(label.id);
        if std::mem::take(&mut rename.focus) {
            r.request_focus();
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), r.id) {
                let all = egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(rename.text.chars().count()),
                );
                state.cursor.set_char_range(Some(all));
                state.store(ui.ctx(), r.id);
            }
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            done = true;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            closed = true;
        }
        dialog::footer(ui, "", |ui| {
            if kit::primary(ui, None, RENAME).clicked() {
                done = true;
            }
            if kit::button(ui, None, super::rows_edit::CANCEL, None, false).clicked() {
                closed = true;
            }
        });
    });
    if done {
        let column = rename.column;
        if let Some(moved) = grid
            .edit
            .rename_column(view.source, view.index, column, &rename.text)
        {
            follow(grid, &moved);
        }
    } else if !closed {
        grid.edit.rename = Some(rename);
    }
}
