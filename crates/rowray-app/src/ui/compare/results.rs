//! The results (mockup "Compare results"): the headline, the counts with symbols, the
//! proportion bar, the warnings (with their details), the filter row and the table.

use eframe::egui::{self, Rect, Sense, pos2, vec2};
use rowray_core::compare::{Comparison, Status};

use super::{status_colors, status_label, table};
use crate::compare::{CompareDoc, Done, Show};
use crate::theme::{self, Tokens};
use crate::ui::{format_count, kit};

/// Back to the setup screen.
pub const CHANGE_SETUP: &str = "Change setup";
/// Show the warnings' details.
pub const SHOW_WARNINGS: &str = "Show them";
/// Filter pills.
pub const DIFFERENCES_ONLY: &str = "Differences only";
pub const ALL_ROWS: &str = "All rows";
/// The changed-columns menu.
pub const CHANGED_IN: &str = "Changed in";
/// Difference navigation.
pub const NEXT_DIFFERENCE: &str = "Next difference";
pub const PREVIOUS_DIFFERENCE: &str = "Previous difference";
/// The arrangement switch of the table (DECISIONS 025).
pub const SIDE_BY_SIDE: &str = "Side by side";
pub const ONE_TABLE: &str = "One table";
/// Smallest share of the proportion bar a non-empty group gets.
const MIN_SHARE: f32 = 0.01;
/// The Alt key's name on this system.
pub(super) const ALT: &str = if cfg!(target_os = "macos") {
    "Option"
} else {
    "Alt"
};
/// Details listed per warning.
const LISTED: usize = 20;

pub(super) fn draw(ui: &mut egui::Ui, doc: &mut CompareDoc) {
    let t = theme::tokens(ui);
    let mut back = false;
    let mut ask = Ask::default();
    let id = doc.id;
    if doc.report.running().is_some() || doc.report.note.is_some() {
        // The report's progress or how it went, at the bottom (as the grid's notes).
        egui::Panel::bottom(("report-note", id))
            .frame(
                egui::Frame::new()
                    .fill(t.panel)
                    .stroke(egui::Stroke::new(1.0, t.line))
                    .inner_margin(egui::Margin::symmetric(16, 6)),
            )
            .show(ui, |ui| super::dialogs::report_note(ui, &t, doc));
    }
    let mut side = doc
        .side_by_side
        .unwrap_or(theme::layout(ui.ctx()) == crate::settings::LayoutChoice::NativeCalm);
    let Some(done) = doc.done.as_mut() else {
        return;
    };
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 16,
            right: 16,
            top: 12,
            bottom: 8,
        })
        .show(ui, |ui| {
            (back, ask) = headline(ui, &t, done, &mut side);
            ui.add_space(8.0);
            counts(ui, &t, done);
            ui.add_space(6.0);
            bar(ui, &t, &done.comparison);
            if done.show_warnings {
                ui.add_space(6.0);
                warning_details(ui, &t, done);
            }
        });
    ui.painter()
        .hline(ui.max_rect().x_range(), ui.cursor().top(), (1.0, t.line));
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(16, 6))
        .show(ui, |ui| filters(ui, &t, done));
    ui.painter()
        .hline(ui.max_rect().x_range(), ui.cursor().top(), (1.0, t.line));
    table::draw(ui, &t, done, id, side);
    if doc.side_by_side.is_some()
        || side != (theme::layout(ui.ctx()) == crate::settings::LayoutChoice::NativeCalm)
    {
        doc.side_by_side = Some(side);
    }
    if back {
        doc.show_results = false;
    }
    if ask.report {
        doc.report.open = true;
    }
    if ask.profile {
        super::dialogs::open_save(doc);
    }
}

/// Buttons of the headline that open a dialog.
#[derive(Default)]
struct Ask {
    report: bool,
    profile: bool,
}

