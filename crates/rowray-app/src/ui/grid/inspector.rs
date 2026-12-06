//! The Native Calm column inspector (DECISIONS 025): the column under the cursor (name,
//! kind, position), the totals of the selection as large values (a click copies one; the
//! skipped cells open their list), the column's number format, and Sort largest / smallest
//! first, Filter by this column and Hide. The totals are the status bar's, from the same
//! job.

use std::time::{Duration, Instant};

use eframe::egui::{self, RichText, Sense};
use rowray_core::NumberFormat;

use super::View;
use crate::grid::{GridState, TotalsStatus};
use crate::theme::{self, Tokens};
use crate::ui::{format_count, kit, totals_bar};

/// Accessible name of the panel.
pub const INSPECTOR_LABEL: &str = "Column inspector";
/// Column actions.
pub const SORT_LARGEST: &str = "Sort largest first";
pub const SORT_SMALLEST: &str = "Sort smallest first";
pub const FILTER_THIS: &str = "Filter by this column…";
pub const HIDE_THIS: &str = "Hide this column";
/// Number format choices.
pub const FORMAT_DETECT: &str = "Detect";
/// Shown with no cell selected.
pub const PICK_A_COLUMN: &str = "Click a column header or select cells to see their totals.";
/// How long "Copied" shows.
const COPIED_FOR: Duration = Duration::from_millis(1500);

/// The inspector as a panel at the right of the grid.
pub(super) fn panel(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    let t = theme::tokens(ui);
    egui::Panel::right(egui::Id::unique(("inspector", view.file_id)))
        .resizable(true)
        .default_size(270.0)
        .size_range(220.0..=420.0)
        .frame(
            egui::Frame::new()
                .fill(t.panel)
                .stroke(egui::Stroke::new(1.0, t.line))
                .inner_margin(egui::Margin::symmetric(14, 12)),
        )
        .show(ui, |ui| show(ui, grid, view));
}

fn show(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    let t = theme::tokens(ui);
    let r = ui.response();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, INSPECTOR_LABEL));
    let Some(columns) = grid.columns().cloned() else {
        return;
    };
    let focused = grid
        .cursor
        .and_then(|(_, pos)| grid.layout.visible().get(pos).copied().map(|id| (pos, id)));
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let Some((pos, id)) = focused else {
                ui.add_space(6.0);
                ui.label(RichText::new(PICK_A_COLUMN).color(t.muted));
                return;
            };
            ui.horizontal(|ui| {
                ui.add(
                    egui::Label::new(crate::fonts::bold(columns.name(id)).size(15.0)).truncate(),
                );
                kit::tag(ui, &t, grid.kind(id).badge()).on_hover_text(grid.kind(id).describe());
            });
            ui.label(
                RichText::new(format!(
                    "Column {} of {}",
                    format_count(pos as u64 + 1),
                    format_count(grid.layout.visible().len() as u64)
                ))
                .color(t.muted),
            );
            section(ui, &t, "Selection");
            totals(ui, &t, grid);
            section(ui, &t, "Number format");
            format(ui, grid, id);
            section(ui, &t, "Column");
            actions(ui, grid, view, id);
        });
}

fn section(ui: &mut egui::Ui, t: &Tokens, text: &str) {
    ui.add_space(12.0);
    ui.label(crate::fonts::bold(text).size(11.5).color(t.muted));
    ui.add_space(2.0);
}

fn copied_id() -> egui::Id {
    egui::Id::unique("inspector-copied")
}

