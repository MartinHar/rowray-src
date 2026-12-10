//! Big edits on a worker (step 21): a paste, fill or clear over a few thousand cells, and
//! find & replace (planned, then applied). The worker changes a copy of the edit layer; the
//! grid takes it, as one undo step, only if nothing else changed meanwhile. Editing waits
//! while one runs (the status line shows its progress and Stop).

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use eframe::egui;
use rowray_core::edit::{Edits, ReplacePlan, Rows, Step, plan_replace};
use rowray_core::search::Haystack;
use rowray_core::view::RowView;
use rowray_core::{CancelToken, CsvSource, Error, Matcher, Progress, RowIndex};

use crate::grid::GridState;
use crate::grid::edit::{Change, EditSnap};

/// Changes up to this size are made at once on the UI thread (a few ms).
pub const INLINE: usize = 5_000;

/// A worker changing a copy of the layer.
pub struct BulkJob {
    /// What it does, for the status line ("Pasting", "Replacing"…).
    pub what: &'static str,
    pub cancel: CancelToken,
    pub progress: Arc<Progress>,
    rx: Receiver<Result<(Edits, Step), Error>>,
    /// The layer's version it started from.
    version: u64,
}

impl std::fmt::Debug for BulkJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BulkJob")
            .field("what", &self.what)
            .finish_non_exhaustive()
    }
}

/// A worker planning a replace.
pub struct PlanJob {
    pub cancel: CancelToken,
    pub progress: Arc<Progress>,
    rx: Receiver<Result<ReplacePlan, Error>>,
    /// The layer's version it read.
    pub version: u64,
}

/// What finished.
pub enum Polled<T> {
    Running,
    Stopped,
    Failed(String),
    Done(T),
}

fn spawn<T: Send + 'static>(
    ctx: &egui::Context,
    name: &str,
    work: impl FnOnce(&CancelToken, &Progress) -> Result<T, Error> + Send + 'static,
) -> (CancelToken, Arc<Progress>, Receiver<Result<T, Error>>) {
    let cancel = CancelToken::new();
    let progress = Arc::new(Progress::default());
    let (tx, rx) = mpsc::channel();
    let (c, p, ctx) = (cancel.clone(), Arc::clone(&progress), ctx.clone());
    let spawned = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            // The receiver may be gone (the tab closed).
            let _ = tx.send(work(&c, &p));
            ctx.request_repaint();
        });
    if let Err(e) = spawned {
        tracing::warn!("couldn't start {name}: {e}");
    }
    (cancel, progress, rx)
}

fn poll<T>(rx: &Receiver<Result<T, Error>>, ctx: &egui::Context) -> Polled<T> {
    match rx.try_recv() {
        Ok(Ok(v)) => Polled::Done(v),
        Ok(Err(Error::Cancelled)) => Polled::Stopped,
        Ok(Err(e)) => Polled::Failed(e.to_string()),
        Err(TryRecvError::Empty) => {
            ctx.request_repaint_after(Duration::from_millis(100));
            Polled::Running
        }
        Err(TryRecvError::Disconnected) => {
            Polled::Failed("The change stopped unexpectedly. Nothing was changed.".into())
        }
    }
}

/// Makes `change` as one undo step: at once when small, else on a worker. Views follow
/// rows added. `shared`: the file and its full index.
pub fn apply(
    ctx: &egui::Context,
    grid: &mut GridState,
    shared: (&Arc<CsvSource>, &Arc<RowIndex>),
    change: Change,
    what: &'static str,
) {
    let (source, index) = shared;
    if change.size() <= INLINE {
        if let Some(done) = grid.edit.apply(source, index, change) {
            match &done.rows {
                Some(rows) => grid.follow_rows(rows, true),
                None => grid.share_edits(),
            }
        }
        return;
    }
    let edits = Arc::clone(grid.edit.edits());
    let (source, index) = (Arc::clone(source), Arc::clone(index));
    let (cancel, progress, rx) = spawn(ctx, "rowray-edit", move |cancel, progress| {
        let file = Rows::of(&source, &index);
        let mut e = (*edits).clone();
        let rows = change
            .insert
            .map(|(at, lines)| e.insert_rows(index.row_count(), at, lines));
        let cells = e.set_cells(&file, &change.cells, cancel, progress)?;
        Ok((
            e,
            Step {
                rows,
                cells,
                ..Step::default()
            },
        ))
    });
    grid.edit.bulk = Some(BulkJob {
        what,
        cancel,
        progress,
        rx,
        version: grid.edit.version(),
    });
}

/// Every frame: takes a finished bulk job's layer.
pub fn poll_bulk(ctx: &egui::Context, grid: &mut GridState) {
    let Some(job) = &grid.edit.bulk else {
        return;
    };
    let polled = poll(&job.rx, ctx);
    let (what, version) = (job.what, job.version);
    match polled {
        Polled::Running => {}
        Polled::Stopped => {
            grid.edit.bulk = None;
            grid.edit.note = Some(format!("{what} stopped. Nothing was changed."));
        }
        Polled::Failed(msg) => {
            grid.edit.bulk = None;
            grid.edit.note = Some(msg);
        }
        Polled::Done((edits, step)) => {
            grid.edit.bulk = None;
            if grid.edit.version() != version {
                // Editing waits while a job runs, so this is a safeguard only.
                grid.edit.note = Some("The file changed meanwhile. Nothing was changed.".into());
                return;
            }
            if let Some(done) = grid.edit.adopt(edits, step) {
                match &done.rows {
                    Some(rows) => grid.follow_rows(rows, true),
                    None => grid.share_edits(),
                }
            }
        }
    }
}

/// Starts planning a replace over the rows of `view` (every row without one).
pub fn plan(
    ctx: &egui::Context,
    shared: (&Arc<CsvSource>, &Arc<RowIndex>),
    snap: EditSnap,
    view: Option<Arc<RowView>>,
    matcher: Arc<Matcher>,
    with: Vec<u8>,
    expand: bool,
) -> PlanJob {
    let (source, index) = (Arc::clone(shared.0), Arc::clone(shared.1));
    let version = snap.version;
    let (cancel, progress, rx) = spawn(ctx, "rowray-replace", move |cancel, progress| {
        let rows = Rows::of(&source, &index).with_edits(&snap.edits);
        let hay = Haystack::of_rows(rows).with_rows(view.as_deref().map(RowView::rows));
        let limit = rowray_core::edit::REPLACE_LIMIT;
        plan_replace(&hay, &matcher, &with, expand, limit, cancel, progress)
    });
    PlanJob {
        cancel,
        progress,
        rx,
        version,
    }
}

impl PlanJob {
    /// The plan, once made.
    pub fn poll(&self, ctx: &egui::Context) -> Polled<ReplacePlan> {
        poll(&self.rx, ctx)
    }
}