/// `N differences`, what was compared, Change setup, Save as profile and Report…;
/// `true` when Change setup was clicked.
fn headline(ui: &mut egui::Ui, t: &Tokens, done: &Done, side: &mut bool) -> (bool, Ask) {
    let mut ask = Ask::default();
    let c = &done.comparison.counts;
    let diffs = c.changed + c.added + c.removed;
    let rows = c.changed + c.added + c.removed + c.unchanged;
    let mut back = false;
    let row = egui::Id::unique(("compare-headline", ui.scope_id()));
    let mut state = (&mut back, &mut ask, side);
    let left = |ui: &mut egui::Ui, _: &mut (&mut bool, &mut Ask, &mut bool)| {
        let word = if diffs == 1 {
            "difference"
        } else {
            "differences"
        };
        ui.label(crate::fonts::bold(format!("{} {word}", format_count(diffs))).size(19.0));
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(format!(
                "in {} rows · {} · compared in {:.1} s",
                format_count(rows),
                done.setup.summary(),
                done.took.as_secs_f64()
            ))
            .color(t.muted),
        );
    };
    let right = |ui: &mut egui::Ui, (back, ask, side): &mut (&mut bool, &mut Ask, &mut bool)| {
        ask.report = kit::primary(ui, Some(kit::Icon::Export), super::REPORT_BUTTON)
            .on_hover_text("Save an HTML report or a CSV of the differences")
            .clicked();
        ask.profile = kit::button(ui, None, super::SAVE_PROFILE, None, false)
            .on_hover_text("Keep these choices to run again on new files")
            .clicked();
        **back = kit::button(ui, None, CHANGE_SETUP, None, false)
            .on_hover_text("Back to the setup: files, key, columns and options")
            .clicked();
        ui.add_space(8.0);
        let items = [
            kit::Segment {
                label: SIDE_BY_SIDE,
                on: **side,
                tip: "A's values at the left, B's at the right, rows aligned",
                count: None,
                enabled: true,
            },
            kit::Segment {
                label: ONE_TABLE,
                on: !**side,
                tip: "One table: a changed cell shows the old value struck through, then the new one",
                count: None,
                enabled: true,
            },
        ];
        if let Some(k) = kit::segments(ui, &items) {
            **side = k == 0;
        }
    };
    kit::split_row(ui, row, &mut state, left, right);
    (back, ask)
}

/// The four counts and the warnings line.
fn counts(ui: &mut egui::Ui, t: &Tokens, done: &mut Done) {
    let c = done.comparison.counts;
    let warnings = warning_summary(&done.comparison, done);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        for (s, n) in [
            (Status::Changed, c.changed),
            (Status::Added, c.added),
            (Status::Removed, c.removed),
            (Status::Unchanged, c.unchanged),
        ] {
            let (ink, _) = status_colors(t, s);
            let ink = if s == Status::Unchanged { t.text } else { ink };
            ui.label(
                egui::RichText::new(format!("{} {}", status_label(s), format_count(n)))
                    .color(ink)
                    .size(13.0),
            );
        }
        if !warnings.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let label = if done.show_warnings {
                    "Hide them"
                } else {
                    SHOW_WARNINGS
                };
                if kit::small_button(ui, None, label).clicked() {
                    done.show_warnings = !done.show_warnings;
                }
                egui::Frame::new()
                    .fill(t.warn_bg)
                    .corner_radius(theme::ROUNDING)
                    .inner_margin(egui::Margin::symmetric(9, 3))
                    .show(ui, |ui| {
                        // Cut to the room left, so it never covers the counts.
                        let text = warnings.join(" · ");
                        ui.add(
                            egui::Label::new(egui::RichText::new(&text).color(t.warn)).truncate(),
                        )
                        .on_hover_text(text);
                    });
            });
        }
    });
}

/// Short warnings for the counts line.
pub(super) fn warning_summary(c: &Comparison, done: &Done) -> Vec<String> {
    let mut w = Vec::new();
    let plural = |n: usize, one: &str, many: &str| {
        format!(
            "{} {}",
            format_count(n as u64),
            if n == 1 { one } else { many }
        )
    };
    for (name, d) in [("A", &c.duplicates_a), ("B", &c.duplicates_b)] {
        if !d.is_empty() {
            w.push(format!(
                "{} in {name}",
                plural(d.len(), "duplicate key", "duplicate keys")
            ));
        }
    }
    for (name, e) in [("A", &c.empty_keys_a), ("B", &c.empty_keys_b)] {
        if !e.is_empty() {
            w.push(format!(
                "{} in {name}",
                plural(e.len(), "empty key", "empty keys")
            ));
        }
    }
    for (name, n) in [("A", c.broken_a), ("B", c.broken_b)] {
        if n > 0 {
            w.push(format!(
                "{} in {name}",
                plural(n as usize, "broken row", "broken rows")
            ));
        }
    }
    let plan = &done.options.columns;
    let only = plan.only_a.len() + plan.only_b.len();
    if only > 0 {
        w.push(plural(
            only,
            "column in one file only",
            "columns in one file only",
        ));
    }
    w
}

