//! The Native Calm sidebar: what is open (files and comparisons; click to show, × to
//! close), Recent (click to open, right-click to remove), Saved comparisons (click to run
//! on new files) and, under them, the columns of the file shown (the same list as Split
//! Desk's columns panel).

use eframe::egui::{self, Rect, Sense, pos2, vec2};

use super::section;
use crate::app::{Action, RowrayApp};
use crate::theme::{self, Tokens};
use crate::ui::{format_bytes, kit};

/// Recent files listed in the sidebar (the start screen lists them all).
const RECENT_SHOWN: usize = 6;
/// Height of a row.
const ROW_H: f32 = 27.0;

pub(super) fn draw(ui: &mut egui::Ui, app: &mut RowrayApp, actions: &mut Vec<Action>) {
    let t = theme::tokens(ui);
    let columns_of = app
        .active_file()
        .filter(|f| f.state.source().is_some() && f.grid.columns().is_some())
        .map(|f| f.id);
    egui::ScrollArea::vertical()
        .id_salt("calm-sidebar-lists")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            lists(ui, &t, app, actions);
            // The columns of the file shown: a section closed by default (DECISIONS 026).
            if let Some(id) = columns_of
                && let Some(file) = app.files.iter_mut().find(|f| f.id == id)
            {
                ui.add_space(14.0);
                egui::CollapsingHeader::new(
                    crate::fonts::bold(super::COLUMNS_SECTION)
                        .size(11.5)
                        .color(t.muted),
                )
                .id_salt(("calm-columns", id))
                .default_open(false)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    crate::ui::columns::draw(ui, &mut file.grid, id, false);
                });
            }
        });
}

fn lists(ui: &mut egui::Ui, t: &Tokens, app: &RowrayApp, actions: &mut Vec<Action>) {
    ui.spacing_mut().item_spacing.y = 0.0;
    // Little space above the first heading. Not a negative space: that made the content
    // taller than the room it measured, and the sidebar scrolled by a few points.
    super::section_at(ui, t, super::OPEN_SECTION, 2.0);
    if app.files.is_empty() && app.compares.is_empty() {
        ui.label(egui::RichText::new("Nothing open").color(t.muted));
    }
    for f in &app.files {
        let size = f.state.source().map(|s| format_bytes(s.file_len()));
        let title = f.title();
        let item = Item {
            icon: kit::Icon::File,
            name: &title,
            note: size.as_deref(),
            tip: &f.path.display().to_string(),
            selected: app.active == Some(f.id),
            busy: f.state.is_busy(),
            close: true,
        };
        let (open, close) = item.show(ui, t);
        if open {
            actions.push(Action::Select(f.id));
        }
        if close {
            actions.push(Action::Close(f.id));
        }
    }
    for c in &app.compares {
        let name = c.name();
        let item = Item {
            icon: kit::Icon::Compare,
            name: &name,
            note: None,
            tip: &format!("Comparison of {name}"),
            selected: app.active == Some(c.id),
            busy: c.running().is_some(),
            close: true,
        };
        let (open, close) = item.show(ui, t);
        if open {
            actions.push(Action::Select(c.id));
        }
        if close {
            actions.push(Action::Close(c.id));
        }
    }
    let recent: Vec<_> = app
        .settings
        .recent_files
        .iter()
        .filter(|p| !app.files.iter().any(|f| &f.path == *p))
        .take(RECENT_SHOWN)
        .collect();
    if !recent.is_empty() {
        section(ui, t, super::RECENT_SECTION);
        for path in recent {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            let item = Item {
                icon: kit::Icon::Clock,
                name: &name,
                note: None,
                tip: &path.display().to_string(),
                selected: false,
                busy: false,
                close: false,
            };
            let (r, (open, _)) = item.show_response(ui, t);
            if open {
                actions.push(Action::Open(path.clone()));
            }
            r.context_menu(|ui| {
                if ui.button("Remove from Recent").clicked() {
                    actions.push(Action::RemoveRecent(path.clone()));
                    ui.close();
                }
            });
        }
    }
    if !app.settings.profiles.is_empty() {
        section(ui, t, super::SAVED_SECTION);
        for p in &app.settings.profiles {
            let item = Item {
                icon: kit::Icon::Star,
                name: &p.name,
                note: None,
                tip: &format!(
                    "{} · {}\nClick to run it on two new files. Rename or delete it on the start screen.",
                    p.summary(),
                    crate::ui::RUN_PROFILE
                ),
                selected: false,
                busy: false,
                close: false,
            };
            if item.show(ui, t).0 {
                actions.push(Action::RunProfile(p.name.clone()));
            }
        }
    }
}

