//! Native Calm's compare results (mockup version 1, "Compare results"): a row of pills
//! (All differences, each status with its count, All rows, Changed in…) with the warnings
//! at the right; under it Side by side | One table, Previous, Next difference and, at the
//! right, Change setup, Save as profile and Report…; then the table. The counts sit on the
//! pills and in the status bar, so there is no headline or bar.

use eframe::egui::{self, Sense, Stroke, pos2, vec2};
use rowray_core::compare::Status;

use super::results::{
    self, ALL_ROWS, CHANGE_SETUP, NEXT_DIFFERENCE, ONE_TABLE, PREVIOUS_DIFFERENCE, SIDE_BY_SIDE,
};
use super::{status_colors, status_label, table};
use crate::compare::{CompareDoc, Show};
use crate::theme::{self, Tokens};
use crate::ui::{format_count, kit};

/// The first pill: changed, added and removed rows.
pub const ALL_DIFFERENCES: &str = "All differences";

pub(super) fn draw(ui: &mut egui::Ui, doc: &mut CompareDoc) {
    let t = theme::tokens(ui);
    let id = doc.id;
    if doc.report.running().is_some() || doc.report.note.is_some() {
        egui::Panel::bottom(("report-note", id))
            .frame(
                egui::Frame::new()
                    .fill(t.panel)
                    .stroke(Stroke::new(1.0, t.line))
                    .inner_margin(egui::Margin::symmetric(16, 6)),
            )
            .show(ui, |ui| super::dialogs::report_note(ui, &t, doc));
    }
    let mut side = doc.side_by_side.unwrap_or(true);
    let mut back = false;
    let mut report = false;
    let mut profile = false;
    let Some(done) = doc.done.as_mut() else {
        return;
    };
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            pills(ui, &t, done);
            if done.show_warnings {
                ui.add_space(8.0);
                results::warning_details(ui, &t, done);
            }
        });
    line(ui, &t);
    let mut go: Option<bool> = None;
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            let row = egui::Id::unique(("calm-compare-actions", id));
            let shown = done.view.len();
            type State<'a> = (&'a mut bool, &'a mut Option<bool>, [&'a mut bool; 3]);
            let mut state: State<'_> = (&mut side, &mut go, [&mut report, &mut profile, &mut back]);
            let left = |ui: &mut egui::Ui, (side, go, _): &mut State<'_>| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                let items = [
                    kit::Segment {
                        label: SIDE_BY_SIDE,
                        on: **side,
                        tip: "A's values at the left, B's at the right, rows aligned",
                        count: None,
                        enabled: true,
                    },
                    kit::Segment {
                        label: ONE_TABLE,
                        on: !**side,
                        tip: "One table: a changed cell shows the old value struck through, then the new one",
                        count: None,
                        enabled: true,
                    },
                ];
                if let Some(k) = kit::segments(ui, &items) {
                    **side = k == 0;
                }
                if kit::small_button(ui, Some(kit::Icon::Up), "Previous")
                    .on_hover_text(format!(
                        "{PREVIOUS_DIFFERENCE} ({}+Up or Shift+F7)",
                        results::ALT
                    ))
                    .clicked()
                {
                    **go = Some(false);
                }
                if kit::small_button(ui, Some(kit::Icon::Down), NEXT_DIFFERENCE)
                    .on_hover_text(format!("{NEXT_DIFFERENCE} ({}+Down or F7)", results::ALT))
                    .clicked()
                {
                    **go = Some(true);
                }
                ui.label(
                    egui::RichText::new(format!("{} rows shown", format_count(shown)))
                        .size(12.0)
                        .color(t.muted),
                );
            };
            let right = |ui: &mut egui::Ui, (_, _, [report, profile, back]): &mut State<'_>| {
                ui.spacing_mut().item_spacing.x = 8.0;
                {
                    **report = kit::small_button(ui, Some(kit::Icon::Export), super::REPORT_BUTTON)
                        .on_hover_text("Save an HTML report or a CSV of the differences")
                        .clicked();
                    **profile = kit::small_button(ui, None, super::SAVE_PROFILE)
                        .on_hover_text("Keep these choices to run again on new files")
                        .clicked();
                    **back = kit::small_button(ui, None, CHANGE_SETUP)
                        .on_hover_text("Back to the setup: files, key, columns and options")
                        .clicked();
                }
            };
            kit::split_row(ui, row, &mut state, left, right);
        });
    line(ui, &t);
    if let Some(forward) = go
        && let Some(p) = done.view.next_difference(forward)
    {
        done.view.go_to(p);
    }
    table::draw(ui, &t, done, id, side);
    if doc.side_by_side.is_some() || !side {
        doc.side_by_side = Some(side);
    }
    if back {
        doc.show_results = false;
    }
    if report {
        doc.report.open = true;
    }
    if profile {
        super::dialogs::open_save(doc);
    }
}

