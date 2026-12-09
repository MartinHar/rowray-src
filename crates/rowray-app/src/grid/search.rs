//! Search state of one grid: what is typed, the options, and the results of the last
//! search. The search runs on a worker; matching cells arrive in file order while it runs,
//! so the count, the list and the highlights grow as it goes. A new search cancels the old.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use crate::grid::edit::EditSnap;
use eframe::egui;
use rowray_core::search::{Haystack, MAX_KEPT, SearchBatch, SearchSummary, search};
use rowray_core::stats::CellRef;
use rowray_core::view::RowView;
use rowray_core::{
    CancelToken, CsvSource, Error, Matcher, Progress, RowIndex, SearchMode, SearchQuery,
};

/// How often the search bar redraws while a search runs.
const PROGRESS_REDRAW: Duration = Duration::from_millis(100);

/// What the worker sends.
enum Msg {
    Batch(SearchBatch),
    Done(Result<SearchSummary, Error>),
}

struct Running {
    cancel: CancelToken,
    progress: Arc<Progress>,
    rx: Receiver<Msg>,
}

impl Drop for Running {
    /// A search nobody waits for any more stops (new search, file closed or reopened).
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// How the last search ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    /// Still running: done fraction.
    Running(f32),
    /// All rows searched.
    Done,
    /// Stopped by the user (the count is of the rows searched so far).
    Stopped,
}

/// The results of one search.
#[derive(Debug, Clone)]
pub struct Results {
    /// What was searched for.
    pub query: SearchQuery,
    /// Its compiled form (the list marks the matching text).
    pub matcher: Arc<Matcher>,
    /// Matching cells kept, by row then field (the first [`MAX_KEPT`]).
    pub hits: Vec<CellRef>,
    /// All matching cells found so far.
    pub count: u64,
    /// Index in `hits` of the current match.
    pub current: Option<usize>,
    /// Running, done or stopped.
    pub phase: Phase,
    /// The edit version searched (older than the current one: out of date).
    pub version: u64,
}

impl Results {
    /// `true` if not every match is in `hits`.
    pub fn is_capped(&self) -> bool {
        self.count > self.hits.len() as u64
    }
}

/// How a cell shows in the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// Not a match.
    None,
    /// A match.
    Hit,
    /// The current match.
    Current,
}

/// One grid's search.
#[derive(Default)]
pub struct SearchState {
    /// The text typed.
    pub text: String,
    /// Plain or regex.
    pub mode: SearchMode,
    /// Upper and lower case differ.
    pub match_case: bool,
    /// Whole words only.
    pub whole_word: bool,
    /// One column (field id), or all.
    pub column: Option<usize>,
    /// Put the keyboard in the search field on the next frame.
    pub focus: bool,
    /// The results list is shown.
    pub list_open: bool,
    /// Scroll the list to the current match on the next frame.
    pub list_follow: bool,
    /// Why the last search couldn't start (bad regex…).
    pub error: Option<String>,
    /// A note about the last move (wrapped, hidden column).
    pub note: Option<String>,
    /// A search waits for the full index.
    pub pending: bool,
    /// The sort and filter view searched (`None`: every row in file order). Results are
    /// positions in it; the grid sets it and searches again when it changes.
    pub rows: Option<Arc<RowView>>,
    /// Text to add to the history (taken by the app).
    pub history_add: Option<String>,
    /// The user asked to clear the history (taken by the app).
    pub history_clear: bool,
    /// The user asked for the search in all open files window (taken by the app).
    pub search_all: bool,
    /// Match to make current and move to when the grid is next drawn (a click in the
    /// search in all open files window).
    pub select_hit: Option<usize>,
    results: Option<Results>,
    running: Option<Running>,
    /// Move to the first match at or after the cursor once it has been found.
    auto_jump: bool,
    /// Worker jobs started (tests).
    pub jobs_started: u64,
    /// The edits searches read (kept current by the grid).
    pub edits: EditSnap,
}

impl std::fmt::Debug for SearchState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the text: it may be a value from the file.
        f.debug_struct("SearchState")
            .field("mode", &self.mode)
            .field("count", &self.results.as_ref().map(|r| r.count))
            .finish_non_exhaustive()
    }
}

