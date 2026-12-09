//! One open file: the worker job that opens and indexes it, its state and its banner.
//!
//! The job runs in three phases on its own thread: open (map, detect, convert if needed),
//! index the first [`FIRST_RECORDS`] records so the first rows can show at once, then
//! index the whole file. Progress counts bytes; closing or reloading cancels the job.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use crate::grid::GridState;
use eframe::egui;
use rowray_core::{CancelToken, CsvSource, Error, FileChange, OpenOptions, Progress, RowIndex};

/// Records indexed before the full index (enough for the first screen).
pub const FIRST_RECORDS: usize = 1000;
/// How often an open file is checked for changes on disk.
pub const CHANGE_CHECK_EVERY: Duration = Duration::from_secs(2);
/// How often the UI redraws while a job runs (progress bar).
const PROGRESS_REDRAW: Duration = Duration::from_millis(100);

/// What a file needs to start its job.
#[derive(Clone, Default)]
pub struct OpenEnv {
    /// Wakes the UI when the job has news.
    pub ctx: egui::Context,
    /// Folder for converted copies (`None`: the system temp folder).
    pub temp_dir: Option<PathBuf>,
    /// Test hook: while set, the job waits after the first rows (so tests can see the
    /// indexing state, interact and cancel).
    pub hold: Option<Arc<AtomicBool>>,
}

/// Where an open file is in its life.
#[derive(Debug)]
pub enum FileState {
    /// Mapping the file, detecting, converting a non-UTF-8 file.
    Opening,
    /// Opened; the first rows are indexed and the full index is being built.
    Indexing {
        /// The opened file.
        source: Arc<CsvSource>,
        /// The first [`FIRST_RECORDS`] records.
        first: RowIndex,
    },
    /// Fully indexed.
    Ready {
        /// The opened file.
        source: Arc<CsvSource>,
        /// The full index.
        index: Arc<RowIndex>,
        /// Time from the start of the job to the full index.
        took: Duration,
    },
    /// Couldn't be opened or read.
    Failed {
        /// User-facing message (never holds cell values).
        message: String,
    },
    /// The user cancelled.
    Cancelled,
}

impl FileState {
    /// The opened file, once there is one.
    pub fn source(&self) -> Option<&Arc<CsvSource>> {
        match self {
            FileState::Indexing { source, .. } | FileState::Ready { source, .. } => Some(source),
            _ => None,
        }
    }

    /// The index to show rows from: the full one, or the first rows while indexing.
    pub fn index(&self) -> Option<&RowIndex> {
        match self {
            FileState::Indexing { first, .. } => Some(first),
            FileState::Ready { index, .. } => Some(index),
            _ => None,
        }
    }

    /// The job is still running.
    pub fn is_busy(&self) -> bool {
        matches!(self, FileState::Opening | FileState::Indexing { .. })
    }
}

enum JobEvent {
    Opened {
        source: Arc<CsvSource>,
        first: RowIndex,
    },
    Indexed(RowIndex),
    Failed(Error),
}

struct Job {
    cancel: CancelToken,
    progress: Arc<Progress>,
    rx: Receiver<JobEvent>,
    started: Instant,
}

/// One open file.
pub struct OpenFile {
    /// Stable id (widget ids).
    pub id: u64,
    /// The path as given.
    pub path: PathBuf,
    /// Canonical path, to find a file that is already open.
    pub key: PathBuf,
    /// File name for the sidebar.
    pub name: String,
    /// Overrides of detection (encoding, delimiter, header).
    pub options: OpenOptions,
    /// Current state.
    pub state: FileState,
    /// The file changed on disk since it was opened (the Reload banner).
    pub change: Option<FileChange>,
    /// The grid (scroll, columns, cursor); reset when the file is opened again (kept, with
    /// its edits, when it is opened again after a save).
    pub grid: GridState,
    /// A save under way, or its prompt (step 20).
    pub save: Option<crate::save_flow::SaveStep>,
    /// A change the user dismissed (not shown again until it differs).
    dismissed: Option<FileChange>,
    /// The file was just opened (for the Recent list); see [`take_opened`](Self::take_opened).
    just_opened: bool,
    job: Option<Job>,
    check: Option<Receiver<FileChange>>,
    last_check: Instant,
    env: OpenEnv,
}

impl std::fmt::Debug for OpenFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenFile")
            .field("id", &self.id)
            .field("path", &self.path)
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