/// The totals of the selection, one per line, the value at the right.
fn totals(ui: &mut egui::Ui, t: &Tokens, grid: &mut GridState) {
    match grid.totals.status() {
        TotalsStatus::None => {
            ui.label(RichText::new("Select two or more cells to add them up.").color(t.muted));
        }
        TotalsStatus::Waiting => {
            ui.label(RichText::new("Totals once the rows are counted…").color(t.muted));
        }
        TotalsStatus::Running(f) => {
            ui.add(egui::ProgressBar::new(f).show_percentage());
            if ui.button(crate::ui::TOTALS_CANCEL).clicked() {
                grid.totals.cancel();
            }
        }
        TotalsStatus::Cancelled => {
            ui.label(RichText::new("Totals stopped").color(t.muted));
            if ui.button("Add up again").clicked() {
                grid.totals.retry();
            }
        }
        TotalsStatus::Done(totals) => {
            if totals.overflow {
                ui.label(RichText::new(totals_bar::OVERFLOW_TEXT).color(t.warn))
                    .on_hover_text(totals_bar::OVERFLOW_TIP);
            }
            for v in totals_bar::values(&totals) {
                let r = line(ui, t, v.label, &v.shown, t.text, true)
                    .on_hover_text(format!("{}\nClick to copy {}", v.tip, v.plain));
                if r.clicked() {
                    ui.ctx().copy_text(v.plain);
                    ui.data_mut(|d| d.insert_temp(copied_id(), Instant::now()));
                }
            }
            let skipped = totals.skipped;
            let ink = if skipped > 0 { t.warn } else { t.text };
            let r = line(
                ui,
                t,
                crate::ui::SKIPPED_LABEL,
                &format_count(skipped),
                ink,
                skipped > 0,
            );
            if skipped > 0
                && r.on_hover_text(
                    "Cells that aren't numbers, left out of the sum. Click to list them.",
                )
                .clicked()
            {
                grid.skipped_open = true;
            }
            if totals.missing > 0 {
                line(
                    ui,
                    t,
                    "Missing fields",
                    &format_count(totals.missing),
                    t.muted,
                    false,
                )
                .on_hover_text("Selected fields that broken rows don't have. Not counted.");
            }
            if totals.mixed_currencies() {
                let codes: Vec<String> = totals
                    .currencies
                    .iter()
                    .map(|(c, _)| c.to_string())
                    .collect();
                ui.label(
                    RichText::new(format!(
                        "{}: {}",
                        crate::ui::MIXED_CURRENCIES,
                        codes.join(", ")
                    ))
                    .color(t.warn),
                );
            }
            let at: Option<Instant> = ui.data(|d| d.get_temp(copied_id()));
            let note = match at {
                Some(at) if at.elapsed() < COPIED_FOR => {
                    ui.ctx().request_repaint_after(COPIED_FOR - at.elapsed());
                    "Copied"
                }
                _ => "Click a value to copy it.",
            };
            ui.label(RichText::new(note).size(11.5).color(t.muted));
        }
    }
}

/// `label ........ value` on one line; clickable when `click`.
fn line(
    ui: &mut egui::Ui,
    t: &Tokens,
    label: &str,
    value: &str,
    ink: egui::Color32,
    click: bool,
) -> egui::Response {
    let w = ui.available_width();
    let sense = if click {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, r) = ui.allocate_exact_size(egui::vec2(w, 22.0), sense);
    let label_owned = format!("{label} {value}");
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label_owned));
    if click && r.hovered() {
        ui.painter()
            .rect_filled(rect.expand2(egui::vec2(4.0, 0.0)), 4.0, t.hover);
    }
    let y = rect.center().y;
    ui.painter().text(
        egui::pos2(rect.left(), y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.5),
        t.muted,
    );
    ui.painter().text(
        egui::pos2(rect.right(), y),
        egui::Align2::RIGHT_CENTER,
        value,
        egui::FontId::new(13.0, crate::fonts::bold_family()),
        ink,
    );
    r
}

/// Detect / 1,234.56 / 1.234,56 for the column.
fn format(ui: &mut egui::Ui, grid: &mut GridState, id: usize) {
    let chosen = grid.formats.get(id).copied().flatten();
    let items = [
        kit::Segment {
            label: FORMAT_DETECT,
            on: chosen.is_none(),
            tip: "Read the number format from the first rows",
            count: None,
        },
        kit::Segment {
            label: "1,234.56",
            on: chosen == Some(NumberFormat::Dot),
            tip: "Dot decimal, comma thousands",
            count: None,
        },
        kit::Segment {
            label: "1.234,56",
            on: chosen == Some(NumberFormat::Comma),
            tip: "Comma decimal, dot thousands",
            count: None,
        },
    ];
    if let Some(k) = kit::segments(ui, &items)
        && let Some(slot) = grid.formats.get_mut(id)
    {
        *slot = [None, Some(NumberFormat::Dot), Some(NumberFormat::Comma)][k];
    }
}

/// Sort, filter and hide.
fn actions(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>, id: usize) {
    let can_sort = view.shared.is_some();
    ui.add_enabled_ui(can_sort, |ui| {
        if kit::button(ui, Some(kit::Icon::Sort), SORT_LARGEST, None, false)
            .on_hover_text("Largest (or last) values at the top")
            .on_disabled_hover_text("Sort and filter are available once every row is counted")
            .clicked()
        {
            grid.view.sort_by(id, true);
        }
        if kit::button(ui, Some(kit::Icon::Sort), SORT_SMALLEST, None, false)
            .on_hover_text("Smallest (or first) values at the top")
            .clicked()
        {
            grid.view.sort_by(id, false);
        }
        if kit::button(ui, Some(kit::Icon::Filter), FILTER_THIS, None, false)
            .on_hover_text("Add a filter condition on this column")
            .clicked()
        {
            grid.view.add_condition(id);
        }
    });
    let last = grid.layout.visible().len() <= 1;
    if ui
        .add_enabled_ui(!last, |ui| {
            kit::button(ui, None, HIDE_THIS, None, false).on_hover_text(
                "Hide it from the grid (Show all in the columns list brings it back)",
            )
        })
        .inner
        .clicked()
    {
        grid.layout.set_hidden(id, true);
        grid.cursor = None;
        grid.selection.clear();
    }
}
