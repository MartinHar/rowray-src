//! Sort and filter of one grid (step 09): the filter as edited and as applied, the sort, and
//! the [`RowView`] they give, built on a worker with progress and Stop. Without a filter or
//! a sort there is no view: the grid shows every row in file order.
//!
//! Every frame [`ViewState::sync`] compares what is asked (applied filter, sort, number
//! formats) with what was last asked; on a change it starts a new job (the old one is
//! cancelled). The grid's rows are positions in the view; [`ViewState::file_row`] maps them
//! to data rows.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use crate::grid::edit::EditSnap;
use eframe::egui;
use rowray_core::search::Haystack;
use rowray_core::stats::detect_formats;
use rowray_core::view::{
    Condition, Filter, FilterError, FilterOp, RowFilter, RowSet, RowView, SortAs, SortKey,
    build_view,
};
use rowray_core::{CancelToken, CsvSource, Error, NumberFormat, Progress, RowIndex};

/// How often the strip redraws while a view is built.
const PROGRESS_REDRAW: Duration = Duration::from_millis(100);

/// What was last asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Asked {
    filter: Filter,
    sort: Vec<SortKey>,
    formats: Vec<Option<NumberFormat>>,
    rows: u64,
}

struct Running {
    cancel: CancelToken,
    progress: Arc<Progress>,
    rx: Receiver<Result<RowView, Error>>,
}

/// What the strip shows about the view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ViewStatus {
    /// Nothing running.
    Idle,
    /// Building: done fraction.
    Running(f32),
    /// The user stopped it; the rows shown are those of the previous view.
    Stopped,
}

/// Sort and filter of one grid.
#[derive(Default)]
pub struct ViewState {
    /// The filter as edited in the filter bar.
    pub draft: Filter,
    /// The filter in force (set by Apply).
    applied: Filter,
    /// The sort in force, first key first.
    sort: Vec<SortKey>,
    /// The filter bar is shown.
    pub bar_open: bool,
    /// Put the keyboard in this condition's value field on the next frame.
    pub focus_value: Option<usize>,
    /// Why the applied filter can't run.
    pub error: Option<FilterError>,
    /// Why the last job failed (not a cancel).
    pub failed: Option<String>,
    current: Option<Arc<RowView>>,
    asked: Option<Asked>,
    running: Option<Running>,
    stopped: bool,
    generation: u64,
    /// Worker jobs started (tests).
    pub jobs_started: u64,
    /// The edits sort and filter read (kept current by the grid).
    pub edits: EditSnap,
    /// The edit version of the running job, then of the view shown.
    made_at: u64,
}

impl std::fmt::Debug for ViewState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the filter values: they may be values from the file.
        f.debug_struct("ViewState")
            .field("conditions", &self.applied.conditions.len())
            .field("sort", &self.sort)
            .field("rows", &self.current.as_ref().map(|v| v.len()))
            .finish_non_exhaustive()
    }
}

impl Drop for ViewState {
    fn drop(&mut self) {
        self.stop_job();
    }
}

impl ViewState {
    /// The view shown, if any (`None`: every row in file order).
    pub fn current(&self) -> Option<&Arc<RowView>> {
        self.current.as_ref()
    }

    /// Changes each time the rows shown change (to reset what depends on them).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Rows shown (with no view: the file's rows, plus rows added, less rows deleted).
    pub fn len(&self, index: &RowIndex) -> u64 {
        self.current.as_ref().map_or_else(
            || self.edits.edits.logical_rows(index.row_count()),
            |v| v.len(),
        )
    }

    /// Rows were added or deleted: the view shown follows (deleted rows leave it, added
    /// rows show next to their neighbour) until it is run again. A job still running would
    /// bring rows numbered before the change: it is stopped.
    pub fn follow(&mut self, change: &rowray_core::edit::RowsChange, forward: bool) {
        self.stop();
        if let Some(v) = &mut self.current {
            Arc::make_mut(v).follow(change, forward);
            self.generation += 1;
        }
    }

    /// The data row shown at position `pos` (`u64::MAX` past the end of the view).
    pub fn file_row(&self, pos: u64) -> u64 {
        match &self.current {
            Some(v) => v.row(pos).unwrap_or(u64::MAX),
            None => pos,
        }
    }

    /// Where data row `row` is shown, or `None` if the filter hides it.
    pub fn position_of(&self, row: u64) -> Option<u64> {
        match &self.current {
            Some(v) => v.position_of(row),
            None => Some(row),
        }
    }

    /// The filter in force.
    pub fn applied(&self) -> &Filter {
        &self.applied
    }

    /// The sort in force.
    pub fn sort(&self) -> &[SortKey] {
        &self.sort
    }

    /// A filter or a sort is set.
    pub fn is_active(&self) -> bool {
        !self.applied.is_empty() || !self.sort.is_empty()
    }

    /// What to show while it builds.
    pub fn status(&self) -> ViewStatus {
        if let Some(r) = &self.running {
            ViewStatus::Running(r.progress.fraction())
        } else if self.stopped {
            ViewStatus::Stopped
        } else {
            ViewStatus::Idle
        }
    }

