//! A comparison tab (step 12): its two files (opened and indexed here, like any file),
//! the setup, the key check shown before the run, the run with progress and Stop, and the
//! result with its table state.

mod report;
mod setup;
mod view;
mod work;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use rowray_core::compare::{
    CompareOptions, Comparison, KeyCheck, Side, check_keys, column_names, compare, suggest_key,
};
use rowray_core::{CsvSource, OpenOptions, RowIndex};

use crate::dialog::OpenDialog;
use crate::open_file::{FileState, OpenEnv, OpenFile};
use crate::profiles::Profile;

pub use report::{ReportKind, ReportNote, ReportState};
pub use setup::Setup;
pub use view::{DiffView, Mark, Show, differences};
pub use work::Work;

/// One side of a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    A,
    B,
}

/// The key check of the current key: running, or its result.
pub enum KeyState {
    Running(Work<KeyCheck>),
    Done(KeyCheck),
    Failed(String),
}

/// A finished comparison.
pub struct Done {
    pub comparison: Arc<Comparison>,
    /// The options it ran with, and the setup (names, summary).
    pub options: CompareOptions,
    pub setup: Setup,
    /// The files it read (cells are read from them when shown).
    pub a: (Arc<CsvSource>, Arc<RowIndex>),
    pub b: (Arc<CsvSource>, Arc<RowIndex>),
    pub took: Duration,
    pub view: DiffView,
    /// The warnings' details are open.
    pub show_warnings: bool,
    /// Column widths of the table (set on first draw).
    pub widths: Vec<f32>,
}

/// What a run gives: the comparison and its difference list (see [`differences`]).
pub type Outcome = (Comparison, Arc<[u32]>);

/// A profile loaded into the setup, and the columns it names that the files lack.
#[derive(Debug, Clone)]
pub struct LoadedProfile {
    pub profile: Profile,
    pub missing: Vec<String>,
}

/// A comparison tab.
pub struct CompareDoc {
    /// Tab id (shares the id space with files).
    pub id: u64,
    pub a: Option<OpenFile>,
    pub b: Option<OpenFile>,
    pub setup: Setup,
    /// Files the setup's names were read from (A and B file ids).
    setup_for: Option<(u64, u64)>,
    /// The key check and the options it ran for.
    pub key: Option<(CompareOptions, KeyState)>,
    /// The running comparison and the setup it runs with.
    pub run: Option<(Setup, Work<Outcome>)>,
    pub done: Option<Done>,
    /// Show the results (else the setup).
    pub show_results: bool,
    /// Results side by side (`None`: the layout's default; DECISIONS 025).
    pub side_by_side: Option<bool>,
    /// The last run's error (not cell values).
    pub error: Option<String>,
    /// The profile loaded, applied whenever the files' columns are read.
    pub profile: Option<LoadedProfile>,
    /// "Save as profile" is open, with the name typed.
    pub save_name: Option<String>,
    /// The Report dialog and its job.
    pub report: ReportState,
    dialog: Option<(Which, OpenDialog)>,
    next_file: u64,
    env: OpenEnv,
}

impl CompareDoc {
    /// A new comparison of `a` and `b` (either may be chosen later).
    pub fn new(id: u64, a: Option<&Path>, b: Option<&Path>, env: OpenEnv) -> Self {
        let mut doc = CompareDoc {
            id,
            a: None,
            b: None,
            setup: Setup::default(),
            setup_for: None,
            key: None,
            run: None,
            done: None,
            show_results: false,
            side_by_side: None,
            error: None,
            profile: None,
            save_name: None,
            report: ReportState::default(),
            dialog: None,
            next_file: 0,
            env,
        };
        if let Some(p) = a {
            doc.set_file(Which::A, p);
        }
        if let Some(p) = b {
            doc.set_file(Which::B, p);
        }
        doc
    }

    /// Tab name: `a vs b`.
    pub fn name(&self) -> String {
        let n = |f: &Option<OpenFile>| f.as_ref().map_or("…".to_owned(), |f| f.name.clone());
        format!("{} vs {}", n(&self.a), n(&self.b))
    }

    /// The file on `side`.
    pub fn file(&self, side: Which) -> Option<&OpenFile> {
        match side {
            Which::A => self.a.as_ref(),
            Which::B => self.b.as_ref(),
        }
    }

