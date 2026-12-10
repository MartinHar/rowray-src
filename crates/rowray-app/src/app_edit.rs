//! Editing and saving, as the app applies them (step 20): the Edit switch, Save and
//! Save As, the save prompts' answers, putting a written file in place, and the prompts
//! for unsaved changes when a tab closes or Rowray quits. The steps are in
//! [`crate::save_flow`]; their windows in [`crate::ui::save_prompt`].

use std::path::PathBuf;

use eframe::egui;
use rowray_core::save::{SaveFormat, is_open_file};

use super::{Action, RowrayApp};
use crate::dialog::SaveDialog;
use crate::open_file::{FileState, OpenFile};
use crate::save_flow::{self, Finished, SaveStep, Target, Then};

/// What the user asked of a file's editing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditAction {
    /// The Edit switch (Cmd/Ctrl+E).
    Toggle,
    /// Save over the file (Cmd/Ctrl+S): asks first.
    Save,
    /// The confirmation's Save.
    Confirmed(Then),
    /// Save under another name (Cmd/Ctrl+Shift+S).
    SaveAs(Then),
    /// Save under another name, as UTF-8 (a value the encoding can't hold).
    SaveAsUtf8(Then),
    /// Save over a file that changed on disk.
    Overwrite(Then),
    /// Unsaved changes: save them, then go on.
    SaveThen(Then),
    /// Unsaved changes: forget them, then go on.
    DontSave(Then),
    /// Close the prompt (Cancel); also stops a quit.
    Cancel,
    /// Stop the save under way.
    Stop,
    /// Show this cell (data row, field), closing the prompt.
    GoTo(u64, usize),
    /// Make the grid's column order the file's (before a save; one undo step).
    SaveColumnOrder,
    /// Compare the edited file with the file on disk, in a new comparison tab.
    CompareWithDisk,
}

impl RowrayApp {
    /// Cmd/Ctrl+E, Cmd/Ctrl+S and Cmd/Ctrl+Shift+S for the file shown (`file`).
    pub(super) fn edit_keys(
        file: Option<u64>,
        i: &mut egui::InputState,
        actions: &mut Vec<Action>,
    ) {
        let Some(id) = file else {
            return;
        };
        let cmd = egui::Modifiers::COMMAND;
        if i.consume_key(cmd | egui::Modifiers::SHIFT, egui::Key::S) {
            actions.push(Action::Edit(id, EditAction::SaveAs(Then::Stay)));
        }
        if i.consume_key(cmd, egui::Key::S) {
            actions.push(Action::Edit(id, EditAction::Save));
        }
        if i.consume_key(cmd, egui::Key::E) {
            actions.push(Action::Edit(id, EditAction::Toggle));
        }
    }

    /// Applies an edit action to file `id`.
    pub(super) fn edit_action(&mut self, ctx: &egui::Context, id: u64, action: EditAction) {
        let Some(f) = self.file_mut(id) else {
            return;
        };
        match action {
            EditAction::Toggle => toggle(f),
            // Edits restored on a file that changed since are saved only as a copy.
            EditAction::Save if f.grid.edit.save_as_only => {
                if f.save.is_none() {
                    choose(ctx, f, false, Then::Stay);
                }
            }
            EditAction::Confirmed(then) | EditAction::SaveThen(then)
                if f.grid.edit.save_as_only =>
            {
                choose(ctx, f, false, then);
            }
            EditAction::Save => {
                if f.save.is_some() {
                } else if f.grid.edit.is_dirty() || f.grid.columns_moved() {
                    f.save = Some(SaveStep::Confirm(Then::Stay));
                } else {
                    f.grid.edit.note = Some("No changes to save.".into());
                }
            }
            EditAction::Confirmed(then) | EditAction::SaveThen(then) => {
                save_over(ctx, f, then, false);
            }
            EditAction::Overwrite(then) => save_over(ctx, f, then, true),
            EditAction::SaveAs(then) => choose(ctx, f, false, then),
            EditAction::SaveAsUtf8(then) => choose(ctx, f, true, then),
            EditAction::DontSave(then) => {
                f.save = None;
                f.grid.edit.clear();
                f.grid.share_edits();
                self.then(ctx, id, then);
            }
            EditAction::Cancel => {
                f.save = None;
                self.quitting = false;
            }
            EditAction::Stop => {
                if let Some(SaveStep::Writing(w)) = &f.save {
                    w.cancel.cancel();
                }
            }
            EditAction::SaveColumnOrder => save_column_order(f),
            EditAction::CompareWithDisk => self.compare_with_disk(ctx, id),
            EditAction::GoTo(row, field) => {
                f.save = None;
                go_to(f, row, field);
                self.quitting = false;
            }
        }
    }

