//! The Home tab (Split Desk, steps 09b and 12): a heading, the read-only promise, two
//! slots (open one file; compare two) and the recent files. Saved comparisons come with
//! step 13.

use eframe::egui::{self, Sense, Stroke, vec2};

use crate::app::{Action, RowrayApp};
use crate::theme;
use crate::ui::kit;

/// Heading of the Home tab.
pub const HOME_HEADING: &str = "Open one file to read it. Open two to compare.";
/// The line under the heading.
pub const READ_ONLY_NOTE: &str = "Files are only read, never changed. Up to 1 GB each.";
/// Text in the drop slot.
pub const EMPTY_HINT: &str = "Drop a CSV file here";
/// The Open button in the drop slot.
pub const OPEN_LABEL: &str = "Open file…";
/// Heading of the recent files.
pub const RECENT_HEADING: &str = "Recent files";
/// Title of the second slot.
pub const COMPARE_SLOT: &str = "Compare two files";
/// The link in the second slot.
pub const CHOOSE_TWO: &str = "Choose files…";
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
                    ui.horizontal(|ui| {
                        let w = (ui.available_width() - 18.0) / 2.0;
                        let open = Slot {
                            icon: kit::Icon::File,
                            title: EMPTY_HINT,
                            link: OPEN_LABEL,
                            tip: "Choose a file",
                            note: "CSV, TSV and other text files",
                            dotted: false,
                        };
                        if slot(ui, &t, w, &open) {
                            actions.push(Action::OpenDialog);
                        }
                        ui.add_space(10.0);
                        let two = Slot {
                            icon: kit::Icon::Compare,
                            title: COMPARE_SLOT,
                            link: CHOOSE_TWO,
                            tip: "Choose file A and file B (or both at once)",
                            note: "Or drop two files at once",
                            dotted: true,
                        };
                        if slot(ui, &t, w, &two) {
                            actions.push(Action::NewCompare(None, None));
                        }
                    });
                    ui.add_space(26.0);
                    recent(ui, &t, app, actions);
                    ui.add_space(28.0);
                });
            });
        });
}

/// What a slot shows.
struct Slot {
    icon: kit::Icon,
    title: &'static str,
    link: &'static str,
    tip: &'static str,
    note: &'static str,
    /// Dotted border (the optional second slot), else dashed.
    dotted: bool,
}

/// A dashed slot with an icon, a title and a link; `true` when clicked.
fn slot(ui: &mut egui::Ui, t: &theme::Tokens, width: f32, s: &Slot) -> bool {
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
    let (dash, gap) = if s.dotted { (2.0, 4.0) } else { (7.0, 5.0) };
    for k in 0..4 {
        painter.extend(egui::Shape::dashed_line(
            &[corners[k], corners[(k + 1) % 4]],
            Stroke::new(1.5, color),
            dash,
            gap,
        ));
    }
    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    inner.add_space(SLOT_HEIGHT / 2.0 - 56.0);
    let (icon, _) = inner.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
    kit::paint_icon(inner.painter(), s.icon, icon, t.muted);
    inner.add_space(6.0);
    inner.label(crate::fonts::bold(s.title).size(15.0));
    inner.add_space(4.0);
    let link = inner
        .add(
            egui::Button::new(egui::RichText::new(s.link).color(t.accent).underline()).frame(false),
        )
        .on_hover_text(s.tip);
    inner.label(egui::RichText::new(s.note).color(t.muted));
    link.clicked() || response.clicked()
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