    /// Opens `path` as file A or B (its own copy: open tabs aren't shared).
    pub fn set_file(&mut self, side: Which, path: &Path) {
        // File ids of a comparison never meet a tab's id: they only name widgets.
        self.next_file += 1;
        let id = (1 << 48) + self.id * 1024 + self.next_file;
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let file = OpenFile::open(id, &path, OpenOptions::default(), self.env.clone());
        match side {
            Which::A => self.a = Some(file),
            Which::B => self.b = Some(file),
        }
        self.run = None;
        self.key = None;
    }

    /// Swaps A and B.
    pub fn swap(&mut self) {
        std::mem::swap(&mut self.a, &mut self.b);
        self.setup_for = None;
        self.key = None;
        self.run = None;
    }

    /// Files dropped on the tab fill the empty slots (A first), else replace B.
    pub fn drop_files(&mut self, paths: &[PathBuf]) {
        for p in paths {
            let side = match (&self.a, &self.b) {
                (None, _) => Which::A,
                _ => Which::B,
            };
            self.set_file(side, p);
        }
    }

    /// Shows the Open dialog for `side`.
    pub fn choose(&mut self, side: Which, ctx: &egui::Context) {
        if self.dialog.is_none() {
            self.dialog = OpenDialog::show(ctx).map(|d| (side, d));
        }
    }

