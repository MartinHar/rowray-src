//! The Health page of a file (step 14, Split Desk mockup): "Health of file.csv", a line
//! that sums it up, the findings (each with Show rows), what is fine, then the column
//! profile ([`super::profile`]). The check runs on a worker when the page is first shown,
//! with progress and Stop; "Check again" runs it anew.

use std::sync::Arc;

use eframe::egui;
use rowray_core::check::{FileCheck, Finding, FindingKind, MAX_PROFILE_COLUMNS};
use rowray_core::view::RowSet;

use super::{View, profile};
use crate::grid::{GridState, HealthStatus, Page};
use crate::theme::{self, Tokens};
use crate::ui::{format_count, kit};

/// The Health view of the switch.
pub const HEALTH_VIEW: &str = "Health";
/// Button of a finding: the grid shows only its rows.
pub const SHOW_ROWS: &str = "Show rows";
/// Runs the check anew.
pub const CHECK_AGAIN: &str = "Check again";
/// Stops the running check.
pub const STOP_CHECK: &str = "Stop checking";
/// Heading of the findings.
pub const PROBLEMS: &str = "Problems";
/// Heading of the column profile.
pub const COLUMNS_HEADING: &str = "Columns";
/// Start of a row set's filter chip.
pub const ROWS_CHIP: &str = "Health:";
/// Share of the page the findings list may take before it scrolls…
const LIST_HEIGHT: f32 = 0.4;
/// …but at least this many findings are shown whole (a hidden finding is easy to miss:
/// the scroll bar only shows on hover).
const LIST_MIN_ROWS: f32 = 9.0;
/// Height of one finding's row (a button and the grid's spacing).
const FINDING_H: f32 = kit::CONTROL_H + 6.0;

/// Draws the Health page into the rest of `ui`.
pub(super) fn show(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    grid.health.sync(ui.ctx(), view.shared, &grid.formats);
    let t = theme::tokens(ui);
    if view.calm {
        super::health_calm::show(ui, grid, view, &t);
        return;
    }
    let name = view
        .source
        .path()
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(28, 18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            let status = grid.health.status();
            heading(ui, &t, grid, &name, &status);
            match status {
                HealthStatus::Done(check, _) => {
                    let columns = grid.columns().cloned();
                    if let Some(columns) = columns {
                        findings(ui, &t, grid, &check);
                        ui.add_space(10.0);
                        ui.label(crate::fonts::bold(COLUMNS_HEADING).size(14.0));
                        profile::table(ui, &t, grid, &check, &columns, view.file_id);
                    }
                }
                HealthStatus::Running(f) => {
                    ui.add(
                        egui::ProgressBar::new(f)
                            .desired_width(320.0)
                            .show_percentage(),
                    );
                }
                _ => {}
            }
        });
}

/// "Health of a.csv", the summary line, and Check again or Stop.
fn heading(ui: &mut egui::Ui, t: &Tokens, grid: &mut GridState, name: &str, status: &HealthStatus) {
    ui.horizontal(|ui| {
        ui.label(crate::fonts::bold(format!("Health of {name}")).size(19.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if matches!(status, HealthStatus::Running(_)) {
                if kit::button(ui, None, STOP_CHECK, None, false)
                    .on_hover_text("Stop the check; Check again starts it anew")
                    .clicked()
                {
                    grid.health.stop();
                }
            } else if !matches!(status, HealthStatus::Waiting)
                && kit::button(ui, None, CHECK_AGAIN, None, false)
                    .on_hover_text("Read every row again")
                    .clicked()
            {
                grid.health.again();
            }
        });
    });
    let line = match status {
        HealthStatus::NotChecked | HealthStatus::Running(_) => {
            "Reading every row on all cores. The file is only read, never changed.".to_owned()
        }
        HealthStatus::Waiting => "The check starts when every row is counted.".to_owned(),
        HealthStatus::Stopped => "Stopped. Check again to read every row.".to_owned(),
        HealthStatus::Failed(e) => e.clone(),
        HealthStatus::Done(c, took) => summary(c, took.as_secs_f64()),
    };
    let color = if matches!(status, HealthStatus::Failed(_)) {
        t.error
    } else {
        t.muted
    };
    ui.label(egui::RichText::new(line).color(color));
}

/// "2 problems that break rows, 2 to look at. Checked 5 111 750 rows in 6.2 s."
pub fn summary(c: &FileCheck, secs: f64) -> String {
    let breaking = c.breaking();
    let look = c.findings.len() - breaking;
    let plural =
        |n: usize, one: &str, many: &str| format!("{} {}", n, if n == 1 { one } else { many });
    let found = match (breaking, look) {
        (0, 0) => "No problems found.".to_owned(),
        (0, l) => format!(
            "Nothing breaks rows; {} to look at.",
            plural(l, "thing", "things")
        ),
        (b, 0) => format!("{} that break rows.", plural(b, "problem", "problems")),
        (b, l) => format!(
            "{} that break rows, {l} to look at.",
            plural(b, "problem", "problems")
        ),
    };
    let rows = if c.rows == 1 { "row" } else { "rows" };
    format!(
        "{found} Checked {} {rows} in {secs:.1} s.",
        format_count(c.rows)
    )
}

