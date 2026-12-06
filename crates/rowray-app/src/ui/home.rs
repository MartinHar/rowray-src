//! The Home tab (Split Desk, steps 09b, 12 and 13): a heading, the read-only promise, two
//! slots (open one file; compare two), the saved comparisons (run, rename, delete) and the
//! recent files.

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
/// Heading of the saved comparison profiles.
pub const SAVED_COMPARISONS: &str = "Saved comparisons";
/// Runs a profile: a new comparison set up by it, files chosen next.
pub const RUN_PROFILE: &str = "Run on new files…";
/// Profile row buttons.
pub const RENAME_PROFILE: &str = "Rename";
pub const DELETE_PROFILE: &str = "Delete";
/// Confirms a delete.
pub const CONFIRM_DELETE: &str = "Yes, delete";
/// The rename field.
pub const NEW_NAME: &str = "New name";
/// Height of the drop slot.
const SLOT_HEIGHT: f32 = 220.0;
/// Space between the two slots (and the two lists under them).
const SLOT_GAP: f32 = 18.0;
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
                    let w = (ui.available_width() - SLOT_GAP) / 2.0;
                    ui.horizontal(|ui| {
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
                        ui.add_space(SLOT_GAP - ui.spacing().item_spacing.x);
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
                    // Two lists under the two slots, each as wide as the slot above it.
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            saved(ui, &t, app, actions);
                        });
                        ui.add_space(SLOT_GAP - ui.spacing().item_spacing.x);
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            recent(ui, &t, app, actions);
                        });
                    });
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
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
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
        .on_hover_text(s.tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    inner.label(egui::RichText::new(s.note).color(t.muted));
    link.clicked() || response.clicked()
}

/// A list heading with optional buttons at the right; one height for every list, so the
/// two lists side by side start on the same line.
fn section_heading(
    ui: &mut egui::Ui,
    t: &theme::Tokens,
    text: &str,
    buttons: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.set_min_height(ui.spacing().interact_size.y);
        ui.label(crate::fonts::bold(text).size(11.5).color(t.muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), buttons);
    });
}

/// Recent files: open, remove (right-click), clear.
pub(super) fn recent(
    ui: &mut egui::Ui,
    t: &theme::Tokens,
    app: &RowrayApp,
    actions: &mut Vec<Action>,
) {
    section_heading(ui, t, RECENT_HEADING, |ui| {
        if !app.settings.recent_files.is_empty()
            && ui
                .small_button("Clear")
                .on_hover_text("Empty the Recent list")
                .clicked()
        {
            actions.push(Action::ClearRecent);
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

/// A profile row being renamed (with the text typed) or asked about before deleting.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Editing {
    Rename { name: String, text: String },
    Delete(String),
}

/// Saved comparisons: run on new files, rename, delete (asks first).
pub(super) fn saved(
    ui: &mut egui::Ui,
    t: &theme::Tokens,
    app: &RowrayApp,
    actions: &mut Vec<Action>,
) {
    section_heading(ui, t, SAVED_COMPARISONS, |_| {});
    let profiles = &app.settings.profiles;
    if profiles.is_empty() {
        ui.label(
            egui::RichText::new(
                "After a comparison, Save as profile keeps its setup to run again here.",
            )
            .color(t.muted),
        );
        return;
    }
    let state_id = egui::Id::unique("home-profile-edit");
    let mut editing: Option<Editing> = ui.data(|d| d.get_temp(state_id));
    let mut done_editing = false;
    for p in profiles {
        let line = ui.horizontal(|ui| {
            ui.set_min_height(30.0);
            match &mut editing {
                Some(Editing::Rename { name, text }) if *name == p.name => {
                    let label = ui.label(NEW_NAME);
                    let field = ui
                        .add(egui::TextEdit::singleline(text).desired_width(180.0))
                        .labelled_by(label.id);
                    let name_ok = crate::profiles::valid_name(text).map(str::to_owned);
                    let taken = name_ok
                        .as_ref()
                        .is_ok_and(|n| *n != p.name && profiles.iter().any(|x| &x.name == n));
                    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let save = ui
                        .add_enabled(name_ok.is_ok() && !taken, egui::Button::new("Save"))
                        .clicked();
                    if (save || enter)
                        && let Ok(to) = name_ok.clone()
                        && !taken
                    {
                        actions.push(Action::Profile(crate::profiles::ProfileEdit::Rename {
                            from: p.name.clone(),
                            to,
                        }));
                        done_editing = true;
                    }
                    if ui.button("Cancel").clicked() {
                        done_editing = true;
                    }
                    if taken {
                        ui.label(egui::RichText::new("That name is taken.").color(t.error));
                    }
                }
                Some(Editing::Delete(name)) if *name == p.name => {
                    ui.label(format!("Delete “{}”?", p.name));
                    if ui.button(CONFIRM_DELETE).clicked() {
                        actions.push(Action::Profile(crate::profiles::ProfileEdit::Delete(
                            p.name.clone(),
                        )));
                        done_editing = true;
                    }
                    if ui.button("Cancel").clicked() {
                        done_editing = true;
                    }
                }
                _ => {
                    kit::icon(ui, kit::Icon::Compare, t.muted);
                    let name = ui
                        .add(
                            egui::Button::new(crate::fonts::bold(&p.name))
                                .frame(false)
                                .truncate(),
                        )
                        .on_hover_text(format!("{} · {}", p.summary(), RUN_PROFILE));
                    if name.clicked() {
                        actions.push(Action::RunProfile(p.name.clone()));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button(DELETE_PROFILE)
                            .on_hover_text(format!("Delete the profile {}", p.name))
                            .clicked()
                        {
                            editing = Some(Editing::Delete(p.name.clone()));
                        }
                        if ui
                            .small_button(RENAME_PROFILE)
                            .on_hover_text(format!("Rename the profile {}", p.name))
                            .clicked()
                        {
                            editing = Some(Editing::Rename {
                                name: p.name.clone(),
                                text: p.name.clone(),
                            });
                        }
                        if ui
                            .small_button(RUN_PROFILE)
                            .on_hover_text(
                                "A new comparison set up by this profile; choose the two files",
                            )
                            .clicked()
                        {
                            actions.push(Action::RunProfile(p.name.clone()));
                        }
                        ui.add(
                            egui::Label::new(egui::RichText::new(p.summary()).color(t.muted))
                                .truncate(),
                        );
                    });
                }
            }
        });
        let r = line.response.rect;
        ui.painter()
            .hline(ui.max_rect().x_range(), r.bottom() + 2.0, (1.0, t.gline));
    }
    if done_editing {
        editing = None;
    }
    ui.data_mut(|d| match editing {
        Some(e) => {
            d.insert_temp(state_id, e);
        }
        None => d.remove::<Editing>(state_id),
    });
}