/// One row of a list.
struct Item<'a> {
    icon: kit::Icon,
    name: &'a str,
    /// Small grey text at the right (a size).
    note: Option<&'a str>,
    tip: &'a str,
    selected: bool,
    busy: bool,
    /// Has a × (shown on hover and when selected).
    close: bool,
}

impl Item<'_> {
    /// Returns (clicked, × clicked).
    fn show(&self, ui: &mut egui::Ui, t: &Tokens) -> (bool, bool) {
        self.show_response(ui, t).1
    }

    fn show_response(&self, ui: &mut egui::Ui, t: &Tokens) -> (egui::Response, (bool, bool)) {
        let w = ui.available_width();
        let (rect, r) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::click());
        let name = self.name.to_owned();
        let selected = self.selected;
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &name));
        let close_rect = Rect::from_center_size(
            pos2(rect.right() - 4.0 - kit::SMALL_H / 2.0, rect.center().y),
            vec2(kit::SMALL_H, kit::SMALL_H),
        );
        let fill = if self.selected {
            t.selected
        } else {
            crate::ui::hover::fill(ui, &r, egui::Color32::TRANSPARENT, t.hover)
        };
        let p = ui.painter();
        p.rect_filled(rect, 5.0, fill);
        let mut x = rect.left() + 8.0;
        let icon_rect = Rect::from_center_size(pos2(x + 7.5, rect.center().y), vec2(15.0, 15.0));
        if self.busy {
            egui::Spinner::new().size(12.0).paint_at(ui, icon_rect);
        } else {
            kit::paint_icon(ui.painter(), self.icon, icon_rect, t.text);
        }
        x += 15.0 + 7.0;
        let show_close = self.close && (r.hovered() || self.selected);
        let mut right = rect.right() - 8.0;
        if show_close {
            right = close_rect.left() - 2.0;
        }
        if let Some(note) = self.note.filter(|_| !show_close) {
            let g = ui.painter().layout_no_wrap(
                note.to_owned(),
                egui::FontId::proportional(11.5),
                t.muted,
            );
            right -= g.size().x;
            ui.painter()
                .galley(pos2(right, rect.center().y - g.size().y / 2.0), g, t.muted);
            right -= 8.0;
        }
        let font = egui::FontId::proportional(12.5);
        let job = egui::text::LayoutJob {
            wrap: egui::text::TextWrapping::truncate_at_width((right - x).max(10.0)),
            ..egui::text::LayoutJob::simple_singleline(name.clone(), font, t.text)
        };
        let g = ui.painter().layout_job(job);
        ui.painter()
            .galley(pos2(x, rect.center().y - g.size().y / 2.0), g, t.text);
        let mut close = false;
        if self.close {
            let cid = ui.scope_id().with(("sidebar-close", self.name));
            let label = format!("Close {}", self.name);
            if show_close {
                let c = ui.interact(close_rect, cid, Sense::click());
                c.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
                let fill = crate::ui::hover::fill(ui, &c, egui::Color32::TRANSPARENT, t.line);
                ui.painter().rect_filled(close_rect, 4.0, fill);
                kit::paint_icon(
                    ui.painter(),
                    kit::Icon::Close,
                    Rect::from_center_size(close_rect.center(), vec2(10.0, 10.0)),
                    t.text,
                );
                close = c.on_hover_text(&label).clicked();
            }
        }
        let r = r.on_hover_text(self.tip);
        let open = r.clicked() && !close;
        // The middle button closes, as on the tabs.
        let close = close || (self.close && r.middle_clicked());
        (r, (open, close))
    }
}