/// A finding in words.
pub fn finding_text(f: &Finding) -> String {
    let list = |cols: &[usize]| {
        cols.iter()
            .map(|c| (c + 1).to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    match &f.kind {
        FindingKind::FieldCount { fields, expected } => {
            format!("Wrong number of fields: {fields} instead of {expected}")
        }
        FindingKind::UnclosedQuote => {
            "Quote opened and never closed (the row runs to the end of the file)".to_owned()
        }
        FindingKind::InvalidUtf8 => {
            "Bytes that are not valid UTF-8 (marked in the grid)".to_owned()
        }
        FindingKind::Unreadable => "Characters that could not be read in this encoding".to_owned(),
        FindingKind::Spaces => format!(
            "Values with spaces at the start or end ({} {})",
            format_count(f.count),
            if f.count == 1 { "value" } else { "values" }
        ),
        FindingKind::EmptyRows => "Rows where every field is empty".to_owned(),
        FindingKind::BlankLines => format!(
            "Blank lines, skipped when reading ({} {})",
            format_count(f.count),
            if f.count == 1 { "line" } else { "lines" }
        ),
        FindingKind::MixedLineEnds { most } if f.rows.is_empty() => format!(
            "The header ends with another line ending than the rows ({})",
            most.name()
        ),
        FindingKind::MixedLineEnds { most } => {
            format!("Rows that don't end like most rows ({})", most.name())
        }
        FindingKind::DuplicateNames {
            name,
            columns: cols,
        } => format!(
            "Column name “{name}” is used {} times (columns {})",
            cols.len(),
            list(cols)
        ),
        FindingKind::EmptyNames { columns: cols } if cols.len() == 1 => {
            format!("Column {} has no name", list(cols))
        }
        FindingKind::EmptyNames { columns: cols } => {
            format!("Columns {} have no name", list(cols))
        }
    }
}

/// What a finding's tooltip adds.
pub(super) fn finding_hint(f: &Finding) -> &'static str {
    match &f.kind {
        FindingKind::FieldCount { .. } => {
            "Values of these rows land in the wrong columns. Rows are shown as read, never dropped."
        }
        FindingKind::UnclosedQuote => {
            "A quote that never closes makes the rest of the file one value."
        }
        FindingKind::InvalidUtf8 => {
            "The file is read as UTF-8, but these rows hold other bytes. Try another encoding in the status bar if much of the text looks wrong."
        }
        FindingKind::Unreadable => {
            "Try another encoding in the status bar if the text looks wrong."
        }
        FindingKind::Spaces => "Spaces, tabs or non-breaking spaces. Show spaces marks them.",
        FindingKind::EmptyRows => "Every field of these rows is empty.",
        FindingKind::BlankLines => "Show rows shows the rows just before the blank lines.",
        FindingKind::MixedLineEnds { .. } => "Line endings: CRLF (Windows), LF or CR.",
        FindingKind::DuplicateNames { .. } | FindingKind::EmptyNames { .. } => "In the header row.",
    }
}

/// The findings table, then what is fine.
fn findings(ui: &mut egui::Ui, t: &Tokens, grid: &mut GridState, c: &Arc<FileCheck>) {
    ui.add_space(4.0);
    if !c.findings.is_empty() {
        ui.label(crate::fonts::bold(PROBLEMS).size(14.0));
        // Rows: the headings and every finding.
        let need = (c.findings.len() as f32 + 1.0) * FINDING_H;
        let max = (ui.available_height() * LIST_HEIGHT).max(LIST_MIN_ROWS * FINDING_H);
        let mut show: Option<RowSet> = None;
        egui::ScrollArea::vertical()
            .id_salt("health-findings")
            .max_height(max)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Grid::new("health-findings-grid")
                    .num_columns(5)
                    .spacing([14.0, 6.0])
                    .striped(false)
                    .show(ui, |ui| {
                        ui.weak("");
                        ui.weak("Finding");
                        ui.weak("Rows");
                        ui.weak("First at");
                        ui.weak("");
                        ui.end_row();
                        for f in &c.findings {
                            if let Some(set) = finding_row(ui, t, f) {
                                show = Some(set);
                            }
                            ui.end_row();
                        }
                    });
            });
        if need > max {
            ui.label(
                egui::RichText::new(format!(
                    "{} findings in all: scroll the list to see every one.",
                    c.findings.len()
                ))
                .color(t.muted),
            );
        }
        if let Some(set) = show {
            grid.view.show_rows(set);
            grid.page = Page::Data;
        }
    }
    let fine = fine_line(c);
    if !fine.is_empty() {
        ui.horizontal(|ui| {
            paint_mark(ui, t, Mark::Fine);
            ui.label(egui::RichText::new(fine).color(t.muted));
        });
    }
    if c.not_profiled > 0 {
        ui.label(
            egui::RichText::new(format!(
                "{} columns past the first {} are not profiled.",
                format_count(c.not_profiled),
                format_count(MAX_PROFILE_COLUMNS as u64)
            ))
            .color(t.warn),
        );
    }
}

