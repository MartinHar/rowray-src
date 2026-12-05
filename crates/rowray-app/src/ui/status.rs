//! Status bar: rows and columns of the shown file and how far its job got; encoding,
//! delimiter and header row (the detection overrides: a change opens the file again); then
//! the totals of the selection (click a value to copy it, click Skipped to list the cells
//! left out).

use std::time::{Duration, Instant};

use eframe::egui::{self, RichText, Sense};
use rowray_core::{DELIMITERS, Decimal, OpenOptions, TextEncoding, Totals};

use crate::app::{Action, RowrayApp};
use crate::grid::{GridState, TotalsStatus};
use crate::open_file::{FileState, OpenFile};
use crate::theme;
use crate::ui::{delimiter_name, format_bytes, format_count, format_decimal};

/// Status bar: the label before the sum.
pub const SUM_LABEL: &str = "Sum";
/// Status bar: the skipped cells (click to list them).
pub const SKIPPED_LABEL: &str = "Skipped";
/// Status bar: start of the mixed-currency warning.
pub const MIXED_CURRENCIES: &str = "Mixed currencies";
/// Status bar: cancel the running totals.
pub const TOTALS_CANCEL: &str = "Stop adding up";
/// Name of the encoding menu.
pub const ENCODING_LABEL: &str = "Encoding";
/// Name of the delimiter menu.
pub const DELIMITER_LABEL: &str = "Delimiter";
/// The header row checkbox.
pub const HEADER_LABEL: &str = "Header row";
/// How long "Copied" shows after a click.
const COPIED_FOR: Duration = Duration::from_millis(1500);

pub(super) fn draw(ui: &mut egui::Ui, app: &mut RowrayApp, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let file = app
            .active
            .and_then(|id| app.files.iter_mut().find(|f| f.id == id));
        let Some(file) = file else {
            let n = app.files.len();
            let text = match n {
                0 => "No file open".to_owned(),
                1 => "1 file open".to_owned(),
                n => format!("{n} files open"),
            };
            ui.weak(text);
            return;
        };
        let mut parts: Vec<String> = Vec::new();
        match &file.state {
            FileState::Opening => parts.push("Opening…".to_owned()),
            FileState::Indexing { .. } => {
                let pct = file.progress().map_or(0.0, |(f, _)| f * 100.0);
                parts.push(format!("Rows: counting… {pct:.0} %"));
            }
            FileState::Ready { index, .. } => {
                parts.push(format!("{} rows", format_count(index.row_count())));
                parts.push(format!("{} columns", format_count(index.expected_fields())));
                let broken = index.broken().len() as u64;
                if broken > 0 {
                    parts.push(format!("{} broken", format_count(broken)));
                }
            }
            FileState::Failed { .. } => parts.push("Couldn't open".to_owned()),
            FileState::Cancelled => parts.push("Cancelled".to_owned()),
        }
        if let Some(source) = file.state.source() {
            parts.push(format_bytes(source.file_len()));
        }
        ui.label(RichText::new(parts.join("  ·  ")).strong());
        if file.state.source().is_some() {
            overrides(ui, file, actions);
        }
        totals(ui, &mut file.grid);
    });
}

/// Encoding, delimiter and header row: the detected (or chosen) value is shown; "Auto"
/// goes back to detection. A change opens the file again.
fn overrides(ui: &mut egui::Ui, file: &OpenFile, actions: &mut Vec<Action>) {
    let source = file.state.source();
    let opts = &file.options;
    let id = file.id;
    let set = |actions: &mut Vec<Action>, f: &dyn Fn(&mut OpenOptions)| {
        let mut o = opts.clone();
        f(&mut o);
        actions.push(Action::SetOptions(id, o));
    };
    let shown = |chosen: bool, value: String| {
        if chosen {
            value
        } else {
            format!("{value} (auto)")
        }
    };

    let current = source.map(|s| s.encoding());
    let text = current.map_or_else(
        || "Auto".to_owned(),
        |e| shown(opts.encoding.is_some(), e.name().to_owned()),
    );
    let label = ui.weak(ENCODING_LABEL);
    egui::ComboBox::from_id_salt(("encoding", id))
        .selected_text(text)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(opts.encoding.is_none(), "Auto")
                .clicked()
            {
                set(actions, &|o| o.encoding = None);
            }
            for e in TextEncoding::ALL {
                if ui
                    .selectable_label(opts.encoding == Some(e), e.name())
                    .clicked()
                {
                    set(actions, &|o| o.encoding = Some(e));
                }
            }
        })
        .response
        .labelled_by(label.id);

    let current = source.map(|s| s.dialect().delimiter);
    let text = current.map_or_else(
        || "Auto".to_owned(),
        |d| shown(opts.delimiter.is_some(), delimiter_name(d)),
    );
    let label = ui.weak(DELIMITER_LABEL);
    egui::ComboBox::from_id_salt(("delimiter", id))
        .selected_text(text)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(opts.delimiter.is_none(), "Auto")
                .clicked()
            {
                set(actions, &|o| o.delimiter = None);
            }
            for d in DELIMITERS {
                if ui
                    .selectable_label(opts.delimiter == Some(d), delimiter_name(d))
                    .clicked()
                {
                    set(actions, &|o| o.delimiter = Some(d));
                }
            }
        })
        .response
        .labelled_by(label.id);

    let mut header = source.map_or(opts.has_header.unwrap_or(true), |s| s.dialect().has_header);
    let tip = if opts.has_header.is_some() {
        "First row holds the column names (your choice)"
    } else {
        "First row holds the column names (detected)"
    };
    if ui
        .checkbox(&mut header, HEADER_LABEL)
        .on_hover_text(tip)
        .changed()
    {
        set(actions, &|o| o.has_header = Some(header));
    }
    if let Some(le) = source.and_then(|s| s.dialect().line_ending) {
        ui.weak(le.name());
    }
}

