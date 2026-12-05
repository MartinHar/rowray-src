//! Copy and export (step 10), as in the Split Desk mockup: the "Copy and export" dialog
//! (Copy selection: format, With headers, a preview; Export rows: which rows and columns,
//! formula protection), the copy and export each frame asks for, and the note at the
//! bottom of the grid with the progress of a job (and Stop) or how it went.

use eframe::egui::{self, RichText};
use rowray_core::stats::segments;
use rowray_core::{CancelToken, CellBlock, CopyFormat, CopyOptions, ExportOptions, Progress};

use super::View;
use crate::grid::GridState;
use crate::grid::out::{CopyAsk, CopySource, ExportColumns, NOTE_FOR, Tab};
use crate::theme;
use crate::ui::{format_count, kit};

/// Title of the dialog.
pub const OUT_TITLE: &str = "Copy and export";
/// Toolbar button: the dialog on its Copy tab.
pub const COPY_BUTTON: &str = "Copy";
/// Toolbar button: the dialog on its Export tab.
pub const EXPORT_BUTTON: &str = "Export";
/// The dialog's Copy tab.
pub const COPY_TAB: &str = "Copy selection";
/// The dialog's Export tab.
pub const EXPORT_TAB: &str = "Export rows";
/// Checkbox: copy with the column names.
pub const WITH_HEADERS: &str = "With headers";
/// Checkbox: formula protection.
pub const PROTECT: &str = "Protect against spreadsheet formulas";
/// Export option: every column.
pub const EVERY_COLUMN: &str = "Every column, in file order";
/// Export option: the columns shown.
pub const SHOWN_COLUMNS: &str = "The columns shown, in this order";
/// The dialog's Export button.
pub const EXPORT_GO: &str = "Export…";
/// Stops a running copy or export.
pub const STOP_OUT: &str = "Stop";
/// Closes the note.
pub const CLOSE_NOTE: &str = "Close note";
/// Rows in the preview.
const PREVIEW_ROWS: u64 = 4;
/// Characters per preview line.
const PREVIEW_CHARS: usize = 110;

/// Format choice with its hint, as in the mockup.
fn format_label(f: CopyFormat) -> &'static str {
    match f {
        CopyFormat::Tsv => "TSV · for Excel",
        CopyFormat::Csv => "CSV",
        CopyFormat::Json => "JSON",
        CopyFormat::Markdown => "Markdown · for Jira",
    }
}

/// The selection as blocks, or the cursor's cell when nothing is selected.
fn blocks(grid: &GridState, view: &View<'_>) -> Vec<CellBlock> {
    let total = grid.row_total(view.index);
    let visible = grid.layout.visible();
    if grid.selection.is_empty()
        && let Some((r, c)) = grid.cursor
        && let Some(&id) = visible.get(c)
        && r < total
    {
        return vec![CellBlock {
            rows: r..r + 1,
            fields: vec![id],
        }];
    }
    grid.selection.blocks(visible, total)
}

/// Column names by id.
fn names(grid: &GridState) -> Vec<String> {
    grid.columns().map_or_else(Vec::new, |c| {
        (0..c.len()).map(|id| c.name(id).to_owned()).collect()
    })
}

/// Runs the copy or export asked for this frame and takes finished jobs.
pub(super) fn sync(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>) {
    if let Some(ask) = grid.out.ask_copy.take() {
        let from = CopySource {
            source: view.source,
            index: view.index,
            shared: view.shared,
            view: grid.view.current(),
        };
        let (b, order, n) = (
            blocks(grid, view),
            grid.layout.visible().to_vec(),
            names(grid),
        );
        grid.out.copy(ctx, &from, b, order, n, ask);
    }
    if grid.out.ask_export {
        match view.shared {
            None => grid.out.ask_export = false,
            Some(shared) => {
                if let Some(target) = grid.out.choose_target(ctx, view.source.path()) {
                    grid.out.ask_export = false;
                    let mut opts = ExportOptions::like(view.source);
                    opts.protect_formulas = grid.out.protect;
                    if grid.out.columns == ExportColumns::Shown {
                        opts.fields = Some(grid.layout.visible().to_vec());
                    }
                    let open = view.open_paths.to_vec();
                    let rows = grid.view.current().cloned();
                    grid.out
                        .export(ctx, target, open, shared, rows.as_ref(), opts);
                } else if !grid.out.saving() {
                    // The Save dialog was cancelled (or couldn't open).
                    grid.out.ask_export = false;
                }
            }
        }
    }
    grid.out.poll(ctx);
}

