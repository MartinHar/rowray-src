//! Copy and export of one grid (step 10): what the "Copy and export" dialog has chosen, the
//! copy or export job (a small copy runs at once; a large one, and every export, on a
//! worker with progress and Stop) and the note that says how it went.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use eframe::egui;
use rowray_core::edit::{Edits, Rows};
use rowray_core::stats::{bytes_covered, segments};
use rowray_core::view::RowView;
use rowray_core::{
    COPY_LIMIT, CancelToken, CellBlock, Copied, CopyFormat, CopyOptions, CsvSource, Error,
    ExportOptions, ExportStats, Progress, RowIndex, copy_text, export_to_file,
};

use super::totals::INLINE_BYTES;
use crate::dialog::SaveDialog;
use crate::ui::format_count;

/// How often the note redraws while a job runs.
const PROGRESS_REDRAW: Duration = Duration::from_millis(100);
/// How long a note that went well stays.
pub const NOTE_FOR: Duration = Duration::from_secs(5);

/// The dialog's two parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// Copy the selection.
    Copy,
    /// Export the rows shown to a file.
    Export,
}

/// The columns an export writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportColumns {
    /// Every column, in file order (each row's fields as they are).
    #[default]
    All,
    /// The columns shown, in the order shown.
    Shown,
}

/// A copy asked for (Cmd/Ctrl+C, Cmd/Ctrl+Shift+C or the dialog).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CopyAsk {
    /// Text format.
    pub format: CopyFormat,
    /// With the column names.
    pub headers: bool,
}

/// What happened, for the note at the bottom of the grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// One line.
    pub text: String,
    /// It went wrong (the note stays until closed).
    pub error: bool,
    /// When it was made.
    pub at: Instant,
}

/// What a worker sends back.
enum Done {
    Copied(Copied, CopyFormat),
    Exported(PathBuf, ExportStats),
}

/// A job on a worker.
struct Job {
    copy: bool,
    cancel: CancelToken,
    progress: Arc<Progress>,
    rx: Receiver<Result<Done, Error>>,
}

/// Copy and export of one grid.
pub struct OutState {
    /// The dialog is open, on this tab.
    pub dialog: Option<Tab>,
    /// Format chosen in the dialog.
    pub format: CopyFormat,
    /// "With headers" in the dialog.
    pub headers: bool,
    /// Columns of an export.
    pub columns: ExportColumns,
    /// Formula protection of an export.
    pub protect: bool,
    /// A copy to make this frame.
    pub ask_copy: Option<CopyAsk>,
    /// Export was asked for: show the Save dialog.
    pub ask_export: bool,
    /// Export here without showing the Save dialog (tests).
    pub export_path: Option<PathBuf>,
    /// Save As here without showing the Save dialog (tests).
    pub save_as_path: Option<PathBuf>,
    /// What happened last.
    pub note: Option<Note>,
    save: Option<SaveDialog>,
    job: Option<Job>,
}

impl Default for OutState {
    fn default() -> Self {
        OutState {
            dialog: None,
            format: CopyFormat::Tsv,
            headers: true,
            columns: ExportColumns::All,
            protect: false,
            ask_copy: None,
            ask_export: false,
            export_path: None,
            save_as_path: None,
            note: None,
            save: None,
            job: None,
        }
    }
}

impl std::fmt::Debug for OutState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OutState")
            .field("dialog", &self.dialog)
            .field("note", &self.note)
            .field("running", &self.running())
            .finish_non_exhaustive()
    }
}

impl Drop for OutState {
    fn drop(&mut self) {
        self.stop();
    }
}

/// What a copy reads: the file, its index, and the sort and filter view.
pub struct CopySource<'a> {
    /// The file.
    pub source: &'a CsvSource,
    /// Its index (maybe still the first rows).
    pub index: &'a RowIndex,
    /// The file and full index, shared with workers (once counted).
    pub shared: Option<(&'a Arc<CsvSource>, &'a Arc<RowIndex>)>,
    /// The sort and filter view.
    pub view: Option<&'a Arc<RowView>>,
    /// The edited cells.
    pub edits: &'a Arc<Edits>,
}

impl OutState {
    /// The running job: (`true` for a copy, done fraction).
    pub fn running(&self) -> Option<(bool, f32)> {
        self.job.as_ref().map(|j| (j.copy, j.progress.fraction()))
    }

    /// The Save dialog is open.
    pub fn saving(&self) -> bool {
        self.save.is_some()
    }

    /// Stops the running job.
    pub fn stop(&mut self) {
        if let Some(j) = self.job.take() {
            j.cancel.cancel();
        }
    }

    fn say(&mut self, text: String, error: bool) {
        self.note = Some(Note {
            text,
            error,
            at: Instant::now(),
        });
    }