impl SearchState {
    /// The query of the fields as they are now.
    pub fn query(&self) -> SearchQuery {
        SearchQuery {
            text: self.text.clone(),
            mode: self.mode,
            match_case: self.match_case,
            whole_word: self.whole_word,
            column: self.column,
        }
    }

    /// The results of the last search, if any.
    pub fn results(&self) -> Option<&Results> {
        self.results.as_ref()
    }

    /// The last search was for exactly what the fields hold now.
    pub fn is_current(&self) -> bool {
        self.results
            .as_ref()
            .is_some_and(|r| r.query == self.query())
    }

    /// Asks for a search; it starts at once if the file is fully indexed (`shared`), or
    /// as soon as it is.
    pub fn request(
        &mut self,
        ctx: &egui::Context,
        shared: Option<(&Arc<CsvSource>, &Arc<RowIndex>)>,
    ) {
        self.note = None;
        self.error = None;
        match Matcher::new(&self.query()) {
            Err(e) => {
                self.stop();
                self.pending = false;
                self.error = Some(e.to_string());
            }
            Ok(m) => {
                self.history_add = Some(self.text.clone());
                match shared {
                    Some((source, index)) => self.start(ctx, source, index, m),
                    None => {
                        self.stop();
                        self.results = None;
                        self.pending = true;
                    }
                }
            }
        }
    }

    /// Starts a pending search once the full index is there.
    pub fn resume(&mut self, ctx: &egui::Context, source: &Arc<CsvSource>, index: &Arc<RowIndex>) {
        if std::mem::take(&mut self.pending) {
            self.request(ctx, Some((source, index)));
        }
    }

    /// Stops the running search; the matches found so far stay.
    pub fn cancel(&mut self) {
        if self.running.is_some() {
            self.stop();
            if let Some(r) = &mut self.results {
                r.phase = Phase::Stopped;
            }
        }
        self.pending = false;
    }

    /// The results were found before the last edit.
    pub fn out_of_date(&self) -> bool {
        self.results
            .as_ref()
            .is_some_and(|r| r.version != self.edits.version)
    }

    /// Forgets the results (no highlights).
    pub fn clear(&mut self) {
        self.stop();
        self.results = None;
        self.pending = false;
        self.note = None;
        self.error = None;
    }

    fn stop(&mut self) {
        self.running = None;
    }

    fn start(
        &mut self,
        ctx: &egui::Context,
        source: &Arc<CsvSource>,
        index: &Arc<RowIndex>,
        matcher: Matcher,
    ) {
        self.stop();
        self.auto_jump = true;
        let matcher = Arc::new(matcher);
        self.results = Some(Results {
            query: self.query(),
            matcher: Arc::clone(&matcher),
            hits: Vec::new(),
            count: 0,
            current: None,
            phase: Phase::Running(0.0),
            version: self.edits.version,
        });
        let cancel = CancelToken::new();
        let progress = Arc::new(Progress::default());
        let (tx, rx) = mpsc::channel();
        let (source, index) = (Arc::clone(source), Arc::clone(index));
        let edits = Arc::clone(&self.edits.edits);
        let rows = self.rows.clone();
        let (c, p, ctx2) = (cancel.clone(), Arc::clone(&progress), ctx.clone());
        let spawned = std::thread::Builder::new()
            .name("rowray-search".into())
            .spawn(move || {
                let hay = Haystack::of(&source, &index)
                    .with_rows(rows.as_deref().map(RowView::rows))
                    .with_edits(&edits);
                let r = search(&hay, &matcher, MAX_KEPT, &c, &p, |b| {
                    // The receiver may be gone (a newer search); nothing to do then.
                    let _ = tx.send(Msg::Batch(b));
                    ctx2.request_repaint();
                });
                let _ = tx.send(Msg::Done(r));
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
                tracing::warn!("could not start the search worker: {e}");
                self.results = None;
                self.error = Some("Rowray couldn't start the search. Try again.".to_owned());
            }
        }
    }

