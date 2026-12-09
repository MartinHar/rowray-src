//! The compare tab's dialogs (step 13, Split Desk mockup): "Compare report" (HTML report or
//! CSV of differences) and "Save as profile", the report's note with progress and Stop, and
//! the "Load profile" menu of the setup.

use eframe::egui::{self, RichText};

use crate::app::Action;
use crate::compare::{CompareDoc, ReportKind};
use crate::grid::out::NOTE_FOR;
use crate::profiles::{Profile, ProfileEdit, valid_name};
use crate::theme::{self, Tokens};
use crate::ui::{choice, dialog, format_count, kit};
use rowray_core::compare::report::REPORT_ROWS;

/// Results button: opens the Report dialog.
pub const REPORT_BUTTON: &str = "Report…";
/// Title of the Report dialog.
pub const REPORT_TITLE: &str = "Compare report";
/// Report choices.
pub const HTML_REPORT: &str = "HTML report";
pub const CSV_DIFFERENCES: &str = "CSV of differences";
/// The Report dialog's main button.
pub const SAVE_REPORT: &str = "Save report…";
/// Opens the Save as profile dialog (setup footer and results headline).
pub const SAVE_PROFILE: &str = "Save as profile";
/// The name field of the Save as profile dialog.
pub const PROFILE_NAME: &str = "Profile name";
/// The dialog's Save button (Replace when the name is taken).
pub const SAVE: &str = "Save";
pub const REPLACE: &str = "Replace";
/// The setup's profile menu.
pub const LOAD_PROFILE: &str = "Load profile";
/// Stops a report being written.
pub const STOP_REPORT: &str = "Stop report";
/// Formula protection for the CSV.
const PROTECT: &str = "Protect against spreadsheet formulas";

/// The Report dialog, if open.
pub(super) fn report_dialog(ctx: &egui::Context, doc: &mut CompareDoc) {
    if !doc.report.open {
        return;
    }
    let Some(done) = doc.done.as_ref() else {
        doc.report.open = false;
        return;
    };
    let c = done.comparison.counts;
    let total = c.changed + c.added + c.removed;
    let (mut close, mut go) = (false, false);
    let id = egui::Id::unique(("report-dialog", doc.id));
    let modal = dialog::show(ctx, id, 540.0, |ui| {
        dialog::header(ui, Some(kit::Icon::Export), REPORT_TITLE, &mut close);
        dialog::section(ui, "Save as", true);
        let listed = if total > REPORT_ROWS as u64 {
            format!(
                "the first {} differences ({} in total)",
                format_count(REPORT_ROWS as u64),
                format_count(total)
            )
        } else {
            let word = if total == 1 {
                "difference"
            } else {
                "differences"
            };
            format!("all {} {word}", format_count(total))
        };
        let r = &mut doc.report;
        let html = format!(
            "One file that opens offline in any browser: files, options, summary, warnings and {listed}."
        );
        if choice::radio(ui, r.kind == ReportKind::Html, HTML_REPORT, &html).clicked() {
            r.kind = ReportKind::Html;
        }
        if choice::radio(
            ui,
            r.kind == ReportKind::Csv,
            CSV_DIFFERENCES,
            "Every difference: one line per changed cell, added or removed row. Values as stored.",
        )
        .clicked()
        {
            r.kind = ReportKind::Csv;
        }
        if r.kind == ReportKind::Csv {
            dialog::section(ui, "Options", false);
            choice::check(
                ui,
                &mut r.protect,
                PROTECT,
                "Adds ' before values that start with = + - @ (or a tab).",
            );
        }
        dialog::footer(
            ui,
            "Writes a new file. The compared files are never changed.",
            |ui| {
                go = kit::primary(ui, Some(kit::Icon::Export), SAVE_REPORT).clicked();
                close |= kit::button(ui, None, "Cancel", None, false).clicked();
            },
        );
    });
    if go && let Some(done) = doc.done.as_ref() {
        doc.report.ask(ctx, done);
    }
    if close || modal.should_close() {
        doc.report.open = false;
    }
}