/// The proportion bar: changed, added, removed, same.
fn bar(ui: &mut egui::Ui, t: &Tokens, c: &Comparison) {
    let k = c.counts;
    let parts = [
        (k.changed, t.changed),
        (k.added, t.added),
        (k.removed, t.removed),
        (k.unchanged, t.hover),
    ];
    let total = parts.iter().map(|p| p.0).sum::<u64>().max(1) as f32;
    let mut shares: Vec<f32> = parts.iter().map(|p| p.0 as f32 / total).collect();
    let mut enlarged = false;
    for (s, p) in shares.iter_mut().zip(&parts) {
        if p.0 > 0 && *s < MIN_SHARE {
            *s = MIN_SHARE;
            enlarged = true;
        }
    }
    let sum: f32 = shares.iter().sum();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
    let mut x = rect.left();
    for (s, p) in shares.iter().zip(&parts) {
        let w = rect.width() * s / sum;
        if w > 0.0 {
            let r = Rect::from_min_max(pos2(x, rect.top()), pos2(x + w, rect.bottom()));
            ui.painter().rect_filled(r, 2.0, p.1);
        }
        x += w;
    }
    if enlarged {
        ui.label(
            egui::RichText::new(
                "Bar not to scale below 1 %: small groups are shown at a minimum width so they stay visible.",
            )
            .color(t.muted)
            .size(11.5),
        );
    }
}

/// The warnings in full: duplicate keys with their values and rows, empty keys, broken
/// rows, columns in one file only.
pub(super) fn warning_details(ui: &mut egui::Ui, t: &Tokens, done: &Done) {
    let c = &done.comparison;
    let plan = &done.options.columns;
    let key_fields = |side_b: bool| -> Vec<usize> {
        match &done.options.key {
            rowray_core::compare::CompareKey::Columns(k) => k
                .iter()
                .filter_map(|&p| plan.pairs.get(p).map(|p| if side_b { p.b } else { p.a }))
                .collect(),
            rowray_core::compare::CompareKey::RowNumber => Vec::new(),
        }
    };
    egui::Frame::new()
        .fill(t.panel)
        .corner_radius(theme::ROUNDING)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                for (name, dups, file, side_b) in [
                    ("A", &c.duplicates_a, &done.a, false),
                    ("B", &c.duplicates_b, &done.b, true),
                ] {
                    if dups.is_empty() {
                        continue;
                    }
                    ui.label(crate::fonts::bold(format!("Duplicate keys in {name}")));
                    let fields = key_fields(side_b);
                    for d in dups.iter().take(LISTED) {
                        let key = super::key_text(crate::compare::side(file).rows(), u64::from(d.first_row), &fields);
                        ui.label(format!(
                            "{key}: {} rows, first at row {}",
                            d.count,
                            format_count(u64::from(d.first_row) + 1)
                        ));
                    }
                    more(ui, t, dups.len());
                }
                for (name, empty) in [("A", &c.empty_keys_a), ("B", &c.empty_keys_b)] {
                    if empty.is_empty() {
                        continue;
                    }
                    ui.label(crate::fonts::bold(format!("Rows with an empty key in {name} (not compared)")));
                    let rows: Vec<String> = empty
                        .iter()
                        .take(LISTED)
                        .map(|&r| format_count(u64::from(r) + 1))
                        .collect();
                    ui.label(format!("Rows {}", rows.join(", ")));
                    more(ui, t, empty.len());
                }
                if c.broken_a + c.broken_b > 0 {
                    ui.label(crate::fonts::bold("Broken rows"));
                    ui.label(format!(
                        "A: {}, B: {}. They are compared as read; a missing field differs from any value. Open the file to see them.",
                        format_count(c.broken_a),
                        format_count(c.broken_b)
                    ));
                }
                for (name, only, names) in [
                    ("A", &plan.only_a, &done.setup.names_a),
                    ("B", &plan.only_b, &done.setup.names_b),
                ] {
                    if !only.is_empty() {
                        ui.label(crate::fonts::bold(format!("Columns only in {name} (not compared)")));
                        let list: Vec<&str> =
                            only.iter().filter_map(|&f| names.get(f).map(String::as_str)).collect();
                        ui.label(list.join(", "));
                    }
                }
            });
        });
}

fn more(ui: &mut egui::Ui, t: &Tokens, n: usize) {
    if n > LISTED {
        ui.label(
            egui::RichText::new(format!("and {} more", format_count((n - LISTED) as u64)))
                .color(t.muted),
        );
    }
}

