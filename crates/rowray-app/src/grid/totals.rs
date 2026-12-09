//! The totals of the selection: computed at once for a small selection, on a worker with
//! progress and Cancel for a large one. A new selection (or number format) cancels the
//! running job; the result always belongs to the current selection.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use eframe::egui;
use rowray_core::edit::{Edits, Rows};
use rowray_core::stats::{SAMPLE_ROWS, Segment, bytes_covered, segments};
use rowray_core::view::RowView;
use rowray_core::{
    CancelToken, CellBlock, CsvSource, Error, NumberFormat, Progress, RowIndex, Totals,
    compute_totals,
};

/// Selections covering at most this many bytes of rows are added up on the UI thread
/// (well under 4 ms); larger ones on a worker.
pub const INLINE_BYTES: u64 = 256 << 10;
/// How often the status bar redraws while a job runs.
const PROGRESS_REDRAW: Duration = Duration::from_millis(100);

/// What the status bar shows.
#[derive(Debug, Clone, PartialEq)]
pub enum TotalsStatus {
    /// No totals (fewer than two cells selected).
    None,
    /// The file is still being counted; totals come when it is done.
    Waiting,
    /// Adding up on a worker: done fraction.
    Running(f32),
    /// The user cancelled.
    Cancelled,
    /// The totals of the current selection.
    Done(Arc<Totals>),
}

/// What the totals were computed for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Key {
    blocks: Vec<CellBlock>,
    formats: Vec<Option<NumberFormat>>,
    rows: u64,
    /// The sort and filter view's generation (its rows are the blocks' rows).
    view: u64,
    /// The edit layer's version: totals follow every edit.
    edits: u64,
}

struct Running {
    cancel: CancelToken,
    progress: Arc<Progress>,
    rx: Receiver<Result<Totals, Error>>,
}

/// Totals of one grid's selection.
#[derive(Default)]
pub struct TotalsJob {
    key: Option<Key>,
    status: Option<TotalsStatus>,
    running: Option<Running>,
    /// Worker jobs started (tests).
    pub jobs_started: u64,
}

impl std::fmt::Debug for TotalsJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TotalsJob")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl Drop for TotalsJob {
    fn drop(&mut self) {
        self.stop();
    }
}

impl TotalsJob {
    /// What to show.
    pub fn status(&self) -> TotalsStatus {
        if let Some(r) = &self.running {
            return TotalsStatus::Running(r.progress.fraction());
        }
        self.status.clone().unwrap_or(TotalsStatus::None)
    }

    /// No totals to show (nothing or one cell selected).
    pub fn clear(&mut self) {
        self.stop();
        self.key = None;
        self.status = None;
    }

    /// The file isn't fully indexed yet.
    pub fn wait(&mut self) {
        self.clear();
        self.status = Some(TotalsStatus::Waiting);
    }

    /// Stops the running job and shows "cancelled" until the selection changes.
    pub fn cancel(&mut self) {
        if self.running.is_some() {
            self.stop();
            self.status = Some(TotalsStatus::Cancelled);
        }
    }

    /// Computes again (after a cancel).
    pub fn retry(&mut self) {
        self.stop();
        self.key = None;
        self.status = None;
    }

    fn stop(&mut self) {
        if let Some(r) = self.running.take() {
            r.cancel.cancel();
        }
    }

    /// Brings the totals up to date with `blocks` and `formats` (indexed by field). With a
    /// sort and filter `view` (of generation `generation`), the blocks' rows are positions
    /// in it.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        ctx: &egui::Context,
        source: &Arc<CsvSource>,
        index: &Arc<RowIndex>,
        edits: (&Arc<Edits>, u64),
        blocks: Vec<CellBlock>,
        formats: &[Option<NumberFormat>],
        view: Option<&Arc<RowView>>,
        generation: u64,
    ) {
        let key = Key {
            blocks,
            formats: formats.to_vec(),
            rows: view.map_or(index.row_count(), |v| v.len()),
            view: generation,
            edits: edits.1,
        };
        if self.key.as_ref() == Some(&key) {
            self.poll(ctx);
            return;
        }
        self.stop();
        // The status bar was drawn before the grid: show the new totals next frame.
        ctx.request_repaint();
        let segs = segments(&key.blocks, key.rows);
        // The first rows are read too, to detect the number format of each column.
        let sample = index
            .row_range(index.row_count().min(SAMPLE_ROWS).saturating_sub(1))
            .map_or(0, |r| r.end as u64);
        let covered = match view {
            Some(_) => scattered_bytes(source, index, &segs),
            None => bytes_covered(index, &segs),
        };
        if covered.saturating_add(sample) <= INLINE_BYTES {
            let t = compute_totals(
                Rows::of(source, index).with_edits(edits.0),
                &key.blocks,
                &key.formats,
                view.map(|v| v.rows()),
                &CancelToken::new(),
                &Progress::default(),
            );
            self.status = t.ok().map(|t| TotalsStatus::Done(Arc::new(t)));
        } else {
            self.status = None;
            self.start(ctx, source, index, edits.0, view.cloned(), &key);
        }
        self.key = Some(key);
    }

    fn start(
        &mut self,
        ctx: &egui::Context,
        source: &Arc<CsvSource>,
        index: &Arc<RowIndex>,
        edits: &Arc<Edits>,
        view: Option<Arc<RowView>>,
        key: &Key,
    ) {
        let cancel = CancelToken::new();
        let progress = Arc::new(Progress::default());
        let (tx, rx) = mpsc::channel();
        let (source, index, edits) = (Arc::clone(source), Arc::clone(index), Arc::clone(edits));
        let (blocks, formats) = (key.blocks.clone(), key.formats.clone());
        let (c, p, ctx2) = (cancel.clone(), Arc::clone(&progress), ctx.clone());
        let spawned = std::thread::Builder::new()
            .name("rowray-totals".into())
            .spawn(move || {
                let r = compute_totals(
                    Rows::of(&source, &index).with_edits(&edits),
                    &blocks,
                    &formats,
                    view.as_deref().map(RowView::rows),
                    &c,
                    &p,
                );
                // The receiver may be gone (a newer selection); nothing to do then.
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
                });
                ctx.request_repaint_after(PROGRESS_REDRAW);
            }
            Err(e) => {
                tracing::warn!("could not start the totals worker: {e}");
                self.status = Some(TotalsStatus::Cancelled);
            }
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.running else {
            return;
        };
        match r.rx.try_recv() {
            Ok(Ok(t)) => {
                self.status = Some(TotalsStatus::Done(Arc::new(t)));
                self.running = None;
            }
            Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                self.status = Some(TotalsStatus::Cancelled);
                self.running = None;
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(PROGRESS_REDRAW),
        }
    }
}

/// Bytes a selection in a sort and filter view reads, estimated: its rows are scattered over
/// the file, so rows × the average row length.
fn scattered_bytes(source: &CsvSource, index: &RowIndex, segs: &[Segment]) -> u64 {
    let rows: u64 = segs.iter().map(|s| s.rows.end - s.rows.start).sum();
    let average = source.bytes().len() as u64 / index.row_count().max(1);
    rows.saturating_mul(average.max(1))
}