fn line(ui: &mut egui::Ui, t: &Tokens) {
    let y = ui.cursor().top();
    ui.painter()
        .hline(ui.max_rect().x_range(), y - 0.5, (1.0, t.line));
}

/// The pills, Changed in… and the warnings.
fn pills(ui: &mut egui::Ui, t: &Tokens, done: &mut crate::compare::Done) {
    let c = std::sync::Arc::clone(&done.comparison);
    let k = c.counts;
    let mut show = done.view.show;
    let mut columns = done.view.columns.clone();
    let warnings = results::warning_summary(&c, done);
    let row = egui::Id::unique(("calm-compare-pills", ui.scope_id()));
    type State<'a> = (
        &'a mut Show,
        &'a mut Vec<usize>,
        &'a mut crate::compare::Done,
    );
    let mut state: State<'_> = (&mut show, &mut columns, done);
    let left = |ui: &mut egui::Ui, (show, columns, done): &mut State<'_>| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        let diffs = k.changed + k.added + k.removed;
        if pill(
            ui,
            t,
            None,
            ALL_DIFFERENCES,
            Some(diffs),
            **show == Show::Differences,
        )
        .on_hover_text("Changed, added and removed rows")
        .clicked()
        {
            **show = Show::Differences;
        }
        for (s, n) in [
            (Status::Changed, k.changed),
            (Status::Added, k.added),
            (Status::Removed, k.removed),
            (Status::Unchanged, k.unchanged),
        ] {
            if pill(
                ui,
                t,
                Some(s),
                status_label(s),
                Some(n),
                **show == Show::Only(s),
            )
            .clicked()
            {
                **show = Show::Only(s);
            }
        }
        if pill(ui, t, None, ALL_ROWS, None, **show == Show::All)
            .on_hover_text("Every row, the same ones too")
            .clicked()
        {
            **show = Show::All;
        }
        results::changed_in(ui, t, done, &c, columns);
    };
    let right = |ui: &mut egui::Ui, (_, _, done): &mut State<'_>| {
        if !warnings.is_empty() {
            {
                let text = warnings.join(" · ");
                let r = egui::Frame::new()
                    .fill(t.warn_bg)
                    .corner_radius(theme::ROUNDING)
                    .inner_margin(egui::Margin::symmetric(9, 3))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(&text).size(12.5).color(t.warn))
                                .truncate()
                                .sense(Sense::click()),
                        )
                    });
                let what = if done.show_warnings {
                    "Click to hide the details"
                } else {
                    "Click to show the details"
                };
                if r.inner.on_hover_text(format!("{text}\n{what}")).clicked() {
                    done.show_warnings = !done.show_warnings;
                }
            }
        }
    };
    kit::split_row(ui, row, &mut state, left, right);
    if show != done.view.show || columns != done.view.columns {
        done.view.set_filter(&c, show, columns);
    }
}

/// A rounded pill (the mockup's `.pill`): the status symbol in its colour, the word and a
/// count; outlined in the accent while chosen. Its accessible name is `label`.
fn pill(
    ui: &mut egui::Ui,
    t: &Tokens,
    status: Option<Status>,
    label: &str,
    count: Option<u64>,
    on: bool,
) -> egui::Response {
    let font = egui::FontId::proportional(12.0);
    let bold = egui::FontId::new(12.0, crate::fonts::bold_family());
    let ink = if on { t.accent } else { t.text };
    let mut job = egui::text::LayoutJob::default();
    match status {
        Some(s) => {
            let (symbol, word) = label.split_once(' ').unwrap_or(("", label));
            let (sym_ink, _) = status_colors(t, s);
            let sym_ink = if s == Status::Unchanged { ink } else { sym_ink };
            job.append(symbol, 0.0, egui::TextFormat::simple(font.clone(), sym_ink));
            job.append(word, 5.0, egui::TextFormat::simple(font.clone(), ink));
        }
        None => job.append(label, 0.0, egui::TextFormat::simple(font.clone(), ink)),
    }
    if let Some(n) = count {
        let f = if on { bold } else { font };
        job.append(&format_count(n), 5.0, egui::TextFormat::simple(f, ink));
    }
    let galley = ui.painter().layout_job(job);
    let (rect, r) = ui.allocate_exact_size(vec2(galley.size().x + 18.0, 24.0), Sense::click());
    r.widget_info(|| {
        let mut info = egui::WidgetInfo::selected(egui::Role::Button, true, on, label);
        info.current_text_value = count.map(|n| n.to_string());
        info
    });
    let fill = if on {
        t.accent.gamma_multiply(0.14)
    } else {
        crate::ui::hover::fill(ui, &r, t.bg, t.hover)
    };
    let p = ui.painter();
    p.rect(
        rect,
        12.0,
        fill,
        Stroke::new(1.0, if on { t.accent } else { t.line }),
        egui::StrokeKind::Inside,
    );
    p.galley(
        pos2(rect.left() + 9.0, rect.center().y - galley.size().y / 2.0),
        galley,
        ink,
    );
    r
}