    /// Copies `blocks` (positions × field ids). `order`: field ids as shown; `names` by id.
    pub fn copy(
        &mut self,
        ctx: &egui::Context,
        from: &CopySource<'_>,
        blocks: Vec<CellBlock>,
        order: Vec<usize>,
        names: Vec<String>,
        ask: CopyAsk,
    ) {
        if blocks.is_empty() {
            self.say("Select cells to copy first.".to_owned(), true);
            return;
        }
        let rows = from.view.map_or(from.index.row_count(), |v| v.len());
        let segs = segments(&blocks, rows);
        // Bytes of the rows read (the work), and of the text it makes: the selected
        // fields' share of each row.
        let average = from.source.bytes().len() as u64 / from.index.row_count().max(1);
        let fields = from.index.expected_fields().max(1);
        let (mut size, mut text) = (0u64, 0u64);
        for s in &segs {
            let read = match from.view {
                None => bytes_covered(from.index, std::slice::from_ref(s)),
                Some(_) => (s.rows.end - s.rows.start).saturating_mul(average.max(1)),
            };
            size = size.saturating_add(read);
            let share = (s.fields.len() as u64).min(fields);
            text = text.saturating_add(read / fields * share);
        }
        if text > 2 * COPY_LIMIT as u64 {
            let e = Error::CopyTooLarge {
                limit_mb: (COPY_LIMIT >> 20) as u64,
            };
            self.say(e.to_string(), true);
            return;
        }
        self.stop();
        let run = move |source: &CsvSource,
                        index: &RowIndex,
                        edits: &Edits,
                        view: Option<&RowView>,
                        cancel: &CancelToken,
                        progress: &Progress| {
            let opts = CopyOptions {
                format: ask.format,
                headers: ask.headers,
                order: &order,
                names: &names,
                limit: COPY_LIMIT,
            };
            copy_text(
                Rows::of(source, index).with_edits(edits),
                view.map(RowView::rows),
                &blocks,
                &opts,
                cancel,
                progress,
            )
            .map(|c| Done::Copied(c, ask.format))
        };
        if size <= INLINE_BYTES {
            let view = from.view.map(|v| &**v);
            let r = run(
                from.source,
                from.index,
                from.edits,
                view,
                &CancelToken::new(),
                &Progress::default(),
            );
            self.finish(ctx, r);
            return;
        }
        let Some((source, index)) = from.shared else {
            self.say(
                "This selection can be copied once the rows are counted.".to_owned(),
                true,
            );
            return;
        };
        let (source, index, view) = (Arc::clone(source), Arc::clone(index), from.view.cloned());
        let edits = Arc::clone(from.edits);
        self.spawn(ctx, true, move |c, p| {
            run(&source, &index, &edits, view.as_deref(), c, p)
        });
    }

    /// Opens the Save dialog for an export of `source` (or takes [`export_path`]).
    ///
    /// [`export_path`]: Self::export_path
    pub fn choose_target(&mut self, ctx: &egui::Context, source: &Path) -> Option<PathBuf> {
        if let Some(p) = self.export_path.take() {
            return Some(p);
        }
        if self.save.is_none() {
            let stem = source
                .file_stem()
                .map_or_else(|| "export".into(), |s| s.to_string_lossy());
            let name = format!("{stem} (export).csv");
            self.save = SaveDialog::show(
                ctx,
                "Export rows",
                source.parent(),
                &name,
                ("CSV", &["csv"]),
            );
        }
        let chosen = self.save.as_ref()?.poll()?;
        self.save = None;
        chosen
    }

    /// Exports the rows shown to `target` on a worker, with their edits (`shared`: file,
    /// full index, edit layer). `open`: paths of every open file (never written).
    pub fn export(
        &mut self,
        ctx: &egui::Context,
        target: PathBuf,
        open: Vec<PathBuf>,
        shared: (&Arc<CsvSource>, &Arc<RowIndex>, &Arc<Edits>),
        view: Option<&Arc<RowView>>,
        opts: ExportOptions,
    ) {
        self.stop();
        let (source, index, view) = (Arc::clone(shared.0), Arc::clone(shared.1), view.cloned());
        let edits = Arc::clone(shared.2);
        self.spawn(ctx, false, move |c, p| {
            let mut refuse: Vec<&Path> = vec![source.path()];
            refuse.extend(open.iter().map(PathBuf::as_path));
            let rows = view.as_deref().map(RowView::rows);
            let data = Rows::of(&source, &index).with_edits(&edits);
            export_to_file(&target, &refuse, data, rows, &opts, c, p)
                .map(|s| Done::Exported(target.clone(), s))
        });
    }

