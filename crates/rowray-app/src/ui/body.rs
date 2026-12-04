//! The centre: drop hint, progress with Cancel, errors, the Reload banner and a summary of
//! the shown file (the grid replaces the summary in step 06).

use eframe::egui;
use rowray_core::{CsvSource, FieldParser, FileChange, Record, RowIndex};

use crate::app::{Action, RowrayApp};
use crate::open_file::{FileState, OpenFile};
use crate::theme;
use crate::ui::{delimiter_name, format_bytes, format_count};

/// Text shown when no file is open.
pub const EMPTY_HINT: &str = "Drop a CSV file here";
/// Label of the Cancel button while a file opens.
pub const CANCEL_LABEL: &str = "Cancel";
/// Label of the Reload button in the "changed on disk" banner.
pub const RELOAD_LABEL: &str = "Reload";
/// Column names listed in the summary before "… and N more".
const MAX_COLUMNS_LISTED: usize = 60;
/// Broken rows listed in the summary.
const MAX_BROKEN_LISTED: usize = 5;

pub(super) fn draw(ui: &mut egui::Ui, app: &RowrayApp, actions: &mut Vec<Action>) {
    let Some(file) = app.active_file() else {
        empty(ui, actions);
        return;
    };
    if let Some(change) = file.change {
        banner(ui, file.id, change, actions);
        ui.add_space(10.0);
    }
    match &file.state {
        FileState::Opening => progress(ui, file, "Opening…", actions),
        FileState::Indexing { source, first } => {
            progress(ui, file, "Counting rows…", actions);
            ui.add_space(12.0);
            summary(ui, file, source, first, false);
        }
        FileState::Ready {
            source,
            index,
            took,
        } => {
            ui.weak(format!("Indexed in {:.2} s", took.as_secs_f64()));
            summary(ui, file, source, index, true);
        }
        FileState::Failed { message } => failed(
            ui,
            file,
            message,
            app.settings.recent_files.contains(&file.path),
            actions,
        ),
        FileState::Cancelled => {
            ui.heading(&file.name);
            ui.label("Opening was cancelled.");
            ui.horizontal(|ui| {
                if ui.button("Open again").clicked() {
                    actions.push(Action::Reload(file.id));
                }
                if ui.button("Close").clicked() {
                    actions.push(Action::Close(file.id));
                }
            });
        }
    }
}

fn empty(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() / 2.0 - 50.0).max(0.0));
        ui.label(egui::RichText::new(EMPTY_HINT).size(18.0).weak());
        ui.add_space(6.0);
        let shortcut = ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            egui::Key::O,
        ));
        if ui.button(format!("or open one… ({shortcut})")).clicked() {
            actions.push(Action::OpenDialog);
        }
    });
}

fn banner(ui: &mut egui::Ui, id: u64, change: FileChange, actions: &mut Vec<Action>) {
    let t = theme::tokens(ui);
    let text = match change {
        FileChange::Modified => "This file changed on disk. Reload to see the new content.",
        FileChange::Truncated => {
            "This file got shorter on disk. Rows past the new end show as empty. Reload it."
        }
        FileChange::Missing => "This file was moved or deleted. Rowray still shows what it read.",
        FileChange::Unchanged => return,
    };
    egui::Frame::new()
        .fill(t.warn_bg)
        .corner_radius(theme::ROUNDING)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(text).color(t.warn));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Dismiss").clicked() {
                        actions.push(Action::DismissChange(id));
                    }
                    if change != FileChange::Missing && ui.button(RELOAD_LABEL).clicked() {
                        actions.push(Action::Reload(id));
                    }
                });
            });
        });
}

fn progress(ui: &mut egui::Ui, file: &OpenFile, what: &str, actions: &mut Vec<Action>) {
    let (fraction, elapsed) = file.progress().unwrap_or((0.0, Default::default()));
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(format!("{what} {}", file.name));
    });
    ui.horizontal(|ui| {
        ui.add(
            egui::ProgressBar::new(fraction)
                .desired_width(320.0)
                .show_percentage(),
        );
        ui.weak(format!("{:.1} s", elapsed.as_secs_f64()));
        if ui.button(CANCEL_LABEL).clicked() {
            actions.push(Action::Cancel(file.id));
        }
    });
}

