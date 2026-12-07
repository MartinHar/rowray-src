//! The Home tab (Split Desk, steps 09b, 12 and 13): a heading, the read-only promise, two
//! slots (open one file; compare two), the saved comparisons (run, rename, delete) and the
//! recent files.

use eframe::egui::{self, Sense, Stroke, vec2};

use crate::app::{Action, RowrayApp};
use crate::theme;
use crate::ui::{hover, kit};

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
/// Height of a Recent files row.
const ROW_H: f32 = 32.0;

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
    let lift = if hovering {
        1.0
    } else {
        hover::amount(ui, &response)
    };
    let color = hover::mix(t.line, t.accent, lift);
    ui.painter().rect_filled(
        rect.shrink(1.0),
        theme::ROUNDING,
        hover::mix(egui::Color32::TRANSPARENT, t.hover, lift * 0.6),
    );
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
            && kit::small_button(ui, None, "Clear")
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
        let row = recent_row(ui, t, &name, &folder).on_hover_text(path.display().to_string());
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
}

/// One Recent file: the whole row is one target with a faded hover fill (DECISIONS 030);
/// the name, then its folder in muted text, both cut with … when long.
fn recent_row(ui: &mut egui::Ui, t: &theme::Tokens, name: &str, folder: &str) -> egui::Response {
    let width = ui.available_width();
    let (rect, r) = ui.allocate_exact_size(vec2(width, ROW_H), Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name));
    if !ui.is_rect_visible(rect) {
        return r;
    }
    let p = ui.painter();
    let fill = hover::fill(ui, &r, egui::Color32::TRANSPARENT, t.hover);
    p.rect_filled(rect.expand2(vec2(6.0, -1.0)), theme::ROUNDING, fill);
    p.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, t.gline));
    let icon = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 7.0, rect.center().y),
        vec2(14.0, 14.0),
    );
    kit::paint_icon(p, kit::Icon::Clock, icon, t.muted);
    let x = rect.left() + 24.0;
    let room = (rect.right() - x).max(20.0);
    let font = egui::FontId::proportional(13.0);
    let name_g = p.layout_job(one_line(name, font.clone(), t.text, room));
    let name_w = name_g.size().x;
    p.galley(
        egui::pos2(x, rect.center().y - name_g.size().y / 2.0),
        name_g,
        t.text,
    );
    let left = room - name_w - 10.0;
    if left > 30.0 && !folder.is_empty() {
        let g = p.layout_job(one_line(folder, font, t.muted, left));
        let fx = x + name_w + 10.0;
        p.galley(
            egui::pos2(fx, rect.center().y - g.size().y / 2.0),
            g,
            t.muted,
        );
    }
    r
}

/// A single line cut with … to `width`.
fn one_line(
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
    width: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    job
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
                    // Buttons first (right to left), so a long name or summary is cut to
                    // the room left instead of running under them.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::small_button(ui, None, DELETE_PROFILE)
                            .on_hover_text(format!("Delete the profile {}", p.name))
                            .clicked()
                        {
                            editing = Some(Editing::Delete(p.name.clone()));
                        }
                        if kit::small_button(ui, None, RENAME_PROFILE)
                            .on_hover_text(format!("Rename the profile {}", p.name))
                            .clicked()
                        {
                            editing = Some(Editing::Rename {
                                name: p.name.clone(),
                                text: p.name.clone(),
                            });
                        }
                        if kit::small_button(ui, None, RUN_PROFILE)
                            .on_hover_text(
                                "A new comparison set up by this profile; choose the two files",
                            )
                            .clicked()
                        {
                            actions.push(Action::RunProfile(p.name.clone()));
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            kit::icon(ui, kit::Icon::Compare, t.muted);
                            // The name gets up to 60 % of the room; the summary the rest.
                            let max = ui.available_width() * 0.6;
                            let name = ui
                                .scope(|ui| {
                                    ui.set_max_width(max);
                                    ui.add(
                                        egui::Button::new(crate::fonts::bold(&p.name))
                                            .frame(false)
                                            .truncate(),
                                    )
                                })
                                .inner
                                .on_hover_text(format!("{} · {}", p.summary(), RUN_PROFILE));
                            if name.clicked() {
                                actions.push(Action::RunProfile(p.name.clone()));
                            }
                            ui.add(
                                egui::Label::new(egui::RichText::new(p.summary()).color(t.muted))
                                    .truncate(),
                            );
                        });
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