    /// Puts the edited filter in force.
    pub fn apply_filter(&mut self) {
        self.applied = self.draft.clone();
        self.stopped = false;
    }

    /// Sorts by `column` alone.
    pub fn sort_by(&mut self, column: usize, descending: bool) {
        let sort_as = self.sort_as(column);
        self.sort = vec![SortKey {
            column,
            descending,
            sort_as,
        }];
        self.stopped = false;
    }

    /// Adds `column` as the next sort key (or changes its direction if it is one).
    pub fn then_by(&mut self, column: usize, descending: bool) {
        match self.sort.iter_mut().find(|k| k.column == column) {
            Some(k) => k.descending = descending,
            None => {
                let sort_as = self.sort_as(column);
                self.sort.push(SortKey {
                    column,
                    descending,
                    sort_as,
                });
            }
        }
        self.stopped = false;
    }

    /// How `column` is compared in the sort (Auto if it isn't sorted).
    pub fn sort_as(&self, column: usize) -> SortAs {
        self.sort
            .iter()
            .find(|k| k.column == column)
            .map_or(SortAs::Auto, |k| k.sort_as)
    }

    /// Compares `column` as `sort_as` (when it is a sort key).
    pub fn set_sort_as(&mut self, column: usize, sort_as: SortAs) {
        if let Some(k) = self.sort.iter_mut().find(|k| k.column == column) {
            k.sort_as = sort_as;
            self.stopped = false;
        }
    }

    /// Takes `column` out of the sort.
    pub fn unsort(&mut self, column: usize) {
        self.sort.retain(|k| k.column != column);
        self.stopped = false;
    }

    /// No sort.
    pub fn clear_sort(&mut self) {
        self.sort.clear();
        self.stopped = false;
    }

    /// Adds a condition on `column` to the edited filter and opens the bar on it.
    pub fn add_condition(&mut self, column: usize) {
        self.draft.conditions.push(Condition {
            column,
            op: FilterOp::Contains,
            ..Condition::default()
        });
        self.bar_open = true;
        self.focus_value = Some(self.draft.conditions.len() - 1);
    }

    /// Shows only `rows` (a finding's), with the conditions and sort in force.
    pub fn show_rows(&mut self, rows: RowSet) {
        self.draft.only = Some(rows.clone());
        self.applied.only = Some(rows);
        self.stopped = false;
    }

    /// Takes the row set out of the filter (the conditions stay).
    pub fn clear_rows(&mut self) {
        self.draft.only = None;
        self.applied.only = None;
        self.stopped = false;
    }

    /// Filters to the rows where `column` is empty, at once (an edited, unapplied filter
    /// is applied with it).
    pub fn filter_empty(&mut self, column: usize) {
        let empty = Condition {
            column,
            op: FilterOp::Empty,
            ..Condition::default()
        };
        if !self.draft.conditions.contains(&empty) {
            self.draft.conditions.push(empty);
        }
        self.apply_filter();
    }

    /// Follows a column change (`map[old] = new`, `None`: deleted): sort keys and filter
    /// conditions on a deleted column are dropped, the rest renumbered. The rows shown
    /// stay; they are out of date after the change like after any edit.
    pub fn remap_columns(&mut self, map: &[Option<usize>], n: usize) {
        let to = |c: usize| map.get(c).copied().flatten();
        let sort = |keys: &mut Vec<SortKey>| {
            keys.retain_mut(|k| to(k.column).map(|c| k.column = c).is_some());
        };
        let filter = |f: &mut Filter| {
            f.conditions
                .retain_mut(|k| to(k.column).map(|c| k.column = c).is_some());
        };
        sort(&mut self.sort);
        filter(&mut self.draft);
        filter(&mut self.applied);
        if let Some(a) = &mut self.asked {
            // What was asked is what runs now, so the change doesn't start a new job.
            sort(&mut a.sort);
            filter(&mut a.filter);
            let mut formats = vec![None; n];
            for (old, new) in map.iter().enumerate() {
                if let (Some(new), Some(f)) = (new.filter(|&c| c < n), a.formats.get(old)) {
                    formats[new] = *f;
                }
            }
            a.formats = formats;
        }
        self.focus_value = None;
    }

    /// No filter and no sort (the edited filter too).
    pub fn clear_all(&mut self) {
        self.draft = Filter::default();
        self.applied = Filter::default();
        self.sort.clear();
        self.error = None;
        self.stopped = false;
    }

    /// Stops the job; the rows shown stay those of the previous view.
    pub fn stop(&mut self) {
        if self.running.is_some() {
            self.stop_job();
            self.stopped = true;
        }
    }

    fn stop_job(&mut self) {
        if let Some(r) = self.running.take() {
            r.cancel.cancel();
        }
    }

    /// The sort or filter shown was made before the last edit.
    pub fn out_of_date(&self) -> bool {
        self.current.is_some() && self.made_at != self.edits.version
    }

    /// Sorts and filters again (after edits): the next sync starts a new job.
    pub fn run_again(&mut self) {
        self.asked = None;
    }

