//! Search in all open files (Cmd/Ctrl+Shift+F, DECISIONS 036). One query runs in every
//! open file tab: it is put in each tab's own search (so a tab shows its matches, count
//! and next / previous when shown) and each tab's search runs on its own worker. The
//! window lists the results grouped by file.
//!
//! A tab searches the rows its sort and filter view shows, as its own search does.
//! Comparison tabs aren't searched; the window says so.

use std::collections::HashSet;
use std::sync::Arc;

use eframe::egui;
use rowray_core::{CsvSource, Matcher, RowIndex, SearchMode, SearchQuery};

use crate::grid::search::Phase;
use crate::open_file::{FileState, OpenFile};

/// The search window's state. The text is never logged (it may be a value from a file).
#[derive(Default)]
pub struct SearchAll {
    /// The window is shown.
    pub open: bool,
    /// The text typed.
    pub text: String,
    /// Plain or regex.
    pub mode: SearchMode,
    /// Upper and lower case differ.
    pub match_case: bool,
    /// Whole words only.
    pub whole_word: bool,
    /// Put the keyboard in the field on the next frame.
    pub focus: bool,
    /// Why the last search couldn't start (bad regex…).
    pub error: Option<String>,
    /// Files whose group is folded, by file id.
    pub collapsed: HashSet<u64>,
    /// The query last run, if any.
    ran: Option<SearchQuery>,
}

impl std::fmt::Debug for SearchAll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SearchAll")
            .field("open", &self.open)
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

/// Where one file stands for the search last run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FileStatus {
    /// Still opening or counting rows; its search starts once they are counted.
    Waiting,
    /// Searching: done fraction.
    Running(f32),
    /// Every row (of the tab's view) searched.
    Done,
    /// Stopped before every row was searched.
    Stopped,
    /// Couldn't be opened (or opening was cancelled): not searched.
    NotOpened,
    /// Opened after the search, reopened, or its tab now searches for something else.
    NotSearched,
}

impl SearchAll {
    /// Opens the window with the keyboard in the field. The text and options of `from`
    /// (the search of the file shown) are taken when there is one.
    pub fn show_window(&mut self, from: Option<&crate::grid::SearchState>) {
        self.open = true;
        self.focus = true;
        if let Some(s) = from
            && !s.text.is_empty()
            // `:14` is Native Calm's go to row, not a search.
            && !s.text.starts_with(':')
        {
            self.text.clone_from(&s.text);
            self.mode = s.mode;
            self.match_case = s.match_case;
            self.whole_word = s.whole_word;
        }
    }

    /// The query of the fields as they are now (every column: column ids differ between
    /// files).
    pub fn query(&self) -> SearchQuery {
        SearchQuery {
            text: self.text.clone(),
            mode: self.mode,
            match_case: self.match_case,
            whole_word: self.whole_word,
            column: None,
        }
    }

    /// The query last run.
    pub fn ran(&self) -> Option<&SearchQuery> {
        self.ran.as_ref()
    }

    /// The last search was for exactly what the fields hold now.
    pub fn is_current(&self) -> bool {
        self.ran.as_ref().is_some_and(|q| *q == self.query())
    }

    /// Runs the query in every open file that is opened or opening. Each tab's own search
    /// is replaced by it.
    pub fn run(&mut self, ctx: &egui::Context, files: &mut [OpenFile]) {
        self.error = None;
        if self.text.is_empty() {
            return;
        }
        let query = self.query();
        if let Err(e) = Matcher::new(&query) {
            self.error = Some(e.to_string());
            return;
        }
        for file in files.iter_mut() {
            if matches!(file.state, FileState::Failed { .. } | FileState::Cancelled) {
                continue;
            }
            let shared = ready(&file.state);
            let s = &mut file.grid.search;
            s.text.clone_from(&query.text);
            s.mode = query.mode;
            s.match_case = query.match_case;
            s.whole_word = query.whole_word;
            s.column = None;
            s.request(ctx, shared);
        }
        self.ran = Some(query);
    }

    /// Stops every search of the last run; what was found so far stays.
    pub fn stop(&mut self, files: &mut [OpenFile]) {
        for file in files.iter_mut() {
            if self.status(file) == FileStatus::Waiting
                || matches!(self.status(file), FileStatus::Running(_))
            {
                file.grid.search.cancel();
            }
        }
    }

    /// Where `file` stands for the last search.
    pub fn status(&self, file: &OpenFile) -> FileStatus {
        if matches!(file.state, FileState::Failed { .. } | FileState::Cancelled) {
            return FileStatus::NotOpened;
        }
        let Some(ran) = &self.ran else {
            return FileStatus::NotSearched;
        };
        let s = &file.grid.search;
        match s.results() {
            Some(r) if r.query == *ran => match r.phase {
                Phase::Running(f) => FileStatus::Running(f),
                Phase::Done => FileStatus::Done,
                Phase::Stopped => FileStatus::Stopped,
            },
            _ if s.pending && s.query() == *ran => FileStatus::Waiting,
            _ => FileStatus::NotSearched,
        }
    }

    /// Matching cells found in `file` by the last search (0 if it isn't part of it).
    pub fn count(&self, file: &OpenFile) -> u64 {
        match self.status(file) {
            FileStatus::Running(_) | FileStatus::Done | FileStatus::Stopped => {
                file.grid.search.results().map_or(0, |r| r.count)
            }
            _ => 0,
        }
    }

    /// The last search is still running or waiting somewhere.
    pub fn is_running(&self, files: &[OpenFile]) -> bool {
        files
            .iter()
            .any(|f| matches!(self.status(f), FileStatus::Waiting | FileStatus::Running(_)))
    }
}

/// The opened file and its full index, once a file is fully indexed.
pub fn ready(state: &FileState) -> Option<(&Arc<CsvSource>, &Arc<RowIndex>)> {
    match state {
        FileState::Ready { source, index, .. } => Some((source, index)),
        _ => None,
    }
}

/// Every frame: starts the searches that waited for their file's rows to be counted and
/// takes what every file's search worker found, for the tabs not shown too. A tab with
/// results has its column names read (as drawing it does), so its matches are listed by
/// column name before it is first shown.
pub fn pump(ctx: &egui::Context, files: &mut [OpenFile]) {
    for file in files.iter_mut() {
        if let Some((source, index)) = ready(&file.state) {
            let (source, index) = (Arc::clone(source), Arc::clone(index));
            file.grid.search.resume(ctx, &source, &index);
            file.grid.search.poll(ctx);
            if file.grid.search.results().is_some() {
                // Returns at once when the names are already read for this index.
                file.grid.sync(&source, &index);
            }
        } else {
            file.grid.search.poll(ctx);
        }
    }
}
