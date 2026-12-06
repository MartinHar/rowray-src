//! Native Calm's Checks page (mockup version 1, "QA checks"): "File check" with the file
//! and how long the check took, then two tables with a grey header row and lines between
//! rows: Problems (mark, finding, rows, first at, Show rows; what is fine last) and the
//! Column profile ([`super::profile`]). Same check and texts as Split Desk's Health page.

use std::sync::Arc;

use eframe::egui::{self, Align, Layout, Rect, Sense, pos2, vec2};
use rowray_core::check::{FileCheck, MAX_PROFILE_COLUMNS};
use rowray_core::view::RowSet;

use super::health::{self, CHECK_AGAIN, Mark, ROWS_CHIP, SHOW_ROWS, STOP_CHECK};
use super::{View, profile};
use crate::grid::{GridState, HealthStatus, Page};
use crate::theme::Tokens;
use crate::ui::{format_count, kit};

/// Heading of the page.
pub const FILE_CHECK: &str = "File check";
/// Heading of the column profile.
pub const COLUMN_PROFILE: &str = "Column profile";
/// Height of a findings row.
const ROW_H: f32 = 35.0;
/// Height of a header row.
pub(super) const HEAD_H: f32 = 28.0;
/// Share of the page the findings may take before they scroll.
const LIST_HEIGHT: f32 = 0.45;

pub(super) fn show(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>, t: &Tokens) {
    let name = view
        .source
        .path()
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(20, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            let status = grid.health.status();
            heading(ui, t, grid, &name, &status);
            match status {
                HealthStatus::Done(check, _) => {
                    if let Some(columns) = grid.columns().cloned() {
                        findings(ui, t, grid, &check);
                        section(ui, t, COLUMN_PROFILE);
                        profile::table(ui, t, grid, &check, &columns, view.file_id);
                    }
                }
                HealthStatus::Running(f) => {
                    ui.add_space(12.0);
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

/// The mockup's `.sect`: 11.5 px, semibold, grey; 14 px above, 6 below.
fn section(ui: &mut egui::Ui, t: &Tokens, text: &str) {
    ui.add_space(14.0);
    ui.label(crate::fonts::bold(text).size(11.5).color(t.muted));
    ui.add_space(6.0);
}

/// "File check  a.csv · checked in 6.2 s" and Check again (or Stop).
fn heading(ui: &mut egui::Ui, t: &Tokens, grid: &mut GridState, name: &str, s: &HealthStatus) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(crate::fonts::bold(FILE_CHECK).size(16.0));
        let line = match s {
            HealthStatus::NotChecked | HealthStatus::Running(_) => {
                format!("{name} · reading every row on all cores")
            }
            HealthStatus::Waiting => format!("{name} · starts when every row is counted"),
            HealthStatus::Stopped => format!("{name} · stopped"),
            HealthStatus::Failed(e) => e.clone(),
            HealthStatus::Done(c, took) => format!(
                "{name} · checked {} {} in {:.1} s",
                format_count(c.rows),
                if c.rows == 1 { "row" } else { "rows" },
                took.as_secs_f64()
            ),
        };
        let color = if matches!(s, HealthStatus::Failed(_)) {
            t.error
        } else {
            t.muted
        };
        let r = ui.label(egui::RichText::new(line).color(color));
        if let HealthStatus::Done(c, took) = s {
            r.on_hover_text(health::summary(c, took.as_secs_f64()));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if matches!(s, HealthStatus::Running(_)) {
                if kit::button(ui, None, STOP_CHECK, None, false).clicked() {
                    grid.health.stop();
                }
            } else if !matches!(s, HealthStatus::Waiting)
                && kit::button(ui, None, CHECK_AGAIN, None, false)
                    .on_hover_text("Read every row again")
                    .clicked()
            {
                grid.health.again();
            }
        });
    });
}

/// Widths of the findings columns: mark, finding (the rest), rows, first at, button.
fn widths(w: f32) -> [f32; 5] {
    let fixed = [42.0, 0.0, 120.0, 220.0, 140.0];
    let rest = (w - fixed.iter().sum::<f32>()).max(160.0);
    [fixed[0], rest, fixed[2], fixed[3], fixed[4]]
}