/// Differences only, All rows, each status, Changed in…, previous / next difference.
fn filters(ui: &mut egui::Ui, t: &Tokens, done: &mut Done) {
    let c = std::sync::Arc::clone(&done.comparison);
    let k = c.counts;
    let mut show = done.view.show;
    let mut columns = done.view.columns.clone();
    let mut go: Option<bool> = None;
    let shown = done.view.len();
    let row = egui::Id::unique(("compare-filters", ui.scope_id()));
    let mut state = (&mut show, &mut columns, &mut go, &*done);
    type State<'a> = (
        &'a mut Show,
        &'a mut Vec<usize>,
        &'a mut Option<bool>,
        &'a Done,
    );
    let left = |ui: &mut egui::Ui, (show, columns, _, done): &mut State<'_>| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let pills = [
            (Show::Differences, DIFFERENCES_ONLY.to_owned(), None),
            (Show::All, ALL_ROWS.to_owned(), None),
            (
                Show::Only(Status::Changed),
                status_label(Status::Changed).to_owned(),
                Some(k.changed),
            ),
            (
                Show::Only(Status::Added),
                status_label(Status::Added).to_owned(),
                Some(k.added),
            ),
            (
                Show::Only(Status::Removed),
                status_label(Status::Removed).to_owned(),
                Some(k.removed),
            ),
            (
                Show::Only(Status::Unchanged),
                status_label(Status::Unchanged).to_owned(),
                Some(k.unchanged),
            ),
        ];
        for (s, label, n) in pills {
            let n = n.map(|n| usize::try_from(n).unwrap_or(usize::MAX));
            if kit::button(ui, None, &label, n, **show == s).clicked() {
                **show = s;
            }
        }
        changed_in(ui, t, done, &c, columns);
    };
    let right = |ui: &mut egui::Ui, (_, _, go, _): &mut State<'_>| {
        ui.spacing_mut().item_spacing.x = 6.0;
        {
            if kit::button(ui, Some(kit::Icon::Down), NEXT_DIFFERENCE, None, false)
                .on_hover_text(format!("Next difference ({ALT}+Down or F7)"))
                .clicked()
            {
                **go = Some(true);
            }
            if kit::icon_button(ui, kit::Icon::Up, PREVIOUS_DIFFERENCE, true)
                .on_hover_text(format!("Previous difference ({ALT}+Up or Shift+F7)"))
                .clicked()
            {
                **go = Some(false);
            }
            ui.label(
                egui::RichText::new(format!("{} rows shown", format_count(shown))).color(t.muted),
            );
        }
    };
    kit::split_row(ui, row, &mut state, left, right);
    if show != done.view.show || columns != done.view.columns {
        done.view.set_filter(&c, show, columns);
    }
    if let Some(forward) = go
        && let Some(p) = done.view.next_difference(forward)
    {
        done.view.go_to(p);
    }
}

/// The "Changed in" menu: one check per compared column with its count of changed rows.
pub(super) fn changed_in(
    ui: &mut egui::Ui,
    t: &Tokens,
    done: &Done,
    c: &Comparison,
    columns: &mut Vec<usize>,
) {
    let label = if columns.is_empty() {
        format!("{CHANGED_IN}: any column")
    } else {
        let names: Vec<String> = columns.iter().map(|&k| pair_name(done, k)).collect();
        format!("{CHANGED_IN}: {}", names.join(", "))
    };
    ui.menu_button(label, |ui| {
        if ui.button("Any column").clicked() {
            columns.clear();
            ui.close();
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .max_height(360.0)
            .show(ui, |ui| {
                for (k, n) in c.changed_per_pair.iter().enumerate() {
                    if done.options.ignored.contains(&k) {
                        continue;
                    }
                    let mut on = columns.contains(&k);
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut on, pair_name(done, k)).changed() {
                            if on {
                                columns.push(k);
                                columns.sort_unstable();
                            } else {
                                columns.retain(|&x| x != k);
                            }
                        }
                        ui.label(egui::RichText::new(format_count(*n)).color(t.muted));
                    });
                }
            });
    });
}

/// The name of column pair `k`: A's name, with B's after an arrow when renamed.
pub(super) fn pair_name(done: &Done, k: usize) -> String {
    let Some(p) = done.options.columns.pairs.get(k) else {
        return String::new();
    };
    let a = done.setup.names_a.get(p.a).cloned().unwrap_or_default();
    match done.setup.names_b.get(p.b) {
        Some(b) if *b != a => format!("{a} / {b}"),
        _ => a,
    }
}
