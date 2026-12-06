//! The centre of a file tab: progress with Cancel, errors, the Reload banner, detection
//! warnings and the grid of the file (its first rows while the rest is counted).

use eframe::egui;
use rowray_core::{CsvSource, FileChange};

use crate::app::{Action, RowrayApp};
use crate::open_file::{FileState, OpenFile};
use crate::theme;
use crate::ui::{grid, kit};

/// Label of the Cancel button while a file opens.
pub const CANCEL_LABEL: &str = "Cancel";
/// Label of the Reload button in the "changed on disk" banner.
pub const RELOAD_LABEL: &str = "Reload";

pub(super) fn draw(ui: &mut egui::Ui, app: &mut RowrayApp, actions: &mut Vec<Action>) {
    let Some(id) = app.active else {
        return;
    };
    let show_spaces = app.settings.show_spaces;
    let calm = app.settings.window_layout == crate::settings::LayoutChoice::NativeCalm;
    let inspector = calm && app.settings.inspector_visible;
    let columns_panel = app.settings.columns_visible;
    let recent = app
        .active_file()
        .is_some_and(|f| app.settings.recent_files.contains(&f.path));
    let history = app.search_history.items();
    let open_paths: Vec<std::path::PathBuf> = app.files.iter().map(|f| f.path.clone()).collect();
    let Some(file) = app.files.iter_mut().find(|f| f.id == id) else {
        return;
    };
    if let Some(change) = file.change {
        banner(ui, file.id, change, actions);
        ui.add_space(10.0);
    }
    match &file.state {
        FileState::Opening => progress(ui, file, "Opening…", actions),
        FileState::Indexing { .. } => progress(ui, file, "Counting rows…", actions),
        FileState::Failed { message } => failed(ui, file, message, recent, actions),
        FileState::Cancelled => {
            ui.heading(&file.name);
            ui.label("Opening was cancelled.");
            ui.horizontal(|ui| {
                if ui.button("Open again").clicked() {
                    actions.push(Action::Reload(file.id));
                }
                if ui.button("Close").clicked() {
                    actions.push(Action::Close(file.id));
                }
            });
        }
        FileState::Ready { .. } => {}
    }
    if let Some(source) = file.state.source() {
        warnings(ui, source);
    }
    with_parts(
        file,
        history,
        show_spaces,
        columns_panel,
        &open_paths,
        calm,
        inspector,
        |grid, view| grid::show(ui, grid, view),
    );
}

/// The shown file's grid and its [`grid::View`] (once rows can be read), for the window
/// toolbar of Native Calm (its search and Export belong to the file shown).
pub(crate) fn with_file<R>(
    app: &mut RowrayApp,
    f: impl FnOnce(&mut crate::grid::GridState, &grid::View<'_>) -> R,
) -> Option<R> {
    let id = app.active?;
    let show_spaces = app.settings.show_spaces;
    let calm = app.settings.window_layout == crate::settings::LayoutChoice::NativeCalm;
    let inspector = calm && app.settings.inspector_visible;
    let columns_panel = app.settings.columns_visible;
    let history = app.search_history.items();
    let open_paths: Vec<std::path::PathBuf> = app.files.iter().map(|f| f.path.clone()).collect();
    let file = app.files.iter_mut().find(|f| f.id == id)?;
    with_parts(
        file,
        history,
        show_spaces,
        columns_panel,
        &open_paths,
        calm,
        inspector,
        f,
    )
}

#[allow(clippy::too_many_arguments)]
fn with_parts<R>(
    file: &mut OpenFile,
    history: &[String],
    show_spaces: bool,
    columns_panel: bool,
    open_paths: &[std::path::PathBuf],
    calm: bool,
    inspector: bool,
    f: impl FnOnce(&mut crate::grid::GridState, &grid::View<'_>) -> R,
) -> Option<R> {
    let OpenFile {
        state, grid, id, ..
    } = file;
    let (source, index, shared) = match &*state {
        FileState::Indexing { source, first } => (source, first, None),
        FileState::Ready { source, index, .. } => (source, &**index, Some((source, index))),
        _ => return None,
    };
    let view = grid::View {
        source,
        index,
        file_id: *id,
        counting: shared.is_none(),
        shared,
        history,
        show_spaces,
        columns_panel,
        open_paths,
        calm,
        inspector,
    };
    Some(f(grid, &view))
}

/// Detection warnings (large file, guessed encoding…), one line each.
fn warnings(ui: &mut egui::Ui, source: &CsvSource) {
    let t = theme::tokens(ui);
    for w in source.warnings() {
        ui.label(egui::RichText::new(w.to_string()).color(t.warn));
    }
}

fn banner(ui: &mut egui::Ui, id: u64, change: FileChange, actions: &mut Vec<Action>) {
    let t = theme::tokens(ui);
    let text = match change {
        FileChange::Modified => "This file changed on disk. Reload to see the new content.",
        FileChange::Truncated => {
            "This file got shorter on disk. Rows past the new end show as empty. Reload it."
        }
        FileChange::Missing => "This file was moved or deleted. Rowray still shows what it read.",
        FileChange::Unchanged => return,
    };
    egui::Frame::new()
        .fill(t.warn_bg)
        .corner_radius(theme::ROUNDING)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(text).color(t.warn));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Dismiss").clicked() {
                        actions.push(Action::DismissChange(id));
                    }
                    if change != FileChange::Missing && ui.button(RELOAD_LABEL).clicked() {
                        actions.push(Action::Reload(id));
                    }
                });
            });
        });
}

