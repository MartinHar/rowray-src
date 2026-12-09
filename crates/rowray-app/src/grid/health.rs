//! The file check of one grid (step 14): run on a worker with progress and Stop when the
//! Health view is first opened, and again on "Check again". The result belongs to the
//! index it was made from; a reload (a new index) or another number format drops it.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use crate::grid::edit::EditSnap;
use eframe::egui;
use rowray_core::check::{FileCheck, check_file};
use rowray_core::search::Haystack;
use rowray_core::{CancelToken, CsvSource, Error, NumberFormat, Progress, RowIndex};

use super::view::resolve_formats;

/// How often the Health view redraws while the check runs.
const PROGRESS_REDRAW: Duration = Duration::from_millis(100);

/// Which page of a file is shown: its rows, or its health.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    /// The grid.
    #[default]
    Data,
    /// The file check and column profile.
    Health,
}

/// What the Health view shows.
#[derive(Debug, Clone, PartialEq)]
pub enum HealthStatus {
    /// Not checked yet (or the file changed since).
    NotChecked,
    /// The file is still being counted; the check starts when it is done.
    Waiting,
    /// Checking: done fraction.
    Running(f32),
    /// The user stopped it.
    Stopped,
    /// It failed (a sentence).
    Failed(String),
    /// The result, and how long it took.
    Done(Arc<FileCheck>, Duration),
}

struct Running {
    cancel: CancelToken,
    progress: Arc<Progress>,
    rx: Receiver<Result<FileCheck, Error>>,
    started: Instant,
}

/// What a result was made from: the index (by identity) and the chosen number formats.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Key {
    index: usize,
    formats: Vec<Option<NumberFormat>>,
}

/// The file check of one grid.
#[derive(Default)]
pub struct HealthState {
    status: Option<HealthStatus>,
    key: Option<Key>,
    running: Option<Running>,
    /// Worker jobs started (tests).
    pub jobs_started: u64,
    /// The edits the check reads (kept current by the grid).
    pub edits: EditSnap,
    /// The edit version of the running check, then of the one shown.
    made_at: u64,
}

impl std::fmt::Debug for HealthState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the findings: header names come from the file.
        f.debug_struct("HealthState")
            .field("running", &self.running.is_some())
            .field("jobs_started", &self.jobs_started)
            .finish_non_exhaustive()
    }
}

impl Drop for HealthState {
    fn drop(&mut self) {
        self.stop_job();
    }
}

impl HealthState {
    /// What to show.
    pub fn status(&self) -> HealthStatus {
        if let Some(r) = &self.running {
            return HealthStatus::Running(r.progress.fraction());
        }
        self.status.clone().unwrap_or(HealthStatus::NotChecked)
    }

    /// The check shown was made before the last edit.
    pub fn out_of_date(&self) -> bool {
        self.running.is_none()
            && matches!(self.status, Some(HealthStatus::Done(..)))
            && self.made_at != self.edits.version
    }

    /// Checks the file again (after edits): the next sync starts a new check.
    pub fn run_again(&mut self) {
        self.key = None;
    }

    /// The last result, if it is still the file's.
    pub fn result(&self) -> Option<Arc<FileCheck>> {
        match &self.status {
            Some(HealthStatus::Done(c, _)) => Some(Arc::clone(c)),
            _ => None,
        }
    }

    /// Stops the check; "Check again" starts it anew.
    pub fn stop(&mut self) {
        if self.running.is_some() {
            self.stop_job();
            self.status = Some(HealthStatus::Stopped);
        }
    }

    /// Checks again on the next [`sync`](Self::sync).
    pub fn again(&mut self) {
        self.stop_job();
        self.status = None;
        self.key = None;
    }

    fn stop_job(&mut self) {
        if let Some(r) = self.running.take() {
            r.cancel.cancel();
        }
    }

    /// Each frame while Health is shown: starts the check when there is none for this
    /// index and these formats, and takes the worker's result. `shared`: the file and its
    /// full index (`None` while counting); `formats`: the grid's chosen number format per
    /// column (`None`: detected, on the worker).
    pub fn sync(
        &mut self,
        ctx: &egui::Context,
        shared: Option<(&Arc<CsvSource>, &Arc<RowIndex>)>,
        formats: &[Option<NumberFormat>],
    ) {
        let Some((source, index)) = shared else {
            self.stop_job();
            self.key = None;
            self.status = Some(HealthStatus::Waiting);
            return;
        };
        let key = Key {
            index: Arc::as_ptr(index) as usize,
            formats: formats.to_vec(),
        };
        if self.key.as_ref() != Some(&key) {
            // A new file, index or format: what was found no longer applies.
            self.stop_job();
            self.status = None;
            self.start(ctx, source, index, key.formats.clone());
            self.key = Some(key);
            return;
        }
        if self.status.is_none() && self.running.is_none() {
            self.start(ctx, source, index, key.formats.clone());
        }
        self.poll(ctx);
    }

    fn start(
        &mut self,
        ctx: &egui::Context,
        source: &Arc<CsvSource>,
        index: &Arc<RowIndex>,
        formats: Vec<Option<NumberFormat>>,
    ) {
        let cancel = CancelToken::new();
        let progress = Arc::new(Progress::default());
        let (tx, rx) = mpsc::channel();
        let (source, index) = (Arc::clone(source), Arc::clone(index));
        let edits = Arc::clone(&self.edits.edits);
        self.made_at = self.edits.version;
        let (c, p, ctx2) = (cancel.clone(), Arc::clone(&progress), ctx.clone());
        let spawned = std::thread::Builder::new()
            .name("rowray-check".into())
            .spawn(move || {
                let all: Vec<usize> = (0..index.expected_fields() as usize)
                    .take(rowray_core::check::MAX_PROFILE_COLUMNS)
                    .collect();
                let formats = resolve_formats(&source, &index, &formats, &all);
                let hay = Haystack::of(&source, &index).with_edits(&edits);
                let r = check_file(&hay, source.is_converted(), &formats, &c, &p);
                // The receiver may be gone (the file closed); nothing to do then.
                let _ = tx.send(r);
                ctx2.request_repaint();
            });
        match spawned {
            Ok(_) => {
                self.jobs_started += 1;
                self.running = Some(Running {
                    cancel,
                    progress,
                    rx,
                    started: Instant::now(),
                });
                ctx.request_repaint_after(PROGRESS_REDRAW);
            }
            Err(e) => {
                tracing::warn!("could not start the file check worker: {e}");
                self.status = Some(HealthStatus::Failed(
                    "Rowray couldn't start checking the file. Try again.".into(),
                ));
            }
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(run) = &self.running else {
            return;
        };
        let done = match run.rx.try_recv() {
            Ok(Ok(check)) => HealthStatus::Done(Arc::new(check), run.started.elapsed()),
            Ok(Err(Error::Cancelled)) => HealthStatus::Stopped,
            Ok(Err(e)) => HealthStatus::Failed(e.to_string()),
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(PROGRESS_REDRAW);
                return;
            }
            Err(TryRecvError::Disconnected) => {
                HealthStatus::Failed("The check stopped unexpectedly. Try again.".into())
            }
        };
        self.running = None;
        self.status = Some(done);
    }
}
