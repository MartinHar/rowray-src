//! The windows of a save (step 20): the confirmation, unsaved changes, a file changed on
//! disk, a value the encoding can't hold, the progress with Stop, and a failure. Modal:
//! nothing can be edited while one is open, so no change is made during a save.

use eframe::egui;

use crate::app::{Action, EditAction, RowrayApp};
use crate::save_flow::{SaveStep, Then};
use crate::theme;
use crate::ui::{dialog, kit};

/// Button labels (tests click them by name).
pub const SAVE: &str = "Save";
pub const SAVE_AS: &str = "Save As…";
pub const SAVE_AS_UTF8: &str = "Save As UTF-8…";
pub const DONT_SAVE: &str = "Don't save";
pub const OVERWRITE: &str = "Overwrite";
pub const CANCEL: &str = "Cancel";
pub const STOP_SAVE: &str = "Stop";
pub const GO_TO_FIRST: &str = "Go to first";
pub const OK: &str = "OK";
pub const SAVE_ORDER: &str = "Save column order";

/// Width of the windows' content.
const WIDTH: f32 = 420.0;

/// Draws the save window of the file shown, if it has one.
pub fn show(ctx: &egui::Context, app: &RowrayApp, actions: &mut Vec<Action>) {
    let Some(f) = app.active_file() else {
        return;
    };
    let Some(step) = &f.save else {
        return;
    };
    let id = f.id;
    let name = f.name.as_str();
    let e = f.grid.edit.edits();
    let changes = crate::ui::change_summary(&crate::ui::ChangeCounts::of(e));
    let mut out: Option<EditAction> = None;
    let mut closed = false;
    let wid = egui::Id::unique(("save-prompt", id));
    match step {
        SaveStep::Confirm(then) => {
            let then = *then;
            let moved = f.grid.columns_moved();
            let order_id = wid.with("order");
            let mut order = ctx.data(|d| d.get_temp::<bool>(order_id)).unwrap_or(false);
            dialog::show(ctx, wid, WIDTH, |ui| {
                dialog::header(ui, Some(kit::Icon::File), "Save changes", &mut closed);
                ui.label(format!("Save over {name}?"));
                if !changes.is_empty() {
                    dialog::note(ui, &format!("{changes}."));
                }
                dialog::note(ui, &format!("The original is kept as {name}.bak."));
                if moved {
                    kit::check(ui, &mut order, SAVE_ORDER).on_hover_text(
                        "Save the columns in the order the grid shows them. \
                         Otherwise moving columns only changes the view.",
                    );
                }
                dialog::footer(ui, "", |ui| {
                    if kit::primary(ui, None, SAVE).clicked() {
                        out = Some(EditAction::Confirmed(then));
                    }
                    if kit::button(ui, None, SAVE_AS, None, false).clicked() {
                        out = Some(EditAction::SaveAs(then));
                    }
                    if kit::button(ui, None, CANCEL, None, false).clicked() {
                        closed = true;
                    }
                });
            });
            ctx.data_mut(|d| d.insert_temp(order_id, order));
            if order
                && moved
                && matches!(out, Some(EditAction::Confirmed(_) | EditAction::SaveAs(_)))
            {
                actions.push(Action::Edit(id, EditAction::SaveColumnOrder));
            }
        }
        SaveStep::AskUnsaved(then) => {
            let then = *then;
            let why = match then {
                Then::Close => "before closing it",
                Then::Quit => "before Rowray quits",
                Then::EditOff | Then::Stay => "before editing is turned off",
            };
            dialog::show(ctx, wid, WIDTH, |ui| {
                dialog::header(ui, Some(kit::Icon::File), "Unsaved changes", &mut closed);
                ui.label(format!("Save the changes to {name} {why}?"));
                if !changes.is_empty() {
                    dialog::note(ui, &format!("{changes}."));
                }
                dialog::note(ui, &format!("Saving keeps the original as {name}.bak."));
                dialog::footer(ui, "", |ui| {
                    if kit::primary(ui, None, SAVE).clicked() {
                        out = Some(EditAction::SaveThen(then));
                    }
                    if kit::button(ui, None, DONT_SAVE, None, false).clicked() {
                        out = Some(EditAction::DontSave(then));
                    }
                    if kit::button(ui, None, CANCEL, None, false).clicked() {
                        closed = true;
                    }
                });
            });
        }
        SaveStep::ChangedOnDisk(then) => {
            let then = *then;
            dialog::show(ctx, wid, WIDTH, |ui| {
                dialog::header(
                    ui,
                    Some(kit::Icon::File),
                    "File changed on disk",
                    &mut closed,
                );
                ui.label(format!("{name} changed on disk since it was opened."));
                dialog::note(
                    ui,
                    "Saving over it replaces what the other program wrote. Save As keeps both.",
                );
                dialog::footer(ui, "", |ui| {
                    if kit::primary(ui, None, SAVE_AS).clicked() {
                        out = Some(EditAction::SaveAs(then));
                    }
                    if kit::button(ui, None, OVERWRITE, None, false).clicked() {
                        out = Some(EditAction::Overwrite(then));
                    }
                    if kit::button(ui, None, CANCEL, None, false).clicked() {
                        closed = true;
                    }
                });
            });
        }
        SaveStep::Blocked {
            message,
            first,
            then,
        } => {
            let (then, first) = (*then, *first);
            dialog::show(ctx, wid, WIDTH, |ui| {
                dialog::header(
                    ui,
                    Some(kit::Icon::File),
                    "Can't save in this encoding",
                    &mut closed,
                );
                ui.label(message.as_str());
                dialog::note(ui, "Nothing was written. Your changes are kept.");
                dialog::footer(ui, "", |ui| {
                    if kit::primary(ui, None, SAVE_AS_UTF8).clicked() {
                        out = Some(EditAction::SaveAsUtf8(then));
                    }
                    if let Some((row, field)) = first
                        && kit::button(ui, None, GO_TO_FIRST, None, false).clicked()
                    {
                        out = Some(EditAction::GoTo(row, field));
                    }
                    if kit::button(ui, None, CANCEL, None, false).clicked() {
                        closed = true;
                    }
                });
            });
        }
        SaveStep::Writing(w) => {
            let fraction = w.progress.fraction();
            dialog::show(ctx, wid, WIDTH, |ui| {
                let t = theme::tokens(ui);
                let mut ignore = false;
                dialog::header(
                    ui,
                    Some(kit::Icon::File),
                    &format!("Saving {name}"),
                    &mut ignore,
                );
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .desired_height(6.0)
                        .fill(t.accent),
                );
                dialog::note(ui, "Stop leaves the file as it was.");
                dialog::footer(ui, &format!("{:.0} %", fraction * 100.0), |ui| {
                    if kit::button(ui, None, STOP_SAVE, None, false).clicked() {
                        out = Some(EditAction::Stop);
                    }
                });
                if ignore {
                    out = Some(EditAction::Stop);
                }
            });
        }
        SaveStep::Releasing { .. } => {
            dialog::show(ctx, wid, WIDTH, |ui| {
                let mut ignore = false;
                dialog::header(
                    ui,
                    Some(kit::Icon::File),
                    &format!("Saving {name}"),
                    &mut ignore,
                );
                dialog::note(ui, "Putting the new file in place…");
            });
        }
        SaveStep::Failed(message) => {
            dialog::show(ctx, wid, WIDTH, |ui| {
                dialog::header(ui, Some(kit::Icon::File), "Couldn't save", &mut closed);
                ui.label(message.as_str());
                dialog::note(ui, "The file is unchanged and your changes are kept.");
                dialog::footer(ui, "", |ui| {
                    if kit::primary(ui, None, OK).clicked() {
                        closed = true;
                    }
                    if kit::button(ui, None, SAVE_AS, None, false).clicked() {
                        out = Some(EditAction::SaveAs(Then::Stay));
                    }
                });
            });
        }
        SaveStep::Choosing { .. } => {}
    }
    if closed && out.is_none() {
        out = Some(EditAction::Cancel);
    }
    if let Some(a) = out {
        actions.push(Action::Edit(id, a));
    }
}