/// Opening or counting rows: one line (what, the file, percent and time, Cancel) over a
/// slim bar. No spinner here: the tab already has one (DECISIONS 032).
fn progress(ui: &mut egui::Ui, file: &OpenFile, what: &str, actions: &mut Vec<Action>) {
    let t = theme::tokens(ui);
    let (fraction, elapsed) = file.progress().unwrap_or((0.0, Default::default()));
    let fraction = fraction.clamp(0.0, 1.0);
    let width = ui.available_width().min(PROGRESS_W);
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.label(format!("{what} {}", file.name));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::small_button(ui, None, CANCEL_LABEL).clicked() {
                        actions.push(Action::Cancel(file.id));
                    }
                    ui.label(
                        egui::RichText::new(format!(
                            "{:.0} %  ·  {:.1} s",
                            fraction * 100.0,
                            elapsed.as_secs_f64()
                        ))
                        .color(t.muted),
                    );
                });
            });
            ui.add_space(6.0);
            let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 4.0), egui::Sense::hover());
            r.widget_info(|| {
                let mut info =
                    egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, "Progress");
                info.value = Some(f64::from(fraction) * 100.0);
                info
            });
            let p = ui.painter();
            p.rect_filled(rect, 2.0, t.line);
            let done = egui::Rect::from_min_size(rect.min, egui::vec2(width * fraction, 4.0));
            p.rect_filled(done, 2.0, t.accent);
        });
    });
    ui.add_space(12.0);
}

/// Widest the loading bar gets.
const PROGRESS_W: f32 = 420.0;

fn failed(
    ui: &mut egui::Ui,
    file: &OpenFile,
    message: &str,
    recent: bool,
    actions: &mut Vec<Action>,
) {
    let t = theme::tokens(ui);
    ui.heading(&file.name);
    // Selectable: the message and the path are worth copying into a bug report.
    ui.add(egui::Label::new(egui::RichText::new(message).color(t.error)).selectable(true));
    ui.add(
        egui::Label::new(egui::RichText::new(file.path.display().to_string()).weak())
            .selectable(true),
    );
    ui.horizontal(|ui| {
        if ui.button("Try again").clicked() {
            actions.push(Action::Reload(file.id));
        }
        if recent && ui.button("Remove from Recent").clicked() {
            actions.push(Action::RemoveRecent(file.path.clone()));
            actions.push(Action::Close(file.id));
        }
        if ui.button("Close").clicked() {
            actions.push(Action::Close(file.id));
        }
    });
}