    /// Takes what the worker found since the last frame.
    pub fn poll(&mut self, ctx: &egui::Context) {
        let (Some(run), Some(res)) = (&self.running, &mut self.results) else {
            return;
        };
        let mut finished = false;
        loop {
            match run.rx.try_recv() {
                Ok(Msg::Batch(b)) => {
                    res.count += b.count;
                    res.hits.extend(b.hits);
                }
                Ok(Msg::Done(r)) => {
                    res.phase = if r.is_ok() {
                        Phase::Done
                    } else {
                        Phase::Stopped
                    };
                    finished = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    res.phase = Phase::Stopped;
                    finished = true;
                    break;
                }
            }
        }
        if finished {
            self.running = None;
        } else {
            res.phase = Phase::Running(run.progress.fraction());
            ctx.request_repaint_after(PROGRESS_REDRAW);
        }
    }

    /// After a new search: the first match at or after `from` (the cursor's cell) once it
    /// is known, else (when the search is over) the first one, wrapped. Once per search.
    pub fn take_auto_jump(&mut self, from: Option<CellRef>) -> Option<(CellRef, bool)> {
        if !self.auto_jump {
            return None;
        }
        let r = self.results.as_mut()?;
        let n = r.hits.len();
        let p = from.map_or(0, |f| r.hits.partition_point(|h| *h < f));
        let over = !matches!(r.phase, Phase::Running(_)) || n == MAX_KEPT;
        let (i, wrapped) = if p < n {
            (p, false)
        } else if over {
            self.auto_jump = false;
            if n == 0 {
                return None;
            }
            (0, true)
        } else {
            return None;
        };
        self.auto_jump = false;
        r.current = Some(i);
        self.list_follow = true;
        Some((r.hits[i], wrapped))
    }

    /// How cell (`row`, `field`) shows (binary search in the kept matches).
    pub fn mark(&self, row: u64, field: usize) -> Mark {
        let Some(r) = &self.results else {
            return Mark::None;
        };
        let cell = CellRef { row, field };
        match r.hits.binary_search(&cell) {
            Ok(i) if r.current == Some(i) => Mark::Current,
            Ok(_) => Mark::Hit,
            Err(_) => Mark::None,
        }
    }

    /// Moves to the next (or previous) match from `from` (the cursor's cell), wrapping at
    /// the ends. Returns the match and whether it wrapped.
    pub fn step(&mut self, from: Option<CellRef>, forward: bool) -> Option<(CellRef, bool)> {
        let r = self.results.as_mut()?;
        let n = r.hits.len();
        if n == 0 {
            return None;
        }
        // From the current match if the cursor is still on it, else from the cursor.
        let at_current = r.current.filter(|&c| Some(r.hits[c]) == from);
        let (i, wrapped) = match (at_current, from, forward) {
            (Some(c), _, true) => (c + 1, c + 1 == n),
            (Some(c), _, false) => (c.wrapping_sub(1), c == 0),
            (None, Some(f), true) => {
                let p = r.hits.partition_point(|h| *h <= f);
                (p, p == n)
            }
            (None, Some(f), false) => {
                let p = r.hits.partition_point(|h| *h < f);
                (p.wrapping_sub(1), p == 0)
            }
            (None, None, true) => (0, false),
            (None, None, false) => (n - 1, false),
        };
        let i = if wrapped {
            if forward { 0 } else { n - 1 }
        } else {
            i
        };
        r.current = Some(i);
        self.list_follow = true;
        Some((r.hits[i], wrapped))
    }

    /// The match asked for with [`select_hit`](Self::select_hit), made current; the
    /// automatic first jump of the search is then skipped.
    pub fn take_selected_hit(&mut self) -> Option<CellRef> {
        let i = self.select_hit.take()?;
        self.auto_jump = false;
        self.list_follow = true;
        self.select(i)
    }

