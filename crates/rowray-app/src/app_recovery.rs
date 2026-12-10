//! Crash recovery (step 22). Each file's unsaved edits are journaled
//! ([`crate::grid::journal`]); a journal left by a crash is found at start (on a worker)
//! and the user is asked, one file at a time:
//!
//! * the file is as it was: "Restore unsaved changes to *name*?" (Restore, Discard);
//! * the file changed since: "Open as Save As copy" (the edits on top, saved only under
//!   another name) or Discard;
//! * the file is missing: Discard only.
//!
//! "Later" keeps the journal for the next start (and nothing journals over it meanwhile).
//! A restore opens the file with the journal's options and replays the edits once it is
//! ready; the damaged records left out are counted in the note.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

use eframe::egui;
use rowray_core::OpenOptions;
use rowray_core::edit::journal::{Journal, read_journal, replay};
use rowray_core::edit::{ColumnsChange, Rows};

use super::RowrayApp;
use crate::grid::edit::ColumnMove;
use crate::grid::journal::{EXTENSION, JournalMeta, JournalWriter, journal_path, time_parts};
use crate::open_file::{FileState, OpenFile, canonical_key};

/// How the file of a journal is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileNow {
    /// Same size and time as when the edits were made.
    Same,
    /// Changed on disk since.
    Changed,
    /// Missing or not readable.
    Missing,
}

/// A journal left by a crash.
#[derive(Debug, Clone)]
pub struct Found {
    /// The journal file.
    pub journal_path: PathBuf,
    /// What it was made against.
    pub meta: JournalMeta,
    /// Its records.
    pub journal: Journal,
    /// How the file is now.
    pub now: FileNow,
}

impl Found {
    /// The file's name, for the prompt.
    pub fn name(&self) -> String {
        self.meta.path.file_name().map_or_else(
            || self.meta.path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    }
}

/// The answer to a recovery prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryAnswer {
    /// Restore the edits (Save As only if the file changed).
    Restore,
    /// Remove the journal.
    Discard,
    /// Ask again at the next start.
    Later,
}

/// A restore waiting for its file to be ready.
#[derive(Debug)]
struct Waiting {
    file: u64,
    found: Found,
}

/// Journals found at start and restores under way.
#[derive(Debug, Default)]
pub struct Recovery {
    scan: Option<Receiver<Vec<Found>>>,
    /// Journals waiting for an answer, the first one asked.
    pub prompts: VecDeque<Found>,
    waiting: Vec<Waiting>,
    /// Journals kept for later: no new journal is started over them.
    held: Vec<PathBuf>,
    scanned: bool,
}

impl Recovery {
    /// The journal asked about now.
    pub fn current(&self) -> Option<&Found> {
        self.prompts.front()
    }

    /// `true` while the journal at `path` must not be written over.
    fn is_kept(&self, path: &Path) -> bool {
        self.held.iter().any(|p| p == path)
            || self.prompts.iter().any(|f| f.journal_path == path)
            || self.waiting.iter().any(|w| w.found.journal_path == path)
            || (self.scan.is_some() || !self.scanned)
    }
}

/// Reads every journal in `dir`. Journals with nothing to restore are removed.
pub fn scan(dir: &Path) -> Vec<Found> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for e in entries.flatten() {
        let path = e.path();
        if path.extension().and_then(|x| x.to_str()) != Some(EXTENSION) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let journal = read_journal(&bytes);
        let meta = journal
            .as_ref()
            .and_then(|j| JournalMeta::from_bytes(&j.meta));
        let (Some(journal), Some(meta)) = (journal, meta) else {
            // Not a journal, or cut short before its header: nothing to restore.
            let _ = std::fs::remove_file(&path);
            continue;
        };
        if journal.records.is_empty() {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        let now = match std::fs::metadata(&meta.path) {
            Ok(m) if m.is_file() => {
                let time = m.modified().ok().and_then(time_parts);
                if m.len() == meta.size && time == meta.modified {
                    FileNow::Same
                } else {
                    FileNow::Changed
                }
            }
            _ => FileNow::Missing,
        };
        found.push(Found {
            journal_path: path,
            meta,
            journal,
            now,
        });
    }
    found.sort_by(|a, b| a.meta.path.cmp(&b.meta.path));
    found
}

