//! The Home tab (Split Desk, step 09b): a heading, the read-only promise, a drop slot with
//! Open, and the recent files. The second slot (compare) and saved comparisons come with
//! steps 12 and 13.

use eframe::egui::{self, Sense, Stroke, vec2};

use crate::app::{Action, RowrayApp};
use crate::theme;
use crate::ui::kit;

/// Heading of the Home tab.
pub const HOME_HEADING: &str = "Open a CSV file to read it";
/// The line under the heading.
pub const READ_ONLY_NOTE: &str = "Files are only read, never changed. Up to 1 GB each.";
/// Text in the drop slot.
pub const EMPTY_HINT: &str = "Drop a CSV file here";
/// The Open button in the drop slot.
pub const OPEN_LABEL: &str = "Open file…";
/// Heading of the recent files.
pub const RECENT_HEADING: &str = "Recent files";
/// Height of the drop slot.
const SLOT_HEIGHT: f32 = 220.0;
/// Widest the page gets.
const PAGE_MAX: f32 = 860.0;

pub(super) fn draw(ui: &mut egui::Ui, app: &RowrayApp, actions: &mut Vec<Action>) {
    let t = theme::tokens(ui);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let width = (ui.available_width() - 64.0).clamp(200.0, PAGE_MAX);
            let side = ((ui.available_width() - width) / 2.0).max(0.0);
            ui.add_space(28.0);
            ui.horizontal(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.label(crate::fonts::bold(HOME_HEADING).size(22.0));
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(READ_ONLY_NOTE).color(t.muted));
                    ui.add_space(20.0);
                    slot(ui, &t, actions);
                    ui.add_space(26.0);
                    recent(ui, &t, app, actions);
                    ui.add_space(28.0);
                });
            });
        });
}

/// The dashed drop slot with the Open button.
fn slot(ui: &mut egui::Ui, t: &theme::Tokens, actions: &mut Vec<Action>) {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, SLOT_HEIGHT), Sense::click());
    let hovering = ui.input(|i| !i.raw.hovered_files.is_empty());
    let color = if hovering || response.hovered() {
        t.accent
    } else {
        t.line
    };
    let painter = ui.painter_at(rect.expand(2.0));
    let r = rect.shrink(1.0);
    let corners = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
    ];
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
    inner.add_space(SLOT_HEIGHT / 2.0 - 56.0);
    let (icon, _) = inner.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
    kit::paint_icon(inner.painter(), kit::Icon::File, icon, t.muted);
    inner.add_space(6.0);
    inner.label(crate::fonts::bold(EMPTY_HINT).size(15.0));
    inner.add_space(4.0);
    let shortcut = inner.ctx().format_shortcut(&egui::KeyboardShortcut::new(
        egui::Modifiers::COMMAND,
        egui::Key::O,
    ));
    let open = inner
        .add(
            egui::Button::new(egui::RichText::new(OPEN_LABEL).color(t.accent).underline())
                .frame(false),
        )
        .on_hover_text(format!("Choose a file ({shortcut})"));
    inner.label(egui::RichText::new("CSV, TSV and other text files").color(t.muted));
    if open.clicked() || response.clicked() {
        actions.push(Action::OpenDialog);
    }
}

/// Recent files: open, remove (right-click), clear.
fn recent(ui: &mut egui::Ui, t: &theme::Tokens, app: &RowrayApp, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.label(crate::fonts::bold(RECENT_HEADING).size(11.5).color(t.muted));
        if !app.settings.recent_files.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("Clear")
                    .on_hover_text("Empty the Recent list")
                    .clicked()
                {
                    actions.push(Action::ClearRecent);
                }
            });
        }
    });
    if app.settings.recent_files.is_empty() {
        ui.label(egui::RichText::new("Files you open show here.").color(t.muted));
        return;
    }
    for path in &app.settings.recent_files {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let folder = path
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let line = ui.horizontal(|ui| {
            ui.set_min_height(30.0);
            kit::icon(ui, kit::Icon::Clock, t.muted);
            let row = ui
                .add(egui::Button::new(name).frame(false).truncate())
                .on_hover_text(path.display().to_string());
            ui.add(egui::Label::new(egui::RichText::new(folder).color(t.muted)).truncate());
            if row.clicked() {
                actions.push(Action::Open(path.clone()));
            }
            row.context_menu(|ui| {
                if ui.button("Remove from Recent").clicked() {
                    actions.push(Action::RemoveRecent(path.clone()));
                    ui.close();
                }
            });
        });
        let r = line.response.rect;
        ui.painter()
            .hline(ui.max_rect().x_range(), r.bottom() + 2.0, (1.0, t.gline));
    }
}