    /// Makes match `i` the current one.
    pub fn select(&mut self, i: usize) -> Option<CellRef> {
        let r = self.results.as_mut()?;
        let hit = *r.hits.get(i)?;
        r.current = Some(i);
        Some(hit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_hits(hits: &[(u64, usize)]) -> SearchState {
        let query = SearchQuery {
            text: "x".into(),
            ..SearchQuery::default()
        };
        let matcher = Arc::new(Matcher::new(&query).unwrap());
        SearchState {
            text: "x".into(),
            results: Some(Results {
                query,
                matcher,
                hits: hits
                    .iter()
                    .map(|&(row, field)| CellRef { row, field })
                    .collect(),
                count: hits.len() as u64,
                current: None,
                phase: Phase::Done,
                version: 0,
            }),
            ..SearchState::default()
        }
    }

    fn cell(row: u64, field: usize) -> CellRef {
        CellRef { row, field }
    }

    #[test]
    fn next_and_previous_from_the_cursor_wrap() {
        let mut s = with_hits(&[(2, 1), (5, 0), (5, 3), (9, 2)]);
        assert!(s.is_current());
        assert_eq!(s.step(None, true), Some((cell(2, 1), false)));
        assert_eq!(s.step(Some(cell(2, 1)), true), Some((cell(5, 0), false)));
        // The cursor moved elsewhere: from there.
        assert_eq!(s.step(Some(cell(5, 1)), true), Some((cell(5, 3), false)));
        assert_eq!(s.step(Some(cell(5, 3)), true), Some((cell(9, 2), false)));
        assert_eq!(s.step(Some(cell(9, 2)), true), Some((cell(2, 1), true)));
        assert_eq!(s.step(Some(cell(2, 1)), false), Some((cell(9, 2), true)));
        assert_eq!(s.step(Some(cell(7, 0)), false), Some((cell(5, 3), false)));
        assert_eq!(s.step(Some(cell(0, 0)), false), Some((cell(9, 2), true)));
        assert_eq!(s.step(Some(cell(10, 0)), true), Some((cell(2, 1), true)));
        assert_eq!(s.mark(2, 1), Mark::Current);
        assert_eq!(s.mark(9, 2), Mark::Hit);
        assert_eq!(s.mark(5, 0), Mark::Hit);
        assert_eq!(s.mark(5, 1), Mark::None);
        assert_eq!(s.select(1), Some(cell(5, 0)));
        assert_eq!(s.mark(5, 0), Mark::Current);
        assert_eq!(s.select(9), None);
        s.match_case = true;
        assert!(!s.is_current());
        assert_eq!(with_hits(&[]).step(None, true), None);
    }

    #[test]
    fn a_new_search_moves_to_the_first_match_from_the_cursor() {
        let mut s = with_hits(&[(2, 1), (5, 0)]);
        s.auto_jump = true;
        assert_eq!(
            s.take_auto_jump(Some(cell(5, 0))),
            Some((cell(5, 0), false))
        );
        assert_eq!(s.take_auto_jump(Some(cell(5, 0))), None, "once");
        s.auto_jump = true;
        assert_eq!(s.take_auto_jump(Some(cell(6, 0))), Some((cell(2, 1), true)));
        // While running, a match past the cursor may still come: wait.
        let mut s = with_hits(&[(2, 1)]);
        s.auto_jump = true;
        s.results.as_mut().unwrap().phase = Phase::Running(0.5);
        assert_eq!(s.take_auto_jump(Some(cell(3, 0))), None);
        s.results.as_mut().unwrap().hits.push(cell(8, 0));
        assert_eq!(
            s.take_auto_jump(Some(cell(3, 0))),
            Some((cell(8, 0), false))
        );
        let mut s = with_hits(&[]);
        s.auto_jump = true;
        assert_eq!(s.take_auto_jump(None), None);
        assert!(!s.auto_jump);
    }

    #[test]
    fn a_bad_regex_is_an_error_not_a_search() {
        let ctx = egui::Context::default();
        let mut s = SearchState {
            text: "(abc".into(),
            mode: SearchMode::Regex,
            ..SearchState::default()
        };
        s.request(&ctx, None);
        assert_eq!(
            s.error.as_deref(),
            Some("This regular expression isn't valid: unclosed group.")
        );
        assert!(!s.pending && s.history_add.is_none());
        s.mode = SearchMode::Plain;
        s.request(&ctx, None);
        assert!(s.error.is_none() && s.pending);
        assert_eq!(s.history_add.as_deref(), Some("(abc"));
    }
}