/// One finding: mark, words, rows, first row, Show rows. Returns the rows to show.
fn finding_row(ui: &mut egui::Ui, t: &Tokens, f: &Finding) -> Option<RowSet> {
    let mark = if f.kind.breaks_rows() {
        Mark::Breaks
    } else {
        Mark::Look
    };
    paint_mark(ui, t, mark);
    let text = finding_text(f);
    ui.label(&text).on_hover_text(finding_hint(f));
    let header = f.rows.is_empty();
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(if header {
            "—".to_owned()
        } else {
            format_count(f.rows.len() as u64)
        });
    });
    match f.rows.first() {
        Some(&r) => ui.monospace(format!("row {}", format_count(u64::from(r) + 1))),
        None => ui.weak("header"),
    };
    if header {
        ui.label("");
        return None;
    }
    kit::button(ui, None, SHOW_ROWS, None, false)
        .on_hover_text("Show only these rows in the grid")
        .clicked()
        .then(|| RowSet::new(format!("{ROWS_CHIP} {text}"), Arc::clone(&f.rows)))
}

/// The mark in front of a finding (drawn: the fonts have no such symbols).
#[derive(Clone, Copy)]
pub(super) enum Mark {
    /// A red dot: breaks rows.
    Breaks,
    /// An amber triangle: to look at.
    Look,
    /// A green tick: fine.
    Fine,
}

fn paint_mark(ui: &mut egui::Ui, t: &Tokens, mark: Mark) {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    paint_mark_at(ui.painter(), t, mark, rect);
    let what = match mark {
        Mark::Breaks => "Breaks rows: values land in the wrong columns",
        Mark::Look => "To look at",
        Mark::Fine => "Fine",
    };
    r.on_hover_text(what);
}

/// Paints `mark` in `rect`.
pub(super) fn paint_mark_at(p: &egui::Painter, t: &Tokens, mark: Mark, rect: egui::Rect) {
    let c = rect.center();
    match mark {
        Mark::Breaks => {
            p.circle_filled(c, 4.5, t.error);
        }
        Mark::Look => {
            let pts = vec![
                egui::pos2(c.x, c.y - 5.0),
                egui::pos2(c.x + 5.0, c.y + 4.0),
                egui::pos2(c.x - 5.0, c.y + 4.0),
            ];
            p.add(egui::Shape::convex_polygon(pts, t.warn, egui::Stroke::NONE));
        }
        Mark::Fine => {
            let s = egui::Stroke::new(1.8, t.added);
            p.line_segment(
                [egui::pos2(c.x - 4.5, c.y), egui::pos2(c.x - 1.0, c.y + 3.5)],
                s,
            );
            p.line_segment(
                [
                    egui::pos2(c.x - 1.0, c.y + 3.5),
                    egui::pos2(c.x + 5.0, c.y - 4.0),
                ],
                s,
            );
        }
    }
}

/// What is fine: "every row has 20 fields · line endings: all LF · header: 20 unique names".
pub(super) fn fine_line(c: &FileCheck) -> String {
    let mut parts = Vec::new();
    if c.breaking() == 0 && c.rows > 0 {
        let n = c.columns.len() as u64 + c.not_profiled;
        parts.push(format!(
            "every row has {} field{}",
            format_count(n),
            if n == 1 { "" } else { "s" }
        ));
    }
    if !c.line_ends.mixed()
        && let Some(most) = c.line_ends.most()
    {
        parts.push(format!("line endings: all {}", most.name()));
    }
    let header_ok = !c.findings.iter().any(|f| {
        matches!(
            f.kind,
            FindingKind::DuplicateNames { .. } | FindingKind::EmptyNames { .. }
        )
    });
    if let Some(n) = c.header_names.filter(|_| header_ok) {
        parts.push(format!("header: {} unique names", format_count(n as u64)));
    }
    let mut s = parts.join(" · ");
    if let Some(first) = s.get(..1) {
        s = first.to_uppercase() + &s[1..];
    }
    s
}