fn failed(
    ui: &mut egui::Ui,
    file: &OpenFile,
    message: &str,
    recent: bool,
    actions: &mut Vec<Action>,
) {
    let t = theme::tokens(ui);
    ui.heading(&file.name);
    ui.label(egui::RichText::new(message).color(t.error));
    ui.weak(file.path.display().to_string());
    ui.horizontal(|ui| {
        if ui.button("Try again").clicked() {
            actions.push(Action::Reload(file.id));
        }
        if recent && ui.button("Remove from Recent").clicked() {
            actions.push(Action::RemoveRecent(file.path.clone()));
            actions.push(Action::Close(file.id));
        }
        if ui.button("Close").clicked() {
            actions.push(Action::Close(file.id));
        }
    });
}

/// What was detected and counted. `complete`: `index` is the full index.
fn summary(
    ui: &mut egui::Ui,
    file: &OpenFile,
    source: &CsvSource,
    index: &RowIndex,
    complete: bool,
) {
    let t = theme::tokens(ui);
    let d = source.dialect();
    ui.heading(&file.name);
    ui.weak(file.path.display().to_string());
    ui.add_space(8.0);
    for w in source.warnings() {
        ui.label(egui::RichText::new(w.to_string()).color(t.warn));
    }
    let mut encoding = source.encoding().name().to_owned();
    if source.has_bom() {
        encoding.push_str(" with BOM");
    }
    if source.is_converted() {
        encoding.push_str(" (read through a converted copy)");
    }
    let rows = if complete {
        format_count(index.row_count())
    } else {
        format!(
            "counting… (first {} shown)",
            format_count(index.row_count())
        )
    };
    let broken = index.broken();
    let facts: [(&str, String); 7] = [
        ("Size", format_bytes(source.file_len())),
        ("Encoding", encoding),
        ("Delimiter", delimiter_name(d.delimiter)),
        (
            "Header row",
            if d.has_header { "yes" } else { "no" }.to_owned(),
        ),
        (
            "Line ending",
            d.line_ending.map_or("none", |l| l.name()).to_owned(),
        ),
        ("Rows", rows),
        ("Columns", format_count(index.expected_fields())),
    ];
    egui::Grid::new(("facts", file.id))
        .num_columns(2)
        .spacing([24.0, 6.0])
        .show(ui, |ui| {
            for (k, v) in facts {
                ui.weak(k);
                ui.label(v);
                ui.end_row();
            }
            ui.weak("Broken rows");
            if broken.is_empty() {
                ui.label(if complete { "none" } else { "none so far" });
            } else {
                ui.label(egui::RichText::new(format_count(broken.len() as u64)).color(t.warn));
            }
            ui.end_row();
        });
    if !broken.is_empty() {
        ui.add_space(6.0);
        for b in broken.iter().take(MAX_BROKEN_LISTED) {
            ui.weak(format!(
                "Line {}: {} ({} fields, expected {})",
                format_count(b.line),
                b.kind.describe(),
                b.fields,
                index.expected_fields()
            ));
        }
        if broken.len() > MAX_BROKEN_LISTED {
            ui.weak(format!(
                "… and {} more",
                format_count((broken.len() - MAX_BROKEN_LISTED) as u64)
            ));
        }
    }
    ui.add_space(12.0);
    ui.weak("Columns");
    columns(ui, source, index);
    ui.add_space(12.0);
    ui.weak("The table of rows comes with the grid view (next build).");
}

/// Column names from the header row, as stored (or "Column N" without a header).
fn columns(ui: &mut egui::Ui, source: &CsvSource, index: &RowIndex) {
    let count = index.expected_fields() as usize;
    let mut names: Vec<String> = Vec::new();
    if let Some(range) = index.header_range() {
        let mut parser = FieldParser::new(source.dialect().delimiter);
        let mut record = Record::default();
        parser.parse(&source.bytes()[range], &mut record);
        names.extend(
            record
                .iter()
                .take(MAX_COLUMNS_LISTED)
                .map(|f| String::from_utf8_lossy(f).into_owned()),
        );
    } else {
        names.extend((1..=count.min(MAX_COLUMNS_LISTED)).map(|i| format!("Column {i}")));
    }
    ui.horizontal_wrapped(|ui| {
        for name in &names {
            ui.add(egui::Label::new(egui::RichText::new(name).monospace()).truncate())
                .on_hover_text(name);
        }
        if count > names.len() {
            ui.weak(format!(
                "… and {} more",
                format_count((count - names.len()) as u64)
            ));
        }
    });
}
