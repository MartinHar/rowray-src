//! The setup screen (mockup "Compare two files"): the two files, how rows are matched
//! (key columns with a uniqueness line, or row number), the columns table with renames and
//! ignored columns, the options, the warnings found before the run, and Compare.

use eframe::egui;

use super::options;
use crate::compare::{CompareDoc, KeyState, Which};
use crate::open_file::FileState;
use crate::profiles::Profile;
use crate::theme::{self, Tokens};
use crate::ui::choice;
use crate::ui::{format_bytes, format_count, kit};

/// Heading of the setup screen.
pub const SETUP_HEADING: &str = "Compare two files";
/// The button that picks a file for a side.
pub const CHOOSE_FILE: &str = "Choose…";
/// The swap button.
pub const SWAP: &str = "Swap A and B";
/// Match by key columns.
pub const BY_KEY: &str = "Key columns";
/// Match by row number.
pub const BY_ROW: &str = "Row number";
/// The menu that adds a key column.
pub const ADD_KEY: &str = "Add column";
/// Options.
/// Run the comparison.
pub const COMPARE_BUTTON: &str = "Compare";
/// Stop a running comparison.
pub const STOP_COMPARE: &str = "Stop";
/// Back to the last results.
pub const SHOW_RESULTS: &str = "Show results";
/// Widest the page gets.
const PAGE_MAX: f32 = 1040.0;

pub(super) fn draw(ui: &mut egui::Ui, doc: &mut CompareDoc, profiles: &[Profile]) {
    let t = theme::tokens(ui);
    // Compare (or the progress) stays at the bottom, whatever the number of columns.
    egui::Panel::bottom(("compare-footer", doc.id))
        .frame(
            egui::Frame::new()
                .fill(t.bg)
                .stroke(egui::Stroke::new(1.0, t.line))
                .inner_margin(egui::Margin::symmetric(24, 10)),
        )
        .show(ui, |ui| footer(ui, &t, doc));
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let width = (ui.available_width() - 64.0).clamp(300.0, PAGE_MAX);
            let side = ((ui.available_width() - width) / 2.0).max(0.0);
            ui.add_space(22.0);
            ui.horizontal(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.horizontal(|ui| {
                        ui.label(crate::fonts::bold(SETUP_HEADING).size(22.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            super::dialogs::load_menu(ui, doc, profiles);
                            if let Some(p) = &doc.profile {
                                ui.label(
                                    egui::RichText::new(format!("Profile: {}", p.profile.name))
                                        .color(t.muted),
                                );
                            }
                        });
                    });
                    ui.label(
                        egui::RichText::new(
                            "Choose how rows are matched. You can change everything after the first run.",
                        )
                        .color(t.muted),
                    );
                    ui.add_space(14.0);
                    files(ui, &t, doc);
                    ui.add_space(14.0);
                    if doc.ready().is_some() {
                        ui.columns(2, |cols| {
                            // Options and warnings first: they are short and come before the
                            // long columns table when read top-down.
                            matching(&mut cols[0], &t, doc);
                            options::options(&mut cols[1], &t, doc);
                            options::warnings(&mut cols[1], &t, doc);
                        });
                    } else {
                        ui.label(
                            egui::RichText::new("Choose both files to set up the comparison.")
                                .color(t.muted),
                        );
                    }
                    ui.add_space(28.0);
                });
            });
        });
}

/// A small grey section heading.
pub(super) fn section(ui: &mut egui::Ui, t: &Tokens, text: &str) {
    ui.add_space(14.0);
    ui.label(crate::fonts::bold(text).size(11.5).color(t.muted));
    ui.add_space(2.0);
}

/// File A and File B, each with Choose…, and Swap between them.
fn files(ui: &mut egui::Ui, t: &Tokens, doc: &mut CompareDoc) {
    let mut choose = None;
    let mut swap = false;
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 40.0) / 2.0;
        for (side, title) in [(Which::A, "File A (before)"), (Which::B, "File B (after)")] {
            ui.vertical(|ui| {
                ui.set_width(w);
                section(ui, t, title);
                if file_field(ui, t, doc, side) {
                    choose = Some(side);
                }
            });
            if side == Which::A {
                ui.vertical(|ui| {
                    ui.add_space(30.0);
                    let r = ui
                        .add(egui::Button::new(egui::RichText::new("⇄").monospace()).frame(false))
                        .on_hover_text(SWAP);
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, SWAP));
                    swap = r.clicked();
                });
            }
        }
    });
    if let Some(side) = choose {
        doc.choose(side, ui.ctx());
    }
    if swap {
        doc.swap();
    }
}