    fn set_current(&mut self, view: Option<Arc<RowView>>) {
        self.current = view;
        self.generation += 1;
    }

    /// Brings the view up to date with what is asked; `true` if the rows shown changed.
    /// `formats` is the grid's chosen number format per field (`None`: detect).
    pub fn sync(
        &mut self,
        ctx: &egui::Context,
        source: &Arc<CsvSource>,
        index: &Arc<RowIndex>,
        formats: &[Option<NumberFormat>],
    ) -> bool {
        let asked = Asked {
            filter: self.applied.clone(),
            sort: self.sort.clone(),
            formats: formats.to_vec(),
            rows: index.row_count(),
        };
        if self.asked.as_ref() == Some(&asked) {
            return self.poll(ctx);
        }
        self.stop_job();
        self.error = None;
        self.failed = None;
        let had_view = self.current.is_some();
        if asked.filter.is_empty() && asked.sort.is_empty() {
            self.asked = Some(asked);
            if had_view {
                self.set_current(None);
            }
            return had_view;
        }
        // Number formats of the columns used: chosen, or detected from the first rows.
        let used: Vec<usize> = asked
            .filter
            .conditions
            .iter()
            .map(|c| c.column)
            .chain(asked.sort.iter().map(|k| k.column))
            .collect();
        let rows = rowray_core::Rows::of(source, index).with_edits(&self.edits.edits);
        let resolved = resolve_formats(rows, formats, &used);
        let filter = match RowFilter::new(&asked.filter, &resolved) {
            Ok(f) => f,
            Err(e) => {
                self.error = Some(e);
                self.asked = Some(asked);
                return false;
            }
        };
        let filter = (!filter.is_empty()).then_some(filter);
        self.start(ctx, source, index, filter, asked.sort.clone(), resolved);
        self.asked = Some(asked);
        false
    }

    fn start(
        &mut self,
        ctx: &egui::Context,
        source: &Arc<CsvSource>,
        index: &Arc<RowIndex>,
        filter: Option<RowFilter>,
        sort: Vec<SortKey>,
        formats: Vec<NumberFormat>,
    ) {
        let cancel = CancelToken::new();
        let progress = Arc::new(Progress::default());
        let (tx, rx) = mpsc::channel();
        let (source, index) = (Arc::clone(source), Arc::clone(index));
        let edits = Arc::clone(&self.edits.edits);
        self.made_at = self.edits.version;
        let (c, p, ctx2) = (cancel.clone(), Arc::clone(&progress), ctx.clone());
        let spawned = std::thread::Builder::new()
            .name("rowray-view".into())
            .spawn(move || {
                let hay = Haystack::of(&source, &index).with_edits(&edits);
                let r = build_view(&hay, filter.as_ref(), &sort, &formats, &c, &p);
                // The receiver may be gone (a newer sort or filter); nothing to do then.
                let _ = tx.send(r);
                ctx2.request_repaint();
            });
        match spawned {
            Ok(_) => {
                self.jobs_started += 1;
                self.stopped = false;
                self.running = Some(Running {
                    cancel,
                    progress,
                    rx,
                });
                ctx.request_repaint_after(PROGRESS_REDRAW);
            }
            Err(e) => {
                tracing::warn!("could not start the sort/filter worker: {e}");
                self.failed = Some("Rowray couldn't start sorting or filtering. Try again.".into());
            }
        }
    }

    /// Takes the worker's result; `true` if the rows shown changed.
    fn poll(&mut self, ctx: &egui::Context) -> bool {
        let Some(run) = &self.running else {
            return false;
        };
        match run.rx.try_recv() {
            Ok(Ok(view)) => {
                self.running = None;
                self.set_current(Some(Arc::new(view)));
                true
            }
            Ok(Err(Error::Cancelled)) => {
                self.running = None;
                false
            }
            Ok(Err(e)) => {
                self.running = None;
                self.failed = Some(e.to_string());
                false
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(PROGRESS_REDRAW);
                false
            }
            Err(TryRecvError::Disconnected) => {
                self.running = None;
                self.failed = Some("Sorting or filtering stopped unexpectedly. Try again.".into());
                false
            }
        }
    }
}

/// Number formats for every field up to the widest of `formats` and `used`: chosen ones as
/// they are, the others of `used` detected from the first rows.
pub fn resolve_formats(
    rows: rowray_core::Rows<'_>,
    formats: &[Option<NumberFormat>],
    used: &[usize],
) -> Vec<NumberFormat> {
    let width = used
        .iter()
        .map(|&c| c + 1)
        .max()
        .unwrap_or(0)
        .max(formats.len());
    let mut out: Vec<NumberFormat> = (0..width)
        .map(|f| formats.get(f).copied().flatten().unwrap_or_default())
        .collect();
    let undecided: Vec<usize> = used
        .iter()
        .copied()
        .filter(|&f| formats.get(f).copied().flatten().is_none())
        .collect();
    for (f, d) in undecided.iter().zip(detect_formats(rows, &undecided)) {
        out[*f] = d;
    }
    out
}
