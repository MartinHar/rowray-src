//! Sidebar: open files (select, close) and recent files (open, remove, clear).

use eframe::egui;

use crate::app::{Action, RowrayApp};
use crate::open_file::FileState;
use crate::theme;

/// Heading of the open-files section.
pub const OPEN_FILES_HEADING: &str = "Open files";
/// Heading of the recent-files section.
pub const RECENT_HEADING: &str = "Recent";

pub(super) fn draw(ui: &mut egui::Ui, app: &RowrayApp, actions: &mut Vec<Action>) {
    let t = theme::tokens(ui);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            heading(ui, OPEN_FILES_HEADING);
            if app.files.is_empty() {
                ui.weak("None");
            }
            for file in &app.files {
                let selected = app.active == Some(file.id);
                ui.horizontal(|ui| {
                    let close = ui
                        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let close = ui
                                .small_button("×")
                                .on_hover_text(format!("Close {}", file.name));
                            let label = match &file.state {
                                FileState::Failed { .. } => {
                                    egui::RichText::new(&file.name).color(t.error)
                                }
                                FileState::Cancelled => egui::RichText::new(&file.name).weak(),
                                _ => egui::RichText::new(&file.name),
                            };
                            if file.state.is_busy() {
                                ui.spinner();
                            }
                            let row = ui
                                .add_sized(
                                    ui.available_size(),
                                    egui::Button::selectable(selected, label)
                                        .truncate()
                                        .right_text(""),
                                )
                                .on_hover_text(file.path.display().to_string());
                            if row.clicked() {
                                actions.push(Action::Select(file.id));
                            }
                            close
                        })
                        .inner;
                    if close.clicked() {
                        actions.push(Action::Close(file.id));
                    }
                });
            }

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                heading(ui, RECENT_HEADING);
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
                ui.weak("None");
            }
            // Left-aligned like the open files above (a sized button centres its text).
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                for path in &app.settings.recent_files {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string());
                    let row = ui
                        .add(egui::Button::selectable(false, name).truncate())
                        .on_hover_text(path.display().to_string());
                    if row.clicked() {
                        actions.push(Action::Open(path.clone()));
                    }
                    row.context_menu(|ui| {
                        if ui.button("Remove from Recent").clicked() {
                            actions.push(Action::RemoveRecent(path.clone()));
                            ui.close();
                        }
                    });
                }
            });
        });
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).small().strong().weak());
}