/// One file's field: name, size or progress, Choose…; `true` when Choose… was clicked.
fn file_field(ui: &mut egui::Ui, t: &Tokens, doc: &CompareDoc, side: Which) -> bool {
    let file = doc.file(side);
    let mut clicked = false;
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, t.line))
        .corner_radius(theme::ROUNDING)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            // Right side first (Choose…, size or progress), so the name gets only the
            // width that is left and truncates instead of running under them.
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    clicked = kit::small_button(ui, None, CHOOSE_FILE)
                        .on_hover_text(format!("Choose file {side:?}"))
                        .clicked();
                    if let Some(f) = file {
                        match &f.state {
                            FileState::Ready { source, index, .. } => {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} · {} rows",
                                        format_bytes(source.file_len()),
                                        format_count(index.row_count())
                                    ))
                                    .color(t.muted),
                                );
                            }
                            FileState::Opening | FileState::Indexing { .. } => {
                                let pct = f.progress().map_or(0.0, |(p, _)| p * 100.0);
                                ui.label(
                                    egui::RichText::new(format!("counting rows… {pct:.0} %"))
                                        .color(t.muted),
                                );
                                ui.spinner();
                            }
                            FileState::Failed { .. } => {
                                ui.label(egui::RichText::new("can't be read").color(t.error));
                            }
                            FileState::Cancelled => {
                                ui.label(egui::RichText::new("cancelled").color(t.muted));
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        kit::icon(ui, kit::Icon::File, t.muted);
                        match file {
                            Some(f) => {
                                ui.add(egui::Label::new(&f.name).truncate())
                                    .on_hover_text(f.path.display().to_string());
                            }
                            None => {
                                ui.label(egui::RichText::new("No file chosen").color(t.muted));
                            }
                        }
                    });
                });
            });
        });
    if let Some(f) = file
        && let FileState::Failed { message } = &f.state
    {
        ui.label(egui::RichText::new(message).color(t.error));
    }
    clicked
}

/// Match rows by key columns (chips, Add column, the uniqueness line) or row number, and
/// the columns table.
fn matching(ui: &mut egui::Ui, t: &Tokens, doc: &mut CompareDoc) {
    section(ui, t, "Match rows by");
    let plan = doc.setup.plan();
    let s = &mut doc.setup;
    if choice::radio(
        ui,
        !s.by_row,
        BY_KEY,
        "Rows with the same key are compared.",
    )
    .clicked()
    {
        s.by_row = false;
    }
    if !s.by_row {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(choice::MARK_W);
            let mut remove = None;
            for (k, &f) in s.keys.iter().enumerate() {
                let name = s.names_a.get(f).cloned().unwrap_or_default();
                if ui
                    .button(format!("{name}  ×"))
                    .on_hover_text(format!("Remove {name} from the key"))
                    .clicked()
                {
                    remove = Some(k);
                }
            }
            if let Some(k) = remove {
                s.keys.remove(k);
            }
            ui.menu_button(format!("+ {ADD_KEY}"), |ui| {
                for p in &plan.pairs {
                    if s.keys.contains(&p.a) {
                        continue;
                    }
                    let name = s.names_a.get(p.a).cloned().unwrap_or_default();
                    if ui.button(name).clicked() {
                        s.keys.push(p.a);
                        ui.close();
                    }
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.add_space(choice::MARK_W);
            key_line(ui, t, doc);
        });
        ui.add_space(4.0);
    }
    let s = &mut doc.setup;
    if choice::radio(ui, s.by_row, BY_ROW, "Row 1 with row 1, row 2 with row 2.").clicked() {
        s.by_row = true;
    }
    section(ui, t, "Columns");
    columns_table(ui, t, doc);
}

/// What the key check found, in one line.
fn key_line(ui: &mut egui::Ui, t: &Tokens, doc: &CompareDoc) {
    match doc.key.as_ref().map(|(_, k)| k) {
        Some(KeyState::Running(w)) => {
            ui.spinner();
            ui.label(
                egui::RichText::new(format!("Checking the key… {:.0} %", w.fraction() * 100.0))
                    .color(t.muted),
            );
        }
        Some(KeyState::Done(c)) => {
            let (a, b) = (c.duplicates_a.len(), c.duplicates_b.len());
            let values = |n: usize| {
                let (word, verb) = if n == 1 {
                    ("value", "appears")
                } else {
                    ("values", "appear")
                };
                format!("{} {word} {verb}", format_count(n as u64))
            };
            let text = match (a, b) {
                (0, 0) => "The key is unique in A and in B.".to_owned(),
                (0, n) => format!("Unique in A. In B, {} more than once.", values(n)),
                (n, 0) => format!("Unique in B. In A, {} more than once.", values(n)),
                (n, m) => format!(
                    "{} more than once in A, {} in B.",
                    values(n),
                    format_count(m as u64)
                ),
            };
            let color = if a + b == 0 { t.added } else { t.warn };
            ui.label(egui::RichText::new(text).color(color).size(12.0));
        }
        Some(KeyState::Failed(m)) => {
            ui.label(egui::RichText::new(m).color(t.error));
        }
        None => {}
    }
}

/// A, = or →, B, and whether the column is compared.
fn columns_table(ui: &mut egui::Ui, t: &Tokens, doc: &mut CompareDoc) {
    let plan = doc.setup.plan();
    let s = &mut doc.setup;
    let mut rename: Option<(usize, String)> = None;
    egui::Grid::new(("compare-columns", doc.id))
        .striped(true)
        .num_columns(4)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            for (k, h) in ["A", "", "B", "Compare"].into_iter().enumerate() {
                let text = crate::fonts::bold(h).size(11.5).color(t.muted);
                if k == 0 {
                    inset(ui, |ui| ui.label(text));
                } else {
                    ui.label(text);
                }
            }
            ui.end_row();
            for (f, name) in s.names_a.iter().enumerate() {
                let partner = plan.pairs.iter().find(|p| p.a == f).map(|p| p.b);
                let renamed = s.renames.iter().any(|r| &r.a == name);
                inset(ui, |ui| ui.label(name));
                let mark = if renamed {
                    "→"
                } else if partner.is_some() {
                    "="
                } else {
                    ""
                };
                ui.label(egui::RichText::new(mark).monospace().color(t.muted));
                let b_name = partner.and_then(|b| s.names_b.get(b)).cloned();
                if s.ignore_order {
                    let shown = b_name.clone().unwrap_or_else(|| "—".to_owned());
                    egui::ComboBox::from_id_salt(("compare-map", f))
                        .icon(kit::combo_icon)
                        .selected_text(shown)
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            for b in &s.names_b {
                                if ui.selectable_label(b_name.as_ref() == Some(b), b).clicked() {
                                    rename = Some((f, b.clone()));
                                }
                            }
                        })
                        .response
                        .on_hover_text(format!("The column of B compared with {name}"));
                } else {
                    ui.label(b_name.unwrap_or_else(|| "—".to_owned()));
                }
                ui.horizontal(|ui| {
                    if s.keys.contains(&f) && !s.by_row {
                        kit::tag(ui, t, "key");
                    } else if partner.is_some() {
                        let mut on = !s.ignored.contains(&f);
                        if kit::check(ui, &mut on, &format!("Compare {name}")).changed() {
                            if on {
                                s.ignored.retain(|&x| x != f);
                            } else {
                                s.ignored.push(f);
                            }
                        }
                        let note = match (on, renamed) {
                            (false, _) => "ignored",
                            (true, true) => "renamed",
                            _ => "",
                        };
                        ui.label(egui::RichText::new(note).color(t.muted));
                    } else {
                        ui.label(egui::RichText::new("only in A").color(t.muted));
                    }
                    // Room before the stripe's right edge.
                    ui.add_space(ROW_INSET);
                });
                ui.end_row();
            }
            for &b in &plan.only_b {
                inset(ui, |ui| ui.label(egui::RichText::new("—").color(t.muted)));
                ui.label("");
                ui.label(s.names_b.get(b).cloned().unwrap_or_default());
                ui.label(egui::RichText::new("only in B").color(t.muted));
                ui.end_row();
            }
        });
    if let Some((f, b)) = rename {
        s.set_rename(f, Some(&b));
    }
}