impl OpenFile {
    /// Starts opening `path` on a worker.
    pub fn open(id: u64, path: &Path, options: OpenOptions, env: OpenEnv) -> Self {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let mut file = OpenFile {
            id,
            path: path.to_path_buf(),
            key: canonical_key(path),
            name,
            options,
            state: FileState::Opening,
            change: None,
            grid: GridState::default(),
            save: None,
            dismissed: None,
            just_opened: false,
            job: None,
            check: None,
            last_check: Instant::now(),
            env,
        };
        file.start(false);
        file
    }

    /// The file name for tabs and the sidebar, with • while changes are unsaved (a
    /// character every font Rowray uses has).
    pub fn title(&self) -> String {
        if self.grid.edit.is_dirty() {
            format!("• {}", self.name)
        } else {
            self.name.clone()
        }
    }

    /// The file name for the window title, with ● while changes are unsaved (the system
    /// draws it).
    pub fn window_title(&self) -> String {
        if self.grid.edit.is_dirty() {
            format!("● {}", self.name)
        } else {
            self.name.clone()
        }
    }

    /// Opens the file again with `options` (new overrides, or Reload).
    pub fn reopen(&mut self, options: OpenOptions) {
        self.options = options;
        self.start(false);
    }

    /// Opens the file again after a save (at `path`, which Save As may have changed),
    /// keeping the grid: scroll, cursor, columns, sort and filter, the Edit switch.
    pub fn reopen_saved(&mut self, path: &Path) {
        if path != self.path {
            self.path = path.to_path_buf();
            self.key = canonical_key(path);
            self.name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
        }
        self.start(true);
    }

    /// Drops this tab's hold on the file (before renaming over it on Windows). Worker
    /// jobs are stopped; they drop their copies soon after.
    pub fn release(&mut self) -> Option<std::sync::Weak<CsvSource>> {
        let weak = self.state.source().map(Arc::downgrade);
        self.grid.stop_jobs();
        if let Some(job) = self.job.take() {
            job.cancel.cancel();
        }
        self.check = None;
        self.state = FileState::Opening;
        weak
    }