/// A grey header row with a line under it (shared with the profile table).
pub(super) fn header_row(ui: &mut egui::Ui, t: &Tokens, cells: &[(f32, &str, bool)]) {
    let w: f32 = cells.iter().map(|c| c.0).sum();
    let (rect, _) =
        ui.allocate_exact_size(vec2(w.max(ui.available_width()), HEAD_H), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, t.panel);
    p.hline(rect.x_range(), rect.top() + 0.5, (1.0, t.line));
    p.hline(rect.x_range(), rect.bottom() - 0.5, (1.0, t.line));
    let mut x = rect.left();
    for &(cw, text, right) in cells {
        let (at, align) = if right {
            (
                pos2(x + cw - 10.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
            )
        } else {
            (pos2(x + 10.0, rect.center().y), egui::Align2::LEFT_CENTER)
        };
        p.text(
            at,
            align,
            text,
            egui::FontId::new(11.5, crate::fonts::bold_family()),
            t.muted,
        );
        x += cw;
    }
}

fn findings(ui: &mut egui::Ui, t: &Tokens, grid: &mut GridState, c: &Arc<FileCheck>) {
    section(ui, t, health::PROBLEMS);
    let w = widths(ui.available_width());
    header_row(
        ui,
        t,
        &[
            (w[0], "", false),
            (w[1], "Finding", false),
            (w[2], "Rows", true),
            (w[3], "First at", false),
            (w[4], "", false),
        ],
    );
    let mut show: Option<RowSet> = None;
    let max = (ui.available_height() * LIST_HEIGHT).max(ROW_H * 6.0);
    egui::ScrollArea::vertical()
        .id_salt("checks-findings")
        .max_height(max)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for f in &c.findings {
                let mark = if f.kind.breaks_rows() {
                    Mark::Breaks
                } else {
                    Mark::Look
                };
                let text = health::finding_text(f);
                let header = f.rows.is_empty();
                let first = f
                    .rows
                    .first()
                    .map(|&r| format!("row {}", format_count(u64::from(r) + 1)));
                let rows_text = if header {
                    "—".to_owned()
                } else {
                    format_count(f.rows.len() as u64)
                };
                let clicked = row(
                    ui,
                    t,
                    &w,
                    mark,
                    &text,
                    health::finding_hint(f),
                    &rows_text,
                    first,
                    !header,
                );
                if clicked {
                    show = Some(RowSet::new(
                        format!("{ROWS_CHIP} {text}"),
                        Arc::clone(&f.rows),
                    ));
                }
            }
            let fine = health::fine_line(c);
            if !fine.is_empty() {
                row(ui, t, &w, Mark::Fine, &fine, "", "—", None, false);
            }
        });
    if c.not_profiled > 0 {
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(format!(
                "{} columns past the first {} are not profiled.",
                format_count(c.not_profiled),
                format_count(MAX_PROFILE_COLUMNS as u64)
            ))
            .color(t.warn),
        );
    }
    if let Some(set) = show {
        grid.view.show_rows(set);
        grid.page = Page::Data;
    }
}

/// One row of the findings table; `true` when Show rows was clicked.
#[allow(clippy::too_many_arguments)]
fn row(
    ui: &mut egui::Ui,
    t: &Tokens,
    w: &[f32; 5],
    mark: Mark,
    text: &str,
    hint: &str,
    rows: &str,
    first: Option<String>,
    button: bool,
) -> bool {
    let total = ui.available_width();
    let (rect, r) = ui.allocate_exact_size(vec2(total, ROW_H), Sense::hover());
    let fill = crate::ui::hover::fill(ui, &r, egui::Color32::TRANSPARENT, t.selected);
    let p = ui.painter();
    p.rect_filled(rect, 0.0, fill);
    p.hline(rect.x_range(), rect.bottom() - 0.5, (1.0, t.gline));
    let y = rect.center().y;
    let mut x = rect.left();
    let mark_rect = Rect::from_center_size(pos2(x + w[0] / 2.0 - 4.0, y), vec2(12.0, 12.0));
    health::paint_mark_at(p, t, mark, mark_rect);
    x += w[0];
    let fine = matches!(mark, Mark::Fine);
    let ink = if fine { t.muted } else { t.text };
    let job = egui::text::LayoutJob {
        wrap: egui::text::TextWrapping::truncate_at_width(w[1] - 20.0),
        ..egui::text::LayoutJob::simple_singleline(
            text.to_owned(),
            egui::FontId::proportional(12.5),
            ink,
        )
    };
    let g = ui.painter().layout_job(job);
    let text_rect = Rect::from_min_size(pos2(x + 10.0, y - g.size().y / 2.0), g.size());
    ui.painter().galley(text_rect.min, g, ink);
    let tr = ui.interact(
        text_rect,
        ui.scope_id().with(("finding", text)),
        Sense::hover(),
    );
    tr.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    if !hint.is_empty() {
        tr.on_hover_text(hint);
    }
    x += w[1];
    ui.painter().text(
        pos2(x + w[2] - 10.0, y),
        egui::Align2::RIGHT_CENTER,
        rows,
        egui::FontId::proportional(12.5),
        t.text,
    );
    x += w[2];
    let (first_text, first_font, first_ink) = match &first {
        Some(f) => (f.clone(), egui::FontId::monospace(12.0), t.text),
        None if fine => (String::new(), egui::FontId::proportional(12.5), t.muted),
        None => (
            "header".to_owned(),
            egui::FontId::proportional(12.5),
            t.muted,
        ),
    };
    ui.painter().text(
        pos2(x + 10.0, y),
        egui::Align2::LEFT_CENTER,
        first_text,
        first_font,
        first_ink,
    );
    x += w[3];
    if !button {
        return false;
    }
    let b = Rect::from_min_size(
        pos2(x + 10.0, y - kit::SMALL_H / 2.0),
        vec2(w[4] - 20.0, kit::SMALL_H),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(b)
            .layout(Layout::left_to_right(Align::Center)),
    );
    kit::small_button(&mut child, None, SHOW_ROWS)
        .on_hover_text("Show only these rows in the grid")
        .clicked()
}