/// Space between a striped row's left edge and its first cell.
const ROW_INSET: f32 = 8.0;

/// A cell that starts [`ROW_INSET`] in from the row's left edge.
fn inset(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> egui::Response) {
    ui.horizontal(|ui| {
        ui.add_space(ROW_INSET);
        add(ui);
    });
}

/// The reason it can't run yet, the last error, Compare (or progress with Stop), Show results.
fn footer(ui: &mut egui::Ui, t: &Tokens, doc: &mut CompareDoc) {
    let reason = match (doc.ready(), doc.setup.options()) {
        (None, _) => Some("Waiting for both files.".to_owned()),
        (_, Err(e)) => Some(e),
        _ => None,
    };
    let mut start = false;
    let mut stop = false;
    let mut results = false;
    let mut save = false;
    ui.horizontal(|ui| {
        if let Some(e) = &doc.error {
            ui.label(egui::RichText::new(e).color(t.error));
        } else if let Some(r) = &reason {
            ui.label(egui::RichText::new(r).color(t.muted));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some((fraction, elapsed)) = doc.running() {
                stop = ui.button(STOP_COMPARE).clicked();
                ui.label(
                    egui::RichText::new(format!("{:.1} s", elapsed.as_secs_f64())).color(t.muted),
                );
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .desired_width(220.0)
                        .show_percentage(),
                );
                ui.label("Comparing…");
            } else {
                ui.add_enabled_ui(reason.is_none(), |ui| {
                    start = kit::primary(ui, Some(kit::Icon::Compare), COMPARE_BUTTON).clicked();
                });
                if doc.done.is_some() {
                    results = ui.button(SHOW_RESULTS).clicked();
                }
                if doc.ready().is_some()
                    && kit::button(ui, None, super::SAVE_PROFILE, None, false)
                        .on_hover_text("Keep these choices to run again on new files")
                        .clicked()
                {
                    save = true;
                }
            }
        });
    });
    if start {
        doc.start();
    }
    if stop {
        doc.stop();
    }
    if results {
        doc.show_results = true;
    }
    if save {
        super::dialogs::open_save(doc);
    }
}