/// The "Save as profile" dialog, if open.
pub(super) fn save_dialog(
    ctx: &egui::Context,
    doc: &mut CompareDoc,
    profiles: &[Profile],
    actions: &mut Vec<Action>,
) {
    let Some(name) = doc.save_name.as_mut() else {
        return;
    };
    let (mut close, mut save) = (false, false);
    let checked = valid_name(name).map(str::to_owned);
    let taken = checked
        .as_ref()
        .is_ok_and(|n| profiles.iter().any(|p| &p.name == n));
    let id = egui::Id::unique(("save-profile", doc.id));
    let modal = dialog::show(ctx, id, 420.0, |ui| {
        let t = theme::tokens(ui);
        dialog::header(ui, Some(kit::Icon::File), SAVE_PROFILE, &mut close);
        ui.label(
            RichText::new(
                "Keeps the key, column mapping, ignored columns and options, to run again on new files. No file contents are saved.",
            )
            .color(t.muted),
        );
        ui.add_space(dialog::GAP - 6.0);
        let label = ui.label(crate::fonts::bold(PROFILE_NAME).size(11.5).color(t.muted));
        let field = ui
            .add(
                egui::TextEdit::singleline(name)
                    .desired_width(f32::INFINITY)
                    .hint_text("Orders daily check"),
            )
            .labelled_by(label.id);
        if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            save = true;
        }
        if !field.has_focus() && ui.memory(|m| m.focused().is_none()) {
            field.request_focus();
        }
        match &checked {
            Err(e) if !name.is_empty() => {
                ui.label(RichText::new(*e).color(t.error));
            }
            Ok(n) if taken => {
                ui.label(
                    RichText::new(format!("A profile named “{n}” exists. Saving replaces it."))
                        .color(t.warn),
                );
            }
            _ => {}
        }
        dialog::footer(ui, "", |ui| {
            let label = if taken { REPLACE } else { SAVE };
            let ok = checked.is_ok();
            save |= ui
                .add_enabled_ui(ok, |ui| kit::primary(ui, None, label))
                .inner
                .clicked();
            close |= kit::button(ui, None, "Cancel", None, false).clicked();
        });
    });
    if save && let Ok(n) = checked {
        let profile = Profile::from_setup(&n, &doc.setup);
        doc.profile = Some(crate::compare::LoadedProfile {
            profile: profile.clone(),
            missing: Vec::new(),
        });
        actions.push(Action::Profile(ProfileEdit::Save(profile)));
        close = true;
    }
    if close || modal.should_close() {
        doc.save_name = None;
    }
}

/// Opens "Save as profile" with a name to start from.
pub(super) fn open_save(doc: &mut CompareDoc) {
    let name = doc
        .profile
        .as_ref()
        .map_or_else(|| doc.name(), |p| p.profile.name.clone());
    doc.save_name = Some(name);
}

/// The setup's "Load profile" menu (nothing when no profile is saved).
pub(super) fn load_menu(ui: &mut egui::Ui, doc: &mut CompareDoc, profiles: &[Profile]) {
    if profiles.is_empty() {
        return;
    }
    ui.menu_button(LOAD_PROFILE, |ui| {
        for p in profiles {
            let r = ui.button(&p.name).on_hover_text(p.summary());
            if r.clicked() {
                doc.load_profile(p.clone());
                ui.close();
            }
        }
    });
}

/// The report's note under the results headline: progress with Stop, or how it went.
pub(super) fn report_note(ui: &mut egui::Ui, t: &Tokens, doc: &mut CompareDoc) {
    if let Some(fraction) = doc.report.running() {
        let mut stop = false;
        ui.horizontal(|ui| {
            ui.label("Writing the report…");
            ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width(200.0)
                    .show_percentage(),
            );
            stop = ui.button("Stop").on_hover_text(STOP_REPORT).clicked();
        });
        if stop {
            doc.report.stop();
        }
        return;
    }
    let Some(note) = doc.report.note.clone() else {
        return;
    };
    if !note.error && note.at.elapsed() > NOTE_FOR * 2 {
        doc.report.note = None;
        return;
    }
    if !note.error {
        ui.ctx()
            .request_repaint_after((NOTE_FOR * 2).saturating_sub(note.at.elapsed()));
    }
    ui.horizontal(|ui| {
        let color = if note.error { t.error } else { t.muted };
        ui.label(RichText::new(&note.text).color(color));
        if note.error && kit::small_button(ui, None, "Close").clicked() {
            doc.report.note = None;
        }
    });
}
