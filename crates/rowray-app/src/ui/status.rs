//! Status bar: what the shown file is and how far its job got; then the totals of the
//! selection (click a value to copy it, click Skipped to list the cells left out).

use std::time::{Duration, Instant};

use eframe::egui::{self, RichText, Sense};
use rowray_core::{Decimal, Totals};

use crate::app::RowrayApp;
use crate::grid::{GridState, TotalsStatus};
use crate::open_file::FileState;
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
/// How long "Copied" shows after a click.
const COPIED_FOR: Duration = Duration::from_millis(1500);

pub(super) fn draw(ui: &mut egui::Ui, app: &mut RowrayApp) {
    ui.horizontal(|ui| {
        let Some(id) = app.active else {
            ui.weak("No file open");
            return;
        };
        let Some(file) = app.files.iter_mut().find(|f| f.id == id) else {
            ui.weak("No file open");
            return;
        };
        let mut parts: Vec<String> = Vec::new();
        if let Some(source) = file.state.source() {
            let d = source.dialect();
            parts.push(format_bytes(source.file_len()));
            parts.push(source.encoding().name().to_owned());
            parts.push(delimiter_name(d.delimiter));
            if let Some(le) = d.line_ending {
                parts.push(le.name().to_owned());
            }
        }
        match &file.state {
            FileState::Opening => parts.push("opening…".to_owned()),
            FileState::Indexing { .. } => {
                let pct = file.progress().map_or(0.0, |(f, _)| f * 100.0);
                parts.push(format!("counting rows… {pct:.0} %"));
            }
            FileState::Ready { index, .. } => {
                parts.push(format!("{} rows", format_count(index.row_count())));
                parts.push(format!("{} columns", format_count(index.expected_fields())));
                let broken = index.broken().len() as u64;
                if broken > 0 {
                    parts.push(format!("{} broken", format_count(broken)));
                }
            }
            FileState::Failed { .. } => parts.push("couldn't open".to_owned()),
            FileState::Cancelled => parts.push("cancelled".to_owned()),
        }
        ui.weak(parts.join("  ·  "));
        totals(ui, &mut file.grid);
    });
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