    fn spawn(
        &mut self,
        ctx: &egui::Context,
        copy: bool,
        work: impl FnOnce(&CancelToken, &Progress) -> Result<Done, Error> + Send + 'static,
    ) {
        let cancel = CancelToken::new();
        let progress = Arc::new(Progress::default());
        let (tx, rx) = mpsc::channel();
        let (c, p, ctx2) = (cancel.clone(), Arc::clone(&progress), ctx.clone());
        let spawned = std::thread::Builder::new()
            .name("rowray-out".into())
            .spawn(move || {
                let _ = tx.send(work(&c, &p));
                ctx2.request_repaint();
            });
        match spawned {
            Ok(_) => {
                self.note = None;
                self.job = Some(Job {
                    copy,
                    cancel,
                    progress,
                    rx,
                });
                ctx.request_repaint_after(PROGRESS_REDRAW);
            }
            Err(e) => self.say(format!("Couldn't start: {e}"), true),
        }
    }

    /// Takes the worker's result when it is done.
    pub fn poll(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.job else {
            return;
        };
        match job.rx.try_recv() {
            Ok(r) => {
                self.job = None;
                self.finish(ctx, r);
            }
            Err(TryRecvError::Empty) => ctx.request_repaint_after(PROGRESS_REDRAW),
            Err(TryRecvError::Disconnected) => {
                self.job = None;
                self.say("Stopped.".to_owned(), true);
            }
        }
    }

    fn finish(&mut self, ctx: &egui::Context, r: Result<Done, Error>) {
        match r {
            Ok(Done::Copied(c, format)) => {
                let text = copied_note(&c, format);
                ctx.copy_text(c.text);
                self.say(text, false);
            }
            Ok(Done::Exported(path, s)) => self.say(exported_note(&path, &s), false),
            Err(Error::Cancelled) => self.say("Stopped. Nothing was written.".to_owned(), false),
            Err(e) => self.say(e.to_string(), true),
        }
    }
}

/// "Copied 26 rows × 3 columns as TSV", and what wasn't copied exactly.
pub fn copied_note(c: &Copied, format: CopyFormat) -> String {
    let mut text = if c.cells == 1 && c.rows == 1 {
        "Copied 1 cell".to_owned()
    } else {
        format!(
            "Copied {} {} × {} {} as {}",
            format_count(c.rows),
            plural(c.rows, "row"),
            c.columns,
            plural(c.columns as u64, "column"),
            format.name()
        )
    };
    if c.missing > 0 {
        text.push_str(&format!(
            " · {} {} missing in broken rows (left empty)",
            format_count(c.missing),
            plural(c.missing, "field")
        ));
    }
    if c.not_utf8 > 0 {
        text.push_str(&format!(
            " · {} {} with bytes that aren't UTF-8 (copied as �)",
            format_count(c.not_utf8),
            plural(c.not_utf8, "cell")
        ));
    }
    text
}

/// "Exported 231 503 rows to out.csv", and what was changed.
pub fn exported_note(path: &Path, s: &ExportStats) -> String {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into(),
    );
    let mut text = format!(
        "Exported {} {} to {name}",
        format_count(s.rows),
        plural(s.rows, "row")
    );
    if s.protected > 0 {
        text.push_str(&format!(
            " · {} {} got ' in front (formula protection)",
            format_count(s.protected),
            plural(s.protected, "value")
        ));
    }
    if s.short_rows > 0 {
        text.push_str(&format!(
            " · {} {} lacked a column (left empty)",
            format_count(s.short_rows),
            plural(s.short_rows, "row")
        ));
    }
    text
}

fn plural(n: u64, word: &str) -> String {
    if n == 1 {
        word.to_owned()
    } else {
        format!("{word}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_say_what_happened() {
        let c = Copied {
            rows: 26,
            columns: 3,
            cells: 78,
            missing: 2,
            not_utf8: 1,
            ..Copied::default()
        };
        let n = copied_note(&c, CopyFormat::Tsv);
        assert!(n.starts_with("Copied 26 rows × 3 columns as TSV"), "{n}");
        assert!(
            n.contains("2 fields missing in broken rows (left empty)"),
            "{n}"
        );
        assert!(n.contains("1 cell with bytes"), "{n}");
        let one = Copied {
            rows: 1,
            columns: 1,
            cells: 1,
            ..Copied::default()
        };
        assert_eq!(copied_note(&one, CopyFormat::Json), "Copied 1 cell");
        let s = ExportStats {
            rows: 1,
            protected: 3,
            short_rows: 0,
        };
        assert_eq!(
            exported_note(Path::new("/x/out.csv"), &s),
            "Exported 1 row to out.csv · 3 values got ' in front (formula protection)"
        );
    }
}
