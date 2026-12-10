//! The crash recovery prompt (step 22): one window per journal found at start.

use eframe::egui;

use crate::app::recovery::{FileNow, Found};
use crate::app::{Action, RecoveryAnswer, RowrayApp};
use crate::ui::{dialog, kit};

/// Window title and button labels (tests click them by name).
pub const TITLE: &str = "Unsaved changes found";
pub const RESTORE: &str = "Restore";
pub const OPEN_COPY: &str = "Open as Save As copy";
pub const DISCARD: &str = "Discard";
pub const LATER: &str = "Later";

/// Width of the window's content.
const WIDTH: f32 = 440.0;

/// Draws the prompt for the first journal waiting for an answer.
pub fn show(ctx: &egui::Context, app: &RowrayApp, actions: &mut Vec<Action>) {
    let Some(found) = app.recovery.current() else {
        return;
    };
    let mut out = None;
    let mut closed = false;
    let wid = egui::Id::unique(("recovery", &found.journal_path));
    dialog::show(ctx, wid, WIDTH, |ui| {
        dialog::header(ui, Some(kit::Icon::File), TITLE, &mut closed);
        ui.label(question(found));
        dialog::note(ui, &detail(found));
        dialog::footer(ui, "", |ui| {
            match found.now {
                FileNow::Same => {
                    if kit::primary(ui, None, RESTORE).clicked() {
                        out = Some(RecoveryAnswer::Restore);
                    }
                }
                FileNow::Changed => {
                    if kit::primary(ui, None, OPEN_COPY).clicked() {
                        out = Some(RecoveryAnswer::Restore);
                    }
                }
                FileNow::Missing => {}
            }
            if kit::button(ui, None, DISCARD, None, false)
                .on_hover_text("Forget these changes")
                .clicked()
            {
                out = Some(RecoveryAnswer::Discard);
            }
            if kit::button(ui, None, LATER, None, false)
                .on_hover_text("Keep them and ask again at the next start")
                .clicked()
            {
                out = Some(RecoveryAnswer::Later);
            }
        });
    });
    if closed {
        out = Some(RecoveryAnswer::Later);
    }
    if let Some(a) = out {
        actions.push(Action::Recovery(a));
    }
}

/// The question asked about `found`.
pub fn question(found: &Found) -> String {
    let name = found.name();
    match found.now {
        FileNow::Same => format!("Restore unsaved changes to {name}?"),
        FileNow::Changed => format!("{name} changed on disk since its unsaved changes were made."),
        FileNow::Missing => format!("{name} has unsaved changes, but the file can't be found."),
    }
}

fn detail(found: &Found) -> String {
    let path = found.meta.path.display();
    let mut s = match found.now {
        FileNow::Same => format!("Rowray closed before they were saved. {path}"),
        FileNow::Changed => format!(
            "They can be put on the file as it is now and saved only under another name. {path}"
        ),
        FileNow::Missing => {
            format!("Choose Later to keep them until the file is back. {path}")
        }
    };
    if found.journal.dropped > 0 {
        s.push_str(" · The last change was cut short and is left out.");
    }
    s
}