impl RowrayApp {
    /// Every frame: starts the scan at the first frame, takes its result, finishes the
    /// restores whose file is ready, and starts the journals of files that have none.
    pub(super) fn keep_journals(&mut self) {
        let Some(dir) = self.config.recovery_dir.clone() else {
            return;
        };
        if !self.recovery.scanned {
            self.recovery.scanned = true;
            let (tx, rx) = mpsc::channel();
            let scan_dir = dir.clone();
            let spawned = std::thread::Builder::new()
                .name("recovery-scan".to_owned())
                .spawn(move || {
                    let _ = tx.send(scan(&scan_dir));
                });
            if spawned.is_ok() {
                self.recovery.scan = Some(rx);
            }
        }
        if let Some(rx) = &self.recovery.scan {
            match rx.try_recv() {
                Ok(found) => {
                    self.recovery.scan = None;
                    self.recovery.prompts.extend(found);
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.recovery.scan = None,
            }
        }
        self.finish_restores(&dir);
        if !self.settings.keep_unsaved_edits {
            return;
        }
        for i in 0..self.files.len() {
            let f = &self.files[i];
            let FileState::Ready { source, index, .. } = &f.state else {
                continue;
            };
            if f.grid.edit.is_journaled() || !f.grid.edit.is_fresh() {
                continue;
            }
            let path = journal_path(&dir, &f.key);
            if self.recovery.is_kept(&path) {
                continue;
            }
            let meta = JournalMeta::of(&f.key, &f.options, source, index);
            let writer = JournalWriter::start(path, &meta, 0);
            self.files[i].grid.edit.set_journal(writer);
        }
    }

    /// The setting was turned off: every journal is removed.
    pub(super) fn stop_journals(&mut self) {
        for f in &mut self.files {
            f.grid.edit.set_journal(None);
        }
    }

    /// Applies the answer to the journal asked about.
    pub(super) fn answer_recovery(&mut self, ctx: &egui::Context, answer: RecoveryAnswer) {
        let Some(found) = self.recovery.prompts.pop_front() else {
            return;
        };
        match answer {
            RecoveryAnswer::Discard => {
                let _ = std::fs::remove_file(&found.journal_path);
            }
            RecoveryAnswer::Later => self.recovery.held.push(found.journal_path),
            RecoveryAnswer::Restore if found.now == FileNow::Missing => {
                self.recovery.held.push(found.journal_path);
            }
            RecoveryAnswer::Restore => self.start_restore(ctx, found),
        }
    }

    /// Opens the journal's file with its options (in its tab, if open and unchanged).
    fn start_restore(&mut self, ctx: &egui::Context, found: Found) {
        let options = found.meta.options(&OpenOptions::default());
        let key = canonical_key(&found.meta.path);
        let id = match self.files.iter_mut().find(|f| f.key == key) {
            Some(f) if f.grid.edit.is_fresh() && f.save.is_none() => {
                // Its fresh journal (if any) must not write over the one restored.
                f.grid.edit.set_journal(None);
                f.reopen(options);
                f.id
            }
            Some(f) => {
                f.grid.edit.note = Some(
                    "The unsaved changes from before weren't restored: this tab has changes \
                     of its own. They are offered again at the next start."
                        .into(),
                );
                self.recovery.held.push(found.journal_path);
                return;
            }
            None => {
                let id = self.next_id;
                self.next_id += 1;
                let file = OpenFile::open(id, &found.meta.path, options, self.env(ctx));
                self.files.push(file);
                id
            }
        };
        self.active = Some(id);
        self.recovery.waiting.push(Waiting { file: id, found });
    }

    /// Replays the journals whose file is now ready.
    fn finish_restores(&mut self, dir: &Path) {
        let waiting = std::mem::take(&mut self.recovery.waiting);
        for w in waiting {
            let Some(f) = self.files.iter_mut().find(|f| f.id == w.file) else {
                // The tab was closed first: ask again next time.
                self.recovery.held.push(w.found.journal_path);
                continue;
            };
            match &f.state {
                FileState::Ready { .. } => {
                    if !restore(f, &w.found, dir) {
                        self.recovery.held.push(w.found.journal_path);
                    }
                }
                FileState::Opening | FileState::Indexing { .. } => self.recovery.waiting.push(w),
                FileState::Failed { .. } | FileState::Cancelled => {
                    self.recovery.held.push(w.found.journal_path);
                }
            }
        }
    }
}

/// Puts the journal's edits on the ready file `f` and keeps journaling there. `false`
/// (with a note) if they don't fit it.
fn restore(f: &mut OpenFile, found: &Found, dir: &Path) -> bool {
    let FileState::Ready { source, index, .. } = &f.state else {
        return false;
    };
    let name = found.name();
    if index.row_count() != found.meta.rows {
        f.grid.edit.note = Some(format!(
            "The unsaved changes to {name} weren't restored: the file has {} data rows now, \
             {} when they were made. They are offered again at the next start.",
            crate::ui::format_count(index.row_count()),
            crate::ui::format_count(found.meta.rows),
        ));
        return false;
    }
    let file = Rows::of(source, index);
    let records = &found.journal.records;
    let (edits, history, unfit) = replay(&file, records);
    let copy = found.now != FileNow::Same;
    // The journal is written again from the records that were used, without the
    // damaged end. A copy keeps the old meta, so it stays Save As only after a crash.
    let meta = if copy {
        found.meta.clone()
    } else {
        JournalMeta::of(&f.key, &f.options, source, index)
    };
    let used = &records[..records.len() - unfit as usize];
    let path = journal_path(dir, &f.key);
    let mut writer = JournalWriter::start(path, &meta, edits.added_count());
    if let Some(w) = writer.as_mut() {
        for r in used {
            w.write(r);
        }
    }
    let layer = edits.columns().cloned().map(Box::new);
    let changes = crate::ui::change_summary(&crate::ui::ChangeCounts::of(&edits));
    let edit = &mut f.grid.edit;
    edit.restore(edits, history);
    edit.set_journal(writer);
    edit.save_as_only = copy;
    edit.on = true;
    if layer.is_some() {
        let m = ColumnMove::of(
            &ColumnsChange {
                before: None,
                after: layer,
            },
            true,
        );
        f.grid.follow_columns(&m.map, m.count);
    } else {
        f.grid.share_edits();
    }
    let left_out = found.journal.dropped + unfit;
    let mut note = format!("Restored unsaved changes to {name}");
    if !changes.is_empty() {
        note.push_str(&format!(": {changes}"));
    }
    if left_out > 0 {
        note.push_str(&format!(
            " · {} damaged change{} at the end {} left out",
            crate::ui::format_count(left_out),
            if left_out == 1 { "" } else { "s" },
            if left_out == 1 { "was" } else { "were" }
        ));
    }
    if copy {
        note.push_str(" · the file changed since, so they can only be saved with Save As");
    }
    f.grid.edit.note = Some(note);
    true
}