    /// Opens a comparison of file `id` as saved (A) with its unsaved edits (B).
    fn compare_with_disk(&mut self, ctx: &egui::Context, id: u64) {
        let next = self.next_id;
        let env = self.env(ctx);
        let Some(f) = self.file_mut(id) else {
            return;
        };
        let FileState::Ready { source, index, .. } = &f.state else {
            return;
        };
        if f.change.is_some() {
            f.grid.edit.note = Some(
                "The file changed on disk since it was opened: Save As a copy, then compare."
                    .into(),
            );
            return;
        }
        if f.grid.edit.edits().is_unchanged() {
            f.grid.edit.note = Some("No unsaved changes to compare.".into());
            return;
        }
        let expect = (source.bytes().len(), index.row_count());
        let edits = std::sync::Arc::clone(f.grid.edit.edits());
        let doc =
            crate::compare::CompareDoc::with_disk(next, &f.path, &f.options, edits, expect, env);
        self.next_id += 1;
        self.compares.push(doc);
        self.active = Some(next);
    }

    /// Every frame: the save dialogs, the writers, putting written files in place.
    pub(super) fn poll_saves(&mut self, ctx: &egui::Context) {
        let open: Vec<PathBuf> = self.files.iter().map(|f| f.path.clone()).collect();
        let mut done: Vec<(u64, Then)> = Vec::new();
        for f in &mut self.files {
            if let Some(then) = poll_file(ctx, f, &open) {
                done.push((f.id, then));
            }
        }
        for (id, then) in done {
            self.then(ctx, id, then);
        }
        if self.quitting && self.files.iter().all(|f| f.save.is_none()) {
            if self.files.iter().any(|f| f.grid.edit.is_dirty()) {
                // A save of the quit failed or was cancelled: stay.
                self.quitting = false;
            } else {
                self.quit_ok = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// What comes after a file was saved, or its changes dropped.
    fn then(&mut self, ctx: &egui::Context, id: u64, then: Then) {
        match then {
            Then::Stay => {}
            Then::EditOff => {
                if let Some(f) = self.file_mut(id) {
                    f.grid.edit.on = false;
                }
            }
            Then::Close => self.close(id),
            Then::Quit => {
                if self.files.iter().all(|f| !f.grid.edit.is_dirty()) {
                    self.quit_ok = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    /// Closes tab `id`, asking first if it has unsaved changes.
    pub(super) fn request_close(&mut self, id: u64) {
        if let Some(f) = self.file_mut(id)
            && f.grid.edit.is_dirty()
        {
            if f.save.is_none() {
                f.save = Some(SaveStep::AskUnsaved(Then::Close));
            }
            self.active = Some(id);
            return;
        }
        self.close(id);
    }

    /// The window is closing: with unsaved changes, it stays open and asks.
    pub(super) fn guard_quit(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) || self.quit_ok {
            return;
        }
        let dirty: Vec<u64> = self
            .files
            .iter()
            .filter(|f| f.grid.edit.is_dirty())
            .map(|f| f.id)
            .collect();
        if dirty.is_empty() {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        self.quitting = true;
        for id in dirty {
            if let Some(f) = self.file_mut(id)
                && f.save.is_none()
            {
                f.save = Some(SaveStep::AskUnsaved(Then::Quit));
            }
        }
        // Show the first file that asks.
        self.active = self
            .files
            .iter()
            .find(|f| f.save.is_some())
            .map(|f| f.id)
            .or(self.active);
    }

    /// `true` (with a note) if file `id` has unsaved changes that a reload would lose.
    pub(super) fn keeps_edits(&mut self, id: u64) -> bool {
        let Some(f) = self.file_mut(id) else {
            return false;
        };
        let dirty = f.grid.edit.is_dirty();
        if dirty {
            f.grid.edit.note =
                Some("Save your changes first, or turn Edit off and choose Don't save.".into());
        }
        dirty
    }
}

fn toggle(f: &mut OpenFile) {
    let edit = &mut f.grid.edit;
    if edit.on {
        if edit.is_dirty() {
            f.save = Some(SaveStep::AskUnsaved(Then::EditOff));
        } else {
            edit.on = false;
            edit.editor = None;
        }
    } else if matches!(f.state, FileState::Ready { .. }) {
        edit.on = true;
        edit.note = None;
    } else {
        edit.note = Some("Editing is available once the rows are counted.".into());
    }
}

/// Starts a save over the file itself (after the checks).
fn save_over(ctx: &egui::Context, f: &mut OpenFile, then: Then, overwrite: bool) {
    let FileState::Ready { source, index, .. } = &f.state else {
        return;
    };
    let target = Target {
        path: f.path.clone(),
        over: true,
        format: SaveFormat::like(source),
    };
    let edits = f.grid.edit.edits();
    f.save = Some(
        match save_flow::precheck(source, index, edits, &target, overwrite, then) {
            Err(step) => step,
            Ok(()) => save_flow::start(ctx, source, index, edits, target, then),
        },
    );
}

/// Opens the Save As dialog.
fn choose(ctx: &egui::Context, f: &mut OpenFile, utf8: bool, then: Then) {
    if !matches!(f.state, FileState::Ready { .. }) {
        return;
    }
    let stem = f
        .path
        .file_stem()
        .map_or_else(|| "data".into(), |s| s.to_string_lossy());
    let name = format!("{stem} (edited).csv");
    let dialog = if f.grid.out.save_as_path.is_some() {
        None // Test hook: the path is taken without a dialog.
    } else {
        SaveDialog::show(ctx, "Save As", f.path.parent(), &name, ("CSV", &["csv"]))
    };
    f.save = Some(SaveStep::Choosing { dialog, utf8, then });
}

/// Advances one file's save; returns what to do next once it is saved.
fn poll_file(ctx: &egui::Context, f: &mut OpenFile, open: &[PathBuf]) -> Option<Then> {
    match f.save.take()? {
        SaveStep::Choosing { dialog, utf8, then } => {
            let chosen = match &dialog {
                Some(d) => match d.poll() {
                    None => {
                        f.save = Some(SaveStep::Choosing { dialog, utf8, then });
                        return None;
                    }
                    Some(p) => p,
                },
                None => f.grid.out.save_as_path.take(),
            };
            if let Some(path) = chosen {
                save_as(ctx, f, path, utf8, then, open);
            }
            None
        }
        SaveStep::Writing(mut w) => match w.poll(ctx) {
            Finished::Running => {
                f.save = Some(SaveStep::Writing(w));
                None
            }
            Finished::Failed(None) => {
                f.grid.edit.note = Some("Save stopped. The file is unchanged.".into());
                None
            }
            Finished::Failed(Some(msg)) => {
                f.save = Some(SaveStep::Failed(msg));
                None
            }
            Finished::Written(written, then) => {
                if written.target.over && save_flow::RELEASE_FIRST {
                    let file = f.release().unwrap_or_default();
                    f.save = Some(SaveStep::Releasing {
                        written: Box::new(written),
                        file,
                        since: std::time::Instant::now(),
                        then,
                    });
                    None
                } else {
                    put_in_place(f, written, then)
                }
            }
        },
        SaveStep::Releasing {
            written,
            file,
            since,
            then,
        } => {
            if save_flow::released(&file, since) {
                put_in_place(f, *written, then)
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
                f.save = Some(SaveStep::Releasing {
                    written,
                    file,
                    since,
                    then,
                });
                None
            }
        }
        other => {
            f.save = Some(other);
            None
        }
    }
}

/// Save As to `path` (after the dialog). A path that is this file is a save over it; one
/// that is another open file is refused.
fn save_as(
    ctx: &egui::Context,
    f: &mut OpenFile,
    path: PathBuf,
    utf8: bool,
    then: Then,
    open: &[PathBuf],
) {
    let FileState::Ready { source, index, .. } = &f.state else {
        return;
    };
    let over = is_open_file(&path, &[f.path.as_path()]);
    let others: Vec<&std::path::Path> = open
        .iter()
        .map(PathBuf::as_path)
        .filter(|p| *p != f.path.as_path())
        .collect();
    if !over && is_open_file(&path, &others) {
        f.save = Some(SaveStep::Failed(format!(
            "{} is open in Rowray. Choose another name, or close that tab first.",
            path.display()
        )));
        return;
    }
    let format = if utf8 {
        SaveFormat::utf8(source.has_bom())
    } else {
        SaveFormat::like(source)
    };
    let target = Target { path, over, format };
    let edits = f.grid.edit.edits();
    f.save = Some(
        match save_flow::precheck(source, index, edits, &target, true, then) {
            Err(step) => step,
            Ok(()) => save_flow::start(ctx, source, index, edits, target, then),
        },
    );
}

/// Makes the grid's column order (hidden columns included) the file's.
fn save_column_order(f: &mut OpenFile) {
    let FileState::Ready { source, index, .. } = &f.state else {
        return;
    };
    let order = f.grid.layout.order().to_vec();
    if let Some(moved) = f.grid.edit.reorder_columns(source, index, &order) {
        f.grid.follow_columns(&moved.map, moved.count);
    }
}

/// Renames the written file into place and opens it again (keeping the grid).
fn put_in_place(f: &mut OpenFile, written: save_flow::Written, then: Then) -> Option<Then> {
    let (path, bak) = (written.target.path.clone(), written.bak.clone());
    let released = matches!(f.state, FileState::Opening);
    match written.commit() {
        Ok(stats) => {
            f.grid.edit.saved();
            let mut what = crate::ui::change_summary(&crate::ui::ChangeCounts::saved(&stats));
            if stats.broken_rewritten > 0 {
                let n = stats.broken_rewritten;
                what.push_str(&format!(
                    "{}{} broken row{} rewritten",
                    if what.is_empty() { "" } else { " · " },
                    crate::ui::format_count(n),
                    if n == 1 { " was" } else { "s were" },
                ));
            }
            let what = if what.is_empty() {
                String::new()
            } else {
                format!(" · {what}")
            };
            let name = |p: &std::path::Path| {
                p.file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
            };
            f.grid.edit.note = Some(match bak {
                Some(b) => format!(
                    "Saved {}{what} · original kept as {}",
                    name(&path),
                    name(&b)
                ),
                None => format!("Saved as {}{what}", path.display()),
            });
            if then != Then::Close {
                f.reopen_saved(&path);
            }
            Some(then)
        }
        Err(msg) => {
            if released {
                let current = f.path.clone();
                f.reopen_saved(&current);
            }
            f.save = Some(SaveStep::Failed(msg));
            None
        }
    }
}

/// Shows a cell (data row, field): clears a filter that hides its row.
fn go_to(f: &mut OpenFile, row: u64, field: usize) {
    let g = &mut f.grid;
    let pos = g.view.position_of(row);
    let col = g.layout.visible().iter().position(|&id| id == field);
    if let (Some(r), Some(c)) = (pos, col) {
        g.selection.click(
            crate::grid::selection::Kind::Cell,
            r,
            c,
            crate::grid::selection::Mode::Replace,
        );
        g.cursor = Some((r, c));
        g.scroll_to = Some(r);
        g.scroll_to_col = Some(c);
    }
}