/// The note at the bottom of the grid: a running job with Stop, or how the last one went.
pub(super) fn note(ui: &mut egui::Ui, grid: &mut GridState) {
    let running = grid.out.running();
    let note = grid.out.note.clone();
    if running.is_none() {
        match &note {
            None => return,
            Some(n) if !n.error && n.at.elapsed() > NOTE_FOR => {
                grid.out.note = None;
                return;
            }
            Some(n) if !n.error => {
                ui.ctx()
                    .request_repaint_after(NOTE_FOR.saturating_sub(n.at.elapsed()));
            }
            Some(_) => {}
        }
    }
    let t = theme::tokens(ui);
    let fill = if note.as_ref().is_some_and(|n| n.error) && running.is_none() {
        t.warn_bg
    } else {
        t.panel
    };
    egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, t.line))
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some((copy, f)) = running {
                    ui.spinner();
                    let what = if copy { "Copying…" } else { "Exporting…" };
                    ui.label(format!("{what} {:.0} %", f * 100.0));
                    ui.add(egui::ProgressBar::new(f).desired_width(160.0));
                    if ui.button(STOP_OUT).clicked() {
                        grid.out.stop();
                        grid.out.note = None;
                    }
                } else if let Some(n) = &note {
                    let color = if n.error { t.warn } else { t.text };
                    ui.label(RichText::new(&n.text).color(color));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::icon_button(ui, kit::Icon::Close, CLOSE_NOTE, true).clicked() {
                            grid.out.note = None;
                        }
                    });
                }
            });
        });
}

/// The "Copy and export" dialog, when open.
pub(super) fn dialog(ctx: &egui::Context, grid: &mut GridState, view: &View<'_>) {
    let Some(tab) = grid.out.dialog else {
        return;
    };
    let mut close = false;
    let modal = egui::Modal::new(egui::Id::unique(("out-dialog", view.file_id))).show(ctx, |ui| {
        let t = theme::tokens(ui);
        ui.set_width(520.0);
        ui.horizontal(|ui| {
            kit::icon(ui, kit::Icon::Export, t.text);
            ui.label(RichText::new(OUT_TITLE).strong().size(14.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::icon_button(ui, kit::Icon::Close, "Close", true).clicked() {
                    close = true;
                }
            });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            for (k, name) in [(Tab::Copy, COPY_TAB), (Tab::Export, EXPORT_TAB)] {
                if kit::button(ui, None, name, None, tab == k).clicked() {
                    grid.out.dialog = Some(k);
                }
            }
        });
        ui.add_space(10.0);
        let go = match tab {
            Tab::Copy => copy_tab(ui, grid, view, &t),
            Tab::Export => export_tab(ui, grid, view, &t),
        };
        ui.add_space(10.0);
        ui.separator();
        ui.horizontal(|ui| {
            let hint = match tab {
                Tab::Copy => "Copies up to 50 MB; export larger selections to a file.".to_owned(),
                Tab::Export if view.shared.is_none() => {
                    "Export is ready once the rows are counted.".to_owned()
                }
                Tab::Export => "Writes a new file. The source file is never changed.".to_owned(),
            };
            ui.label(RichText::new(hint).size(11.5).color(t.muted));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (label, icon) = match tab {
                    Tab::Copy => (
                        format!("Copy as {}", grid.out.format.name()),
                        kit::Icon::Copy,
                    ),
                    Tab::Export => (EXPORT_GO.to_owned(), kit::Icon::Export),
                };
                let primary = ui.add_enabled_ui(go, |ui| kit::primary(ui, Some(icon), &label));
                if primary.inner.clicked() {
                    match tab {
                        Tab::Copy => {
                            grid.out.ask_copy = Some(CopyAsk {
                                format: grid.out.format,
                                headers: grid.out.headers,
                            });
                        }
                        Tab::Export => grid.out.ask_export = true,
                    }
                    close = true;
                }
                if kit::button(ui, None, "Cancel", None, false).clicked() {
                    close = true;
                }
            });
        });
    });
    if close || modal.should_close() {
        grid.out.dialog = None;
    }
}

/// The Copy tab; `true` if there is something to copy.
fn copy_tab(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>, t: &theme::Tokens) -> bool {
    let b = blocks(grid, view);
    let rows = grid.row_total(view.index);
    let segs = segments(&b, rows);
    let n_rows: u64 = segs.iter().map(|s| s.rows.end - s.rows.start).sum();
    let mut fields: Vec<usize> = segs.iter().flat_map(|s| s.fields.clone()).collect();
    fields.sort_unstable();
    fields.dedup();
    if n_rows == 0 {
        ui.label("Select cells in the grid first: click, drag, or click a row number or a header.");
        return false;
    }
    section(
        ui,
        t,
        &format!(
            "Selection: {} {} × {} {}",
            format_count(n_rows),
            if n_rows == 1 { "row" } else { "rows" },
            fields.len(),
            if fields.len() == 1 {
                "column"
            } else {
                "columns"
            },
        ),
    );
    ui.horizontal(|ui| {
        for f in CopyFormat::ALL {
            if kit::button(ui, None, format_label(f), None, grid.out.format == f).clicked() {
                grid.out.format = f;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(WITH_HEADERS);
            kit::check(ui, &mut grid.out.headers, WITH_HEADERS);
        });
    });
    section(ui, t, "Preview");
    let preview = preview(grid, view, &b, &segs);
    egui::Frame::new()
        .fill(t.panel)
        .stroke(egui::Stroke::new(1.0, t.line))
        .corner_radius(theme::ROUNDING)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(preview).monospace().size(11.5).color(t.text));
        });
    true
}

