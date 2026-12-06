//! The Native Calm start screen (nothing shown): the drop area with Open file… and Compare
//! two files…, the files still opening, Recent files and Saved comparisons (run, rename,
//! delete; the same lists as Split Desk's Home).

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
const DROP_H: f32 = 260.0;
/// Widest the page gets.
const PAGE_MAX: f32 = 980.0;

pub(super) fn draw(ui: &mut egui::Ui, app: &RowrayApp, actions: &mut Vec<Action>) {
    let t = theme::tokens(ui);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin::same(28))
                .show(ui, |ui| {
                    let w = ui.available_width().min(PAGE_MAX);
                    ui.set_max_width(w);
                    drop_area(ui, &t, w, actions);
                    opening(ui, &t, app, actions);
                    ui.add_space(22.0);
                    let half = (w - 24.0) / 2.0;
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(half);
                            home::recent(ui, &t, app, actions);
                        });
                        ui.add_space(24.0 - ui.spacing().item_spacing.x);
                        ui.vertical(|ui| {
                            ui.set_width(half);
                            home::saved(ui, &t, app, actions);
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
    painter.rect_filled(r, 10.0, t.panel.gamma_multiply(0.5));
    for k in 0..4 {
        painter.extend(egui::Shape::dashed_line(
            &[corners[k], corners[(k + 1) % 4]],
            Stroke::new(1.5, color),
            7.0,
            5.0,
        ));
    }
    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    inner.add_space(DROP_H / 2.0 - 70.0);
    let (icon, _) = inner.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
    kit::paint_icon(inner.painter(), kit::Icon::File, icon, t.muted);
    inner.add_space(8.0);
    inner.label(crate::fonts::bold(START_HEADING).size(16.0));
    inner.add_space(10.0);
    // Two buttons, centred.
    let pw = button_width(&inner, crate::ui::OPEN_LABEL, true);
    let cw = button_width(&inner, COMPARE_TWO, true);
    let gap = 10.0;
    inner.allocate_ui_with_layout(
        vec2(pw + cw + gap, kit::CONTROL_H),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = gap;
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

/// Files still opening (shown when the user went back to the start screen meanwhile).
fn opening(ui: &mut egui::Ui, t: &theme::Tokens, app: &RowrayApp, actions: &mut Vec<Action>) {
    let busy: Vec<_> = app.files.iter().filter(|f| f.state.is_busy()).collect();
    if busy.is_empty() {
        return;
    }
    ui.add_space(20.0);
    super::section(ui, t, OPENING_HEADING);
    for f in busy {
        let (fraction, elapsed) = f.progress().unwrap_or((0.0, Default::default()));
        ui.horizontal(|ui| {
            ui.spinner();
            if ui
                .add(egui::Button::new(&f.name).frame(false))
                .on_hover_text(f.path.display().to_string())
                .clicked()
            {
                actions.push(Action::Select(f.id));
            }
            ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width(220.0)
                    .show_percentage(),
            );
            ui.weak(format!("{:.1} s", elapsed.as_secs_f64()));
            if ui.small_button(crate::ui::CANCEL_LABEL).clicked() {
                actions.push(Action::Cancel(f.id));
            }
        });
    }
}