    /// Stops the job, if any. The worker drops its copy of the file soon after.
    pub fn cancel(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel.cancel();
            self.state = FileState::Cancelled;
        }
    }

    /// Progress of the running job in `0.0..=1.0`, and the time since it started.
    pub fn progress(&self) -> Option<(f32, Duration)> {
        self.job
            .as_ref()
            .map(|j| (j.progress.fraction(), j.started.elapsed()))
    }

    /// `true` once after the file was opened (not on failure).
    pub fn take_opened(&mut self) -> bool {
        std::mem::take(&mut self.just_opened)
    }

    /// Hides the Reload banner until the file changes in another way.
    pub fn dismiss_change(&mut self) {
        self.dismissed = self.change.take();
    }

    fn start(&mut self, keep_grid: bool) {
        if let Some(old) = self.job.take() {
            old.cancel.cancel();
        }
        self.state = FileState::Opening;
        if !keep_grid {
            self.grid = GridState::default();
            self.save = None;
        }
        self.change = None;
        self.dismissed = None;
        self.check = None;
        self.last_check = Instant::now();
        let cancel = CancelToken::new();
        let progress = Arc::new(Progress::default());
        let (tx, rx) = mpsc::channel();
        let path = self.path.clone();
        let mut options = self.options.clone();
        options.temp_dir.clone_from(&self.env.temp_dir);
        let (job_cancel, job_progress) = (cancel.clone(), Arc::clone(&progress));
        let (ctx, hold) = (self.env.ctx.clone(), self.env.hold.clone());
        let spawned = std::thread::Builder::new()
            .name("open-file".to_owned())
            .spawn(move || {
                let send = |event| {
                    let _ = tx.send(event);
                    ctx.request_repaint();
                };
                match run_job(&path, &options, &job_cancel, &job_progress, hold, &send) {
                    Ok(()) | Err(Error::Cancelled) => {}
                    Err(e) => send(JobEvent::Failed(e)),
                }
            });
        match spawned {
            Ok(_) => {
                self.job = Some(Job {
                    cancel,
                    progress,
                    rx,
                    started: Instant::now(),
                });
            }
            Err(e) => {
                self.state = FileState::Failed {
                    message: format!("Rowray couldn't start reading the file: {e}"),
                };
            }
        }
    }

    /// Every frame: takes the job's news and runs the change check. `focused`: the window
    /// just got the focus back (checks at once).
    pub fn poll(&mut self, focused: bool) {
        self.poll_job();
        self.poll_change(focused);
    }

    fn poll_job(&mut self) {
        let Some(job) = &self.job else { return };
        loop {
            match job.rx.try_recv() {
                Ok(JobEvent::Opened { source, first }) => {
                    self.state = FileState::Indexing { source, first };
                    self.just_opened = true;
                }
                Ok(JobEvent::Indexed(index)) => {
                    let took = job.started.elapsed();
                    if let Some(source) = self.state.source().cloned() {
                        tracing::info!(
                            "indexed {} rows in {:.0} ms",
                            index.row_count(),
                            took.as_secs_f64() * 1e3
                        );
                        self.state = FileState::Ready {
                            source,
                            index: Arc::new(index),
                            took,
                        };
                    }
                    self.job = None;
                    return;
                }
                Ok(JobEvent::Failed(e)) => {
                    self.state = FileState::Failed {
                        message: e.to_string(),
                    };
                    self.job = None;
                    return;
                }
                Err(TryRecvError::Empty) => {
                    self.env.ctx.request_repaint_after(PROGRESS_REDRAW);
                    return;
                }
                Err(TryRecvError::Disconnected) => {
                    // The worker ended without a result (it panicked).
                    self.state = FileState::Failed {
                        message: "Reading the file stopped unexpectedly.".to_owned(),
                    };
                    self.job = None;
                    return;
                }
            }
        }
    }

    /// The `stat` runs on a short-lived thread: a slow network drive never stalls a frame.
    fn poll_change(&mut self, focused: bool) {
        if let Some(rx) = &self.check {
            match rx.try_recv() {
                Ok(change) => {
                    self.check = None;
                    if change == FileChange::Unchanged {
                        self.change = None;
                        self.dismissed = None;
                    } else if self.dismissed != Some(change) {
                        self.change = Some(change);
                    }
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.check = None,
            }
        }
        let Some(source) = self.state.source() else {
            return;
        };
        if !focused && self.last_check.elapsed() < CHANGE_CHECK_EVERY {
            self.env.ctx.request_repaint_after(CHANGE_CHECK_EVERY);
            return;
        }
        self.last_check = Instant::now();
        let source = Arc::clone(source);
        let (tx, rx) = mpsc::channel();
        let ctx = self.env.ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("change-check".to_owned())
            .spawn(move || {
                let _ = tx.send(source.check_changed());
                ctx.request_repaint();
            });
        if spawned.is_ok() {
            self.check = Some(rx);
        }
    }
}

impl Drop for OpenFile {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel.cancel();
        }
    }
}

fn run_job(
    path: &Path,
    options: &OpenOptions,
    cancel: &CancelToken,
    progress: &Progress,
    hold: Option<Arc<AtomicBool>>,
    send: &dyn Fn(JobEvent),
) -> Result<(), Error> {
    let source = Arc::new(CsvSource::open(path, options, cancel, progress)?);
    cancel.check()?;
    let first = RowIndex::build_prefix(source.bytes(), &source.dialect(), FIRST_RECORDS)?;
    let complete = first.is_complete();
    send(JobEvent::Opened {
        source: Arc::clone(&source),
        first: first.clone(),
    });
    if let Some(hold) = hold {
        while hold.load(Ordering::Relaxed) {
            cancel.check()?;
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    let index = if complete {
        first
    } else {
        RowIndex::build(source.bytes(), &source.dialect(), cancel, progress)?
    };
    send(JobEvent::Indexed(index));
    Ok(())
}

/// The canonical path. If it can't be resolved (missing file), the absolute path,
/// so a relative command-line path never ends up stored as is.
pub fn canonical_key(path: &Path) -> PathBuf {
    std::fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_key_is_always_absolute() {
        // Missing file: can't be canonicalized, still made absolute.
        let missing = canonical_key(Path::new("no_such_dir/missing.csv"));
        assert!(missing.is_absolute(), "{}", missing.display());
        assert!(missing.ends_with("no_such_dir/missing.csv"));
        // Existing file given relatively: same key as its absolute path.
        let rel = canonical_key(Path::new("Cargo.toml"));
        let abs = canonical_key(&std::env::current_dir().unwrap().join("Cargo.toml"));
        assert!(rel.is_absolute());
        assert_eq!(rel, abs);
    }
}