/// The first rows of the copy, each line cut to fit.
fn preview(
    grid: &GridState,
    view: &View<'_>,
    b: &[CellBlock],
    segs: &[rowray_core::stats::Segment],
) -> String {
    // The selection cut after its first rows.
    let mut left = PREVIEW_ROWS;
    let mut cut = 0;
    for s in segs {
        let n = s.rows.end - s.rows.start;
        if n >= left {
            cut = s.rows.start + left;
            left = 0;
            break;
        }
        left -= n;
        cut = s.rows.end;
    }
    let more =
        left == 0 && segs.iter().map(|s| s.rows.end - s.rows.start).sum::<u64>() > PREVIEW_ROWS;
    let first: Vec<CellBlock> = b
        .iter()
        .filter_map(|x| {
            let rows = x.rows.start..x.rows.end.min(cut);
            (!rows.is_empty()).then(|| CellBlock {
                rows,
                fields: x.fields.clone(),
            })
        })
        .collect();
    let names = names(grid);
    let opts = CopyOptions {
        format: grid.out.format,
        headers: grid.out.headers,
        order: grid.layout.visible(),
        names: &names,
        limit: 1 << 20,
    };
    let rows = grid.view.current().map(|v| v.rows());
    let text = rowray_core::copy_text(
        view.source,
        view.index,
        rows,
        &first,
        &opts,
        &CancelToken::new(),
        &Progress::default(),
    )
    .map(|c| c.text)
    .unwrap_or_else(|e| e.to_string());
    let mut lines: Vec<String> = text
        .lines()
        .take(8)
        .map(|l| {
            let l = l.replace('\t', "  ⇥ ");
            if l.chars().count() > PREVIEW_CHARS {
                format!("{}…", l.chars().take(PREVIEW_CHARS).collect::<String>())
            } else {
                l
            }
        })
        .collect();
    if more {
        lines.push("…".to_owned());
    }
    lines.join("\n")
}

/// The Export tab; `true` if it can export now.
fn export_tab(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>, t: &theme::Tokens) -> bool {
    let shown = grid.row_total(view.index);
    section(ui, t, "Rows");
    let (rows, how) = match grid.view.current() {
        Some(v) if v.is_filtered() || v.is_sorted() => (
            format!("The {} rows shown, in this order", format_count(shown)),
            "Filter and sort are applied.",
        ),
        _ => (
            format!("All {} rows, in file order", format_count(shown)),
            "No filter or sort is in force.",
        ),
    };
    option_text(ui, t, &rows, how);
    section(ui, t, "Columns");
    let total = grid.columns().map_or(0, |c| c.len());
    let visible = grid.layout.visible().len();
    let moved = grid
        .layout
        .visible()
        .iter()
        .enumerate()
        .any(|(k, &id)| k != id);
    let mut columns = grid.out.columns;
    radio(
        ui,
        &mut columns,
        ExportColumns::All,
        EVERY_COLUMN,
        &format!("{total} columns, each row as it is."),
    );
    if visible != total || moved {
        radio(
            ui,
            &mut columns,
            ExportColumns::Shown,
            SHOWN_COLUMNS,
            &format!("{visible} columns, as the grid shows them."),
        );
    } else {
        columns = ExportColumns::All;
    }
    grid.out.columns = columns;
    section(ui, t, "Options");
    ui.horizontal(|ui| {
        kit::check(ui, &mut grid.out.protect, PROTECT);
        option_text(
            ui,
            t,
            PROTECT,
            "Adds ' before values that start with = + - @ (or a tab). Plain numbers are never changed. Changed values are counted.",
        );
    });
    view.shared.is_some() && grid.out.running().is_none()
}

fn section(ui: &mut egui::Ui, t: &theme::Tokens, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).size(11.5).strong().color(t.muted));
    ui.add_space(2.0);
}

fn option_text(ui: &mut egui::Ui, t: &theme::Tokens, title: &str, small: &str) {
    ui.vertical(|ui| {
        ui.label(title);
        ui.label(RichText::new(small).size(11.5).color(t.muted));
    });
}

fn radio(
    ui: &mut egui::Ui,
    value: &mut ExportColumns,
    this: ExportColumns,
    title: &str,
    small: &str,
) {
    let t = theme::tokens(ui);
    if ui.radio(*value == this, title).clicked() {
        *value = this;
    }
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        ui.label(RichText::new(small).size(11.5).color(t.muted));
    });
}