    /// Both files, once fully indexed.
    pub fn ready(&self) -> Option<(Side<'_>, Side<'_>)> {
        fn side(f: Option<&OpenFile>) -> Option<Side<'_>> {
            match &f?.state {
                FileState::Ready { source, index, .. } => Some(Side { source, index }),
                _ => None,
            }
        }
        Some((side(self.a.as_ref())?, side(self.b.as_ref())?))
    }

    fn ready_arcs(&self) -> Option<[(Arc<CsvSource>, Arc<RowIndex>); 2]> {
        let arcs = |f: &Option<OpenFile>| match &f.as_ref()?.state {
            FileState::Ready { source, index, .. } => Some((Arc::clone(source), Arc::clone(index))),
            _ => None,
        };
        Some([arcs(&self.a)?, arcs(&self.b)?])
    }

    /// Advances the files, the dialog and the jobs; returns paths opened (for Recent).
    /// `open`: every file Rowray has open (a report never replaces one).
    pub fn poll(&mut self, focused: bool, open: &[PathBuf]) -> Vec<PathBuf> {
        let mut opened = Vec::new();
        for f in [&mut self.a, &mut self.b].into_iter().flatten() {
            f.poll(focused);
            if f.take_opened() {
                opened.push(f.path.clone());
            }
        }
        if let Some((side, paths)) = self
            .dialog
            .as_ref()
            .and_then(|(s, d)| d.poll().map(|p| (*s, p)))
        {
            self.dialog = None;
            let mut paths = paths.into_iter();
            if let Some(p) = paths.next() {
                self.set_file(side, &p);
            }
            // Two files chosen at once: the second is the other side.
            if let Some(p) = paths.next() {
                let other = if side == Which::A { Which::B } else { Which::A };
                self.set_file(other, &p);
            }
        }
        self.refresh_setup();
        self.poll_key_check();
        self.poll_run();
        let ctx = self.env.ctx.clone();
        self.report.poll(&ctx, self.done.as_ref(), open);
        opened
    }

    /// Loads `profile` into the setup (now if the columns are known, else when they are).
    pub fn load_profile(&mut self, profile: Profile) {
        self.profile = Some(LoadedProfile {
            profile,
            missing: Vec::new(),
        });
        if self.setup_for.is_some() {
            self.apply_profile();
        }
    }

    fn apply_profile(&mut self) {
        let name = |f: &Option<OpenFile>| f.as_ref().map_or("…".to_owned(), |f| f.name.clone());
        let (a, b) = (name(&self.a), name(&self.b));
        if let Some(l) = &mut self.profile {
            l.missing = l.profile.apply(&mut self.setup, &a, &b);
        }
    }

    /// Reads the column names (and suggests a key) when the files change.
    fn refresh_setup(&mut self) {
        let ids = (self.a.as_ref().map(|f| f.id), self.b.as_ref().map(|f| f.id));
        let (Some(ia), Some(ib)) = ids else { return };
        if self.setup_for == Some((ia, ib)) {
            return;
        }
        let Some([a, b]) = self.ready_arcs() else {
            return;
        };
        let names_a = column_names(a.0.bytes(), &a.1, a.0.dialect().delimiter);
        let names_b = column_names(b.0.bytes(), &b.1, b.0.dialect().delimiter);
        let same_a = names_a == self.setup.names_a;
        let s = &mut self.setup;
        s.names_a = names_a;
        s.names_b = names_b;
        if !same_a {
            s.keys.clear();
            s.ignored.clear();
        }
        self.setup_for = Some((ia, ib));
        if self.profile.is_some() {
            self.apply_profile();
            return;
        }
        let s = &mut self.setup;
        if s.keys.is_empty() {
            let plan = s.plan();
            let delimiter = a.0.dialect().delimiter;
            s.keys = suggest_key(a.0.bytes(), &a.1, delimiter, &plan, &s.names_a)
                .map(|k| vec![plan.pairs[k].a])
                .unwrap_or_default();
        }
    }

    /// Starts the key check when the key or its options changed.
    fn poll_key_check(&mut self) {
        let Some(sig) = self
            .setup
            .key_signature()
            .filter(|_| self.ready().is_some())
        else {
            self.key = None;
            return;
        };
        if self.key.as_ref().is_none_or(|(s, _)| *s != sig) {
            let Some([a, b]) = self.ready_arcs() else {
                return;
            };
            let o = sig.clone();
            let work = Work::start(&self.env.ctx, "key-check", move |cancel, progress| {
                let (sa, sb) = (
                    Side {
                        source: &a.0,
                        index: &a.1,
                    },
                    Side {
                        source: &b.0,
                        index: &b.1,
                    },
                );
                check_keys(sa, sb, &o, cancel, progress)
            });
            self.key = Some((sig, KeyState::Running(work)));
        }
        if let Some((_, state)) = &mut self.key
            && let KeyState::Running(w) = state
            && let Some(r) = w.poll()
        {
            *state = match r {
                Ok(check) => KeyState::Done(check),
                Err(e) => KeyState::Failed(e.to_string()),
            };
        }
    }

    /// Starts the comparison (the Compare button).
    pub fn start(&mut self) {
        let Ok(options) = self.setup.options() else {
            return;
        };
        let Some([a, b]) = self.ready_arcs() else {
            return;
        };
        self.error = None;
        let o = options;
        let work = Work::start(&self.env.ctx, "compare", move |cancel, progress| {
            let (sa, sb) = (
                Side {
                    source: &a.0,
                    index: &a.1,
                },
                Side {
                    source: &b.0,
                    index: &b.1,
                },
            );
            let c = compare(sa, sb, &o, cancel, progress)?;
            // The list of differences, for the table's filters (off the UI thread).
            let diffs = view::differences(&c);
            Ok((c, diffs))
        });
        self.run = Some((self.setup.clone(), work));
    }

    /// Stops the comparison.
    pub fn stop(&mut self) {
        self.run = None;
    }

    fn poll_run(&mut self) {
        let Some(result) = self.run.as_ref().and_then(|(_, w)| w.poll()) else {
            return;
        };
        let Some((setup, work)) = self.run.take() else {
            return;
        };
        let took = work.elapsed();
        match (result, setup.options(), self.ready_arcs()) {
            (Ok((c, diffs)), Ok(options), Some([a, b])) => {
                let view = DiffView::new(&c, diffs);
                self.done = Some(Done {
                    comparison: Arc::new(c),
                    options,
                    setup,
                    a,
                    b,
                    took,
                    view,
                    show_warnings: false,
                    widths: Vec::new(),
                });
                self.show_results = true;
            }
            (Err(rowray_core::Error::Cancelled), ..) => {}
            (Err(e), ..) => self.error = Some(e.to_string()),
            _ => {}
        }
    }

    /// The comparison's progress while it runs.
    pub fn running(&self) -> Option<(f32, Duration)> {
        self.run.as_ref().map(|(_, w)| (w.fraction(), w.elapsed()))
    }
}
