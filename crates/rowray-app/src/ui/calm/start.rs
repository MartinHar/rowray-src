//! The Native Calm start screen (nothing shown, mockup "Start & open"): the drop area with
//! Open file… and Compare two files…; under it Recent files at the left and, at the right,
//! the files opening now (else Saved comparisons: run, rename, delete).

use eframe::egui::{self, Sense, Stroke, vec2};

use crate::app::{Action, RowrayApp};
use crate::theme;
use crate::ui::{home, kit};

/// Heading of the drop area.
pub const START_HEADING: &str = "Drop a CSV file here";
/// The second button of the drop area.
pub const COMPARE_TWO: &str = "Compare two files…";
/// Heading of the files still opening.
pub const OPENING_HEADING: &str = "Opening now";
/// Height of the drop area.
const DROP_H: f32 = 300.0;
/// Gap between the two lists.
const GAP: f32 = 20.0;

pub(super) fn draw(ui: &mut egui::Ui, app: &RowrayApp, actions: &mut Vec<Action>) {
    let t = theme::tokens(ui);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin::same(28))
                .show(ui, |ui| {
                    let w = ui.available_width();
                    drop_area(ui, &t, w, actions);
                    ui.add_space(GAP);
                    let half = (w - GAP) / 2.0;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.vertical(|ui| {
                            ui.set_width(half);
                            home::recent(ui, &t, app, actions);
                        });
                        ui.add_space(GAP);
                        ui.vertical(|ui| {
                            ui.set_width(half);
                            if app.files.iter().any(|f| f.state.is_busy()) {
                                opening(ui, &t, app, actions);
                            } else {
                                home::saved(ui, &t, app, actions);
                            }
                        });
                    });
                });
        });
}

/// The dashed drop area: an icon, the heading, Open file… and Compare two files….
fn drop_area(ui: &mut egui::Ui, t: &theme::Tokens, w: f32, actions: &mut Vec<Action>) {
    let (rect, _) = ui.allocate_exact_size(vec2(w, DROP_H), Sense::hover());
    let hovering = ui.input(|i| !i.raw.hovered_files.is_empty());
    let color = if hovering { t.accent } else { t.line };
    let r = rect.shrink(1.0);
    let corners = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
    ];
    let painter = ui.painter_at(rect.expand(2.0));
    for k in 0..4 {
        painter.extend(egui::Shape::dashed_line(
            &[corners[k], corners[(k + 1) % 4]],
            Stroke::new(1.5, color),
            4.0,
            3.0,
        ));
    }
    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    inner.add_space(DROP_H / 2.0 - 66.0);
    let (icon, _) = inner.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
    kit::paint_icon(inner.painter(), kit::Icon::File, icon, t.muted);
    inner.add_space(8.0);
    inner.label(crate::fonts::bold(START_HEADING).size(16.0));
    inner.add_space(10.0);
    // Two buttons, centred.
    let or_w = button_width(&inner, "or", false) - 24.0;
    let pw = button_width(&inner, crate::ui::OPEN_LABEL, false);
    let cw = button_width(&inner, COMPARE_TWO, true);
    let gap = 10.0;
    inner.allocate_ui_with_layout(
        vec2(or_w + pw + cw + 2.0 * gap, kit::CONTROL_H),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.label(egui::RichText::new("or").color(t.muted));
            if kit::primary(ui, None, crate::ui::OPEN_LABEL)
                .on_hover_text("Choose a file")
                .clicked()
            {
                actions.push(Action::OpenDialog);
            }
            if kit::button(ui, Some(kit::Icon::Compare), COMPARE_TWO, None, false)
                .on_hover_text("Choose file A and file B (or drop two files at once)")
                .clicked()
            {
                actions.push(Action::NewCompare(None, None));
            }
        },
    );
    inner.add_space(12.0);
    inner.label(
        egui::RichText::new(
            "CSV, TSV and text files up to 1 GB. Files are only read, never changed.",
        )
        .size(12.0)
        .color(t.muted),
    );
}

/// Width of a kit button with an icon and `text`.
fn button_width(ui: &egui::Ui, text: &str, icon: bool) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let w = ui.fonts_mut(|f| {
        f.layout_no_wrap(text.to_owned(), font, egui::Color32::PLACEHOLDER)
            .size()
            .x
    });
    w + 24.0 + if icon { 20.0 } else { 0.0 }
}

/// Files opening now (mockup: the name and percent, a bar, rows so far and Cancel).
fn opening(ui: &mut egui::Ui, t: &theme::Tokens, app: &RowrayApp, actions: &mut Vec<Action>) {
    ui.label(
        crate::fonts::bold(OPENING_HEADING)
            .size(11.5)
            .color(t.muted),
    );
    ui.add_space(6.0);
    for f in app.files.iter().filter(|f| f.state.is_busy()) {
        let (fraction, elapsed) = f.progress().unwrap_or((0.0, Default::default()));
        ui.set_max_width(420.0);
        ui.horizontal(|ui| {
            let what = match f.state {
                crate::open_file::FileState::Opening => "Opening",
                _ => "Indexing",
            };
            if ui
                .add(
                    egui::Button::new(crate::fonts::bold(format!("{what} {}", f.name)))
                        .frame(false),
                )
                .on_hover_text(f.path.display().to_string())
                .clicked()
            {
                actions.push(Action::Select(f.id));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(format!("{:.0} %", fraction * 100.0)).color(t.muted));
            });
        });
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
        ui.painter().rect_filled(bar, 3.0, t.hover);
        let mut done = bar;
        done.set_width(bar.width() * fraction.clamp(0.0, 1.0));
        ui.painter().rect_filled(done, 3.0, t.accent);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(match f.state {
                    crate::open_file::FileState::Indexing { .. } => format!(
                        "{:.1} s · first rows are ready to read",
                        elapsed.as_secs_f64()
                    ),
                    _ => format!("{:.1} s", elapsed.as_secs_f64()),
                })
                .size(12.0)
                .color(t.muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::small_button(ui, None, crate::ui::CANCEL_LABEL).clicked() {
                    actions.push(Action::Cancel(f.id));
                }
            });
        });
        ui.add_space(10.0);
    }
}
