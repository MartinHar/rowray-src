//! Saving an edited file (step 20, architecture.md §9): the prompts, the worker that
//! writes the new file, and putting it in place.
//!
//! Save over the file: confirm (the original is kept as `name.bak`) → check the file on
//! disk didn't change, and that every value fits the encoding → the worker writes a
//! temporary file next to it and copies the original to `.bak` → the mapping is released
//! (on Windows the worker jobs are stopped and the app waits for their copies to go) →
//! the temporary file is renamed over the original → the file is opened again, keeping the
//! grid. Save As writes to a new path the same way, without `.bak`; the tab then shows the
//! new file. A stopped or failed save leaves the original as it was and keeps the edits.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use eframe::egui;
use rowray_core::edit::{Edits, Rows};
use rowray_core::save::{SaveFormat, SaveStats, TempSave, check_save, write_temp};
use rowray_core::{CancelToken, CsvSource, Error, Progress, RowIndex};

use crate::dialog::SaveDialog;

/// How long to wait for worker jobs to let go of the file before renaming over it.
const RELEASE_WAIT: Duration = Duration::from_secs(5);

/// What happens once the file is saved (or the user chose not to save).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    /// Nothing more.
    Stay,
    /// Turn editing off.
    EditOff,
    /// Close the tab.
    Close,
    /// Quit Rowray (once every file is dealt with).
    Quit,
}

/// Where and how to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// The path written.
    pub path: PathBuf,
    /// `true` when it is the file itself (a `.bak` is kept).
    pub over: bool,
    /// Encoding and byte order mark.
    pub format: SaveFormat,
}

/// The step a save is at; shown by `ui::save_prompt`.
pub enum SaveStep {
    /// "Save over name? The original is kept as name.bak."
    Confirm(Then),
    /// Unsaved changes and the tab is closing, editing turning off, or Rowray quitting:
    /// Save / Don't save / Cancel.
    AskUnsaved(Then),
    /// The file changed on disk since it was opened: Save As / Overwrite / Cancel.
    ChangedOnDisk(Then),
    /// A value doesn't fit the encoding (or the file was read with replacements): the
    /// message, the first cell (data row, field) if any; Save As UTF-8 / Cancel.
    Blocked {
        message: String,
        first: Option<(u64, usize)>,
        then: Then,
    },
    /// The Save As dialog is open; `utf8`: save as UTF-8.
    Choosing {
        dialog: Option<SaveDialog>,
        utf8: bool,
        then: Then,
    },
    /// The worker is writing.
    Writing(Writing),
    /// Waiting for worker jobs to let go of the file (Windows), then renaming.
    Releasing {
        written: Box<Written>,
        file: Weak<CsvSource>,
        since: Instant,
        then: Then,
    },
    /// The save failed: the message (the original is unchanged, the edits kept).
    Failed(String),
}

/// A running write.
pub struct Writing {
    pub cancel: CancelToken,
    pub progress: Arc<Progress>,
    rx: Receiver<Result<Written, Error>>,
    pub target: Target,
    pub then: Then,
    pub started: Instant,
}

/// A written temporary file, ready to put in place.
pub struct Written {
    temp: TempSave,
    pub target: Target,
    pub stats: SaveStats,
    /// The `.bak` copy made.
    pub bak: Option<PathBuf>,
}

/// What a finished write asks of the file's owner.
pub enum Finished {
    /// Still writing.
    Running,
    /// Failed or stopped (the message; `None` when stopped).
    Failed(Option<String>),
    /// Written; put it in place.
    Written(Written, Then),
}

/// Checks before writing: the file on disk is as opened (unless `overwrite`) and every
/// value fits the encoding. `Err` is the step to show instead.
pub fn precheck(
    source: &CsvSource,
    index: &RowIndex,
    edits: &Edits,
    target: &Target,
    overwrite: bool,
    then: Then,
) -> Result<(), SaveStep> {
    if target.over && !overwrite && source.check_changed() != rowray_core::FileChange::Unchanged {
        return Err(SaveStep::ChangedOnDisk(then));
    }
    let rows = Rows::of(source, index).with_edits(edits);
    match check_save(source, &rows, target.format) {
        Ok(()) => Ok(()),
        Err(e) => {
            let first = match &e {
                Error::Unencodable { first, .. } => Some(*first),
                _ => None,
            };
            Err(SaveStep::Blocked {
                message: e.to_string(),
                first,
                then,
            })
        }
    }
}

/// Starts writing `target` on a worker.
pub fn start(
    ctx: &egui::Context,
    source: &Arc<CsvSource>,
    index: &Arc<RowIndex>,
    edits: &Arc<Edits>,
    target: Target,
    then: Then,
) -> SaveStep {
    let cancel = CancelToken::new();
    let progress = Arc::new(Progress::default());
    let (tx, rx) = mpsc::channel();
    let (source, index, edits) = (Arc::clone(source), Arc::clone(index), Arc::clone(edits));
    let (c, p, ctx2, t) = (
        cancel.clone(),
        Arc::clone(&progress),
        ctx.clone(),
        target.clone(),
    );
    let spawned = std::thread::Builder::new()
        .name("rowray-save".into())
        .spawn(move || {
            let r = write(&source, &index, &edits, t, &c, &p);
            // The receiver may be gone (the tab closed); the temporary file is then removed.
            let _ = tx.send(r);
            ctx2.request_repaint();
        });
    match spawned {
        Ok(_) => SaveStep::Writing(Writing {
            cancel,
            progress,
            rx,
            target,
            then,
            started: Instant::now(),
        }),
        Err(e) => SaveStep::Failed(format!("Rowray couldn't start saving: {e}")),
    }
}

fn write(
    source: &CsvSource,
    index: &RowIndex,
    edits: &Edits,
    target: Target,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<Written, Error> {
    let rows = Rows::of(source, index).with_edits(edits);
    check_save(source, &rows, target.format)?;
    let (temp, stats) = write_temp(&target.path, rows, target.format, cancel, progress)?;
    let bak = if target.over {
        Some(temp.backup()?)
    } else {
        None
    };
    Ok(Written {
        temp,
        target,
        stats,
        bak,
    })
}

impl Writing {
    /// Takes the worker's result.
    pub fn poll(&mut self, ctx: &egui::Context) -> Finished {
        match self.rx.try_recv() {
            Ok(Ok(w)) => Finished::Written(w, self.then),
            Ok(Err(Error::Cancelled)) => Finished::Failed(None),
            Ok(Err(e)) => Finished::Failed(Some(e.to_string())),
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(100));
                Finished::Running
            }
            Err(TryRecvError::Disconnected) => Finished::Failed(Some(
                "Saving stopped unexpectedly. The file is unchanged.".into(),
            )),
        }
    }
}

impl Written {
    /// Renames the new file over its target.
    ///
    /// # Errors
    /// A user-facing message; the target is then unchanged and the temporary file removed.
    pub fn commit(self) -> Result<SaveStats, String> {
        let stats = self.stats;
        self.temp
            .commit()
            .map(|()| stats)
            .map_err(|e| e.to_string())
    }
}

/// `true` once nothing else holds the file (or after [`RELEASE_WAIT`]: the rename then
/// tells whether it can go ahead).
pub fn released(file: &Weak<CsvSource>, since: Instant) -> bool {
    file.strong_count() == 0 || since.elapsed() >= RELEASE_WAIT
}

/// The mapping must be released before renaming over a file (Windows only).
pub const RELEASE_FIRST: bool = cfg!(windows);