fn totals(ui: &mut egui::Ui, grid: &mut GridState) {
    let status = grid.totals.status();
    if status == TotalsStatus::None {
        return;
    }
    ui.separator();
    match status {
        TotalsStatus::None => {}
        TotalsStatus::Waiting => {
            ui.weak("Totals once the rows are counted…");
        }
        TotalsStatus::Running(f) => {
            ui.add(egui::ProgressBar::new(f).desired_width(80.0));
            ui.weak(format!("Adding up… {:.0} %", f * 100.0));
            if ui.small_button(TOTALS_CANCEL).clicked() {
                grid.totals.cancel();
            }
        }
        TotalsStatus::Cancelled => {
            ui.weak("Totals stopped");
            if ui.small_button("Add up again").clicked() {
                grid.totals.retry();
            }
        }
        TotalsStatus::Done(t) => done(ui, grid, &t),
    }
}

fn done(ui: &mut egui::Ui, grid: &mut GridState, t: &Totals) {
    let tk = theme::tokens(ui);
    if t.overflow {
        ui.label(RichText::new("Sum too large to add exactly").color(tk.warn))
            .on_hover_text(
                "The sum needs more than 28 digits; no total is shown rather than a rounded one.",
            );
    } else if t.numeric > 0 {
        let mut tip = String::from("Exact decimal sum of the numeric cells.");
        if t.percent > 0 {
            tip.push_str(&format!(
                "\nIncludes {} percent cells read as fractions (12% = 0.12).",
                format_count(t.percent)
            ));
        }
        value(ui, SUM_LABEL, &t.sum, &tip);
        if let Some(avg) = t.average() {
            value(ui, "Average", &avg, "Sum ÷ numeric count, to 10 decimals.");
        }
        if let (Some(min), Some(max)) = (t.min, t.max) {
            value(ui, "Min", &min, "Smallest number.");
            value(ui, "Max", &max, "Largest number.");
        }
    }
    count(
        ui,
        "Count",
        t.count,
        &format!(
            "Non-empty cells. {} empty cells are not counted.",
            format_count(t.empty)
        ),
    );
    count(ui, "Numeric", t.numeric, "Cells used in the sum.");
    let skipped = format!("{SKIPPED_LABEL} {}", format_count(t.skipped));
    let text = if t.skipped > 0 {
        RichText::new(skipped).color(tk.warn).underline()
    } else {
        RichText::new(skipped)
    };
    let r = ui.add(egui::Label::new(text).sense(Sense::click()));
    if t.skipped > 0 {
        let r =
            r.on_hover_text("Cells that aren't numbers, left out of the sum. Click to list them.");
        if r.clicked() {
            grid.skipped_open = true;
        }
    }
    if t.missing > 0 {
        ui.weak(format!("{} missing fields", format_count(t.missing)))
            .on_hover_text("Selected fields that broken rows don't have. Not counted.");
    }
    if t.mixed_currencies() {
        let codes: Vec<String> = t.currencies.iter().map(|(c, _)| c.to_string()).collect();
        let detail: Vec<String> = t
            .currencies
            .iter()
            .map(|(c, n)| format!("{c}: {} cells", format_count(*n)))
            .collect();
        ui.label(RichText::new(format!("{MIXED_CURRENCIES}: {}", codes.join(", "))).color(tk.warn))
            .on_hover_text(format!(
                "The sum adds amounts in different currencies.\n{}",
                detail.join("\n")
            ));
    }
    copied_note(ui);
}

/// `Sum 1 234.50`: click copies `1234.50`.
fn value(ui: &mut egui::Ui, label: &str, v: &Decimal, tip: &str) {
    let plain = v.to_string();
    let r = ui
        .add(egui::Label::new(format!("{label} {}", format_decimal(v))).sense(Sense::click()))
        .on_hover_text(format!("{tip}\nClick to copy {plain}"));
    if r.clicked() {
        copy(ui, plain);
    }
}

fn count(ui: &mut egui::Ui, label: &str, n: u64, tip: &str) {
    let r = ui
        .add(egui::Label::new(format!("{label} {}", format_count(n))).sense(Sense::click()))
        .on_hover_text(format!("{tip}\nClick to copy {n}"));
    if r.clicked() {
        copy(ui, n.to_string());
    }
}

fn copy_id() -> egui::Id {
    egui::Id::unique("status-copied")
}

fn copy(ui: &egui::Ui, text: String) {
    ui.ctx().copy_text(text);
    ui.data_mut(|d| d.insert_temp(copy_id(), Instant::now()));
}

fn copied_note(ui: &mut egui::Ui) {
    let at: Option<Instant> = ui.data(|d| d.get_temp(copy_id()));
    if let Some(at) = at {
        let left = COPIED_FOR.saturating_sub(at.elapsed());
        if left.is_zero() {
            ui.data_mut(|d| d.remove::<Instant>(copy_id()));
        } else {
            ui.weak("Copied");
            ui.ctx().request_repaint_after(left);
        }
    }
}
