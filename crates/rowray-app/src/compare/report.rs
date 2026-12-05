//! The compare report (step 13): what the Report dialog has chosen, the Save dialog, the
//! job that writes the file (on a worker, with progress and Stop) and the note that says
//! how it went.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use eframe::egui;
use rowray_core::compare::report::{
    REPORT_ROWS, ReportInput, utc_stamp, write_diff_csv, write_html_report,
};
use rowray_core::compare::{CompareOptions, Comparison, Side};
use rowray_core::export::write_new_file;
use rowray_core::{CsvSource, RowIndex};

use super::{Done, Work};
use crate::dialog::SaveDialog;
use crate::ui::format_count;

/// What the report is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportKind {
    /// One HTML file that opens offline in any browser.
    Html,
    /// Every difference as CSV.
    Csv,
}

/// How a report went, for the note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportNote {
    pub text: String,
    pub error: bool,
    pub at: Instant,
}

/// The Report dialog and its job.
pub struct ReportState {
    /// The dialog is open.
    pub open: bool,
    pub kind: ReportKind,
    /// Formula protection (CSV).
    pub protect: bool,
    /// Save here without showing the Save dialog (tests).
    pub path: Option<PathBuf>,
    /// How the last report went.
    pub note: Option<ReportNote>,
    save: Option<SaveDialog>,
    /// Waiting for the Save dialog.
    asked: bool,
    work: Option<Work<String>>,
}

impl Default for ReportState {
    fn default() -> Self {
        ReportState {
            open: false,
            kind: ReportKind::Html,
            protect: false,
            path: None,
            note: None,
            save: None,
            asked: false,
            work: None,
        }
    }
}

impl ReportState {
    /// "Save report…": asks where (or takes [`path`](Self::path)).
    pub fn ask(&mut self, ctx: &egui::Context, done: &Done) {
        self.open = false;
        self.asked = true;
        if self.path.is_some() || self.save.is_some() {
            return;
        }
        let stem = |s: &CsvSource| {
            s.path()
                .file_stem()
                .map_or_else(|| "file".to_owned(), |n| n.to_string_lossy().into_owned())
        };
        let (a, b) = (stem(&done.a.0), stem(&done.b.0));
        let (name, title, filter): (String, &str, (&str, &[&str])) = match self.kind {
            ReportKind::Html => (
                format!("{a} vs {b} report.html"),
                "Save compare report",
                ("HTML", &["html"]),
            ),
            ReportKind::Csv => (
                format!("{a} vs {b} differences.csv"),
                "Save differences",
                ("CSV", &["csv"]),
            ),
        };
        self.save = SaveDialog::show(ctx, title, done.a.0.path().parent(), &name, filter);
        if self.save.is_none() {
            self.asked = false;
        }
    }

    /// Starts the job once a target is chosen, and takes a finished one. `open`: paths of
    /// every file Rowray has open (never written).
    pub fn poll(&mut self, ctx: &egui::Context, done: Option<&Done>, open: &[PathBuf]) {
        if self.asked {
            let target = match self.path.take() {
                Some(p) => Some(Some(p)),
                None => self.save.as_ref().and_then(SaveDialog::poll),
            };
            if let Some(target) = target {
                self.save = None;
                self.asked = false;
                if let (Some(path), Some(done)) = (target, done) {
                    self.start(ctx, path, done, open);
                }
            }
        }
        let Some(result) = self.work.as_ref().and_then(Work::poll) else {
            return;
        };
        self.work = None;
        self.note = match result {
            Ok(text) => Some(ReportNote {
                text,
                error: false,
                at: Instant::now(),
            }),
            Err(rowray_core::Error::Cancelled) => None,
            Err(e) => Some(ReportNote {
                text: format!("The report was not saved: {e}"),
                error: true,
                at: Instant::now(),
            }),
        };
    }

    fn start(&mut self, ctx: &egui::Context, target: PathBuf, done: &Done, open: &[PathBuf]) {
        let job = Job {
            comparison: Arc::clone(&done.comparison),
            options: done.options.clone(),
            a: done.a.clone(),
            b: done.b.clone(),
            kind: self.kind,
            protect: self.protect,
        };
        let mut refuse: Vec<PathBuf> =
            vec![done.a.0.path().to_path_buf(), done.b.0.path().to_path_buf()];
        refuse.extend(open.iter().cloned());
        self.note = None;
        self.work = Some(Work::start(ctx, "report", move |cancel, progress| {
            let refuse: Vec<&Path> = refuse.iter().map(PathBuf::as_path).collect();
            let input = ReportInput {
                a: Side {
                    source: &job.a.0,
                    index: &job.a.1,
                },
                b: Side {
                    source: &job.b.0,
                    index: &job.b.1,
                },
                options: &job.options,
                comparison: &job.comparison,
            };
            let name = target
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            match job.kind {
                ReportKind::Html => {
                    let stamp = utc_stamp(SystemTime::now());
                    let listed = write_new_file(&target, &refuse, |w| {
                        write_html_report(&input, &stamp, w, cancel, progress)
                    })?;
                    Ok(html_note(&name, listed, &job.comparison))
                }
                ReportKind::Csv => {
                    let stats = write_new_file(&target, &refuse, |w| {
                        write_diff_csv(&input, job.protect, w, cancel, progress)
                    })?;
                    let mut text = format!("Saved {name} · {} lines", format_count(stats.lines));
                    if stats.protected > 0 {
                        text.push_str(&format!(
                            " · {} values got ' in front",
                            format_count(stats.protected)
                        ));
                    }
                    Ok(text)
                }
            }
        }));
    }

    /// The job's progress while it runs.
    pub fn running(&self) -> Option<f32> {
        self.work.as_ref().map(Work::fraction)
    }

    /// Stops the job (nothing is left behind).
    pub fn stop(&mut self) {
        self.work = None;
    }
}

/// What a report job owns.
struct Job {
    comparison: Arc<Comparison>,
    options: CompareOptions,
    a: (Arc<CsvSource>, Arc<RowIndex>),
    b: (Arc<CsvSource>, Arc<RowIndex>),
    kind: ReportKind,
    protect: bool,
}

/// `Saved x.html · all 12 differences` or `… · the first 10 000 of 12 345 differences`.
fn html_note(name: &str, listed: u64, c: &Comparison) -> String {
    let total = c.counts.changed + c.counts.added + c.counts.removed;
    if listed < total {
        format!(
            "Saved {name} · the first {} of {} differences (export the CSV for all)",
            format_count(REPORT_ROWS as u64),
            format_count(total)
        )
    } else {
        let word = if total == 1 {
            "difference"
        } else {
            "differences"
        };
        format!("Saved {name} · all {} {word}", format_count(total))
    }
}
