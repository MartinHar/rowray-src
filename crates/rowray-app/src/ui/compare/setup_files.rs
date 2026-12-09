//! The compare setup's File A and File B boxes: name, size and rows (or progress) and
//! Choose…, with Swap between them.

use eframe::egui;

use super::setup::{CHOOSE_FILE, SWAP, section};
use crate::compare::{CompareDoc, Which};
use crate::open_file::FileState;
use crate::theme::{self, Tokens};
use crate::ui::{format_bytes, format_count, kit};

/// Least room kept for the file name before the size and rows move under it.
const NAME_MIN: f32 = 90.0;

/// File A and File B, each with Choose…, and Swap between them.
pub(super) fn files(ui: &mut egui::Ui, t: &Tokens, doc: &mut CompareDoc) {
    let mut choose = None;
    let mut swap = false;
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 40.0) / 2.0;
        for (side, title) in [(Which::A, "File A (before)"), (Which::B, "File B (after)")] {
            ui.vertical(|ui| {
                ui.set_width(w);
                section(ui, t, title);
                if file_field(ui, t, doc, side) {
                    choose = Some(side);
                }
            });
            if side == Which::A {
                ui.vertical(|ui| {
                    ui.add_space(30.0);
                    let r = ui
                        .add(egui::Button::new(egui::RichText::new("⇄").monospace()).frame(false))
                        .on_hover_text(SWAP);
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, SWAP));
                    swap = r.clicked();
                });
            }
        }
    });
    if let Some(side) = choose {
        doc.choose(side, ui.ctx());
    }
    if swap {
        doc.swap();
    }
}

/// What the box says about the file: its text, colour and whether it is still working.
fn status(t: &Tokens, f: &crate::open_file::OpenFile) -> (String, egui::Color32, bool) {
    match &f.state {
        FileState::Ready { source, index, .. } => (
            format!(
                "{} · {} rows",
                format_bytes(source.file_len()),
                format_count(index.row_count())
            ),
            t.muted,
            false,
        ),
        FileState::Opening | FileState::Indexing { .. } => {
            let pct = f.progress().map_or(0.0, |(p, _)| p * 100.0);
            (format!("counting rows… {pct:.0} %"), t.muted, true)
        }
        FileState::Failed { .. } => ("can't be read".to_owned(), t.error, false),
        FileState::Cancelled => ("cancelled".to_owned(), t.muted, false),
    }
}

fn status_line(ui: &mut egui::Ui, (text, color, working): &(String, egui::Color32, bool)) {
    ui.label(egui::RichText::new(text).color(*color));
    if *working {
        ui.spinner();
    }
}

/// One file's box: name, size or progress, Choose…; `true` when Choose… was clicked. In a
/// narrow box the size and rows go on a line under the name, which keeps its room.
fn file_field(ui: &mut egui::Ui, t: &Tokens, doc: &CompareDoc, side: Which) -> bool {
    let file = doc.file(side);
    let mut clicked = false;
    let status = file.map(|f| status(t, f));
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, t.line))
        .corner_radius(theme::ROUNDING)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            let status_w = status.as_ref().map_or(0.0, |(text, _, working)| {
                let font = egui::TextStyle::Body.resolve(ui.style());
                let w = ui
                    .painter()
                    .layout_no_wrap(text.clone(), font, egui::Color32::PLACEHOLDER)
                    .size()
                    .x;
                w + if *working { 24.0 } else { 0.0 } + 8.0
            });
            // Choose… and the file icon with the spaces around them.
            let fixed = 80.0 + 24.0;
            let below = status.is_some() && ui.available_width() - fixed - status_w < NAME_MIN;
            // Right side first (Choose…, size or progress), so the name gets only the
            // width that is left and truncates instead of running under them.
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    clicked = kit::small_button(ui, None, CHOOSE_FILE)
                        .on_hover_text(format!("Choose file {side:?}"))
                        .clicked();
                    if let Some(s) = status.as_ref().filter(|_| !below) {
                        status_line(ui, s);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        kit::icon(ui, kit::Icon::File, t.muted);
                        match file {
                            Some(f) => {
                                ui.add(egui::Label::new(&f.name).truncate())
                                    .on_hover_text(f.path.display().to_string());
                            }
                            None => {
                                ui.label(egui::RichText::new("No file chosen").color(t.muted));
                            }
                        }
                    });
                });
            });
            if let Some(s) = status.as_ref().filter(|_| below) {
                ui.horizontal(|ui| {
                    ui.add_space(22.0);
                    status_line(ui, s);
                });
            }
        });
    if let Some(f) = file
        && let FileState::Failed { message } = &f.state
    {
        ui.label(egui::RichText::new(message).color(t.error));
    }
    clicked
}
