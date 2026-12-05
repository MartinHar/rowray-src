//! The setup screen's right column: the options (tolerance, numbers by value, case,
//! spaces, column order) and the warnings found before the run.

use eframe::egui::{self, Sense};

use super::setup::section;
use crate::compare::{CompareDoc, KeyState};
use crate::theme::{self, Tokens};
use crate::ui::{format_count, kit};

pub const TOLERANCE: &str = "Numeric tolerance";
pub const NUMBERS_BY_VALUE: &str = "Compare numbers by value";
pub const IGNORE_CASE: &str = "Ignore letter case";
pub const IGNORE_SPACES: &str = "Ignore spaces around values";
pub const IGNORE_ORDER: &str = "Ignore column order";
/// Heading of the warnings.
pub const BEFORE_YOU_START: &str = "Before you start";

/// An accent checkbox with its label (clicking the label toggles it too).
fn option(ui: &mut egui::Ui, t: &Tokens, on: &mut bool, label: &str, note: &str) {
    ui.horizontal(|ui| {
        kit::check(ui, on, label);
        if ui
            .add(egui::Label::new(label).sense(Sense::click()))
            .clicked()
        {
            *on = !*on;
        }
    });
    if !note.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.label(egui::RichText::new(note).color(t.muted).size(12.0));
        });
    }
}

pub(super) fn options(ui: &mut egui::Ui, t: &Tokens, doc: &mut CompareDoc) {
    section(ui, t, "Options");
    let s = &mut doc.setup;
    ui.horizontal(|ui| {
        kit::check(ui, &mut s.tolerance_on, TOLERANCE);
        if ui
            .add(egui::Label::new(TOLERANCE).sense(Sense::click()))
            .clicked()
        {
            s.tolerance_on = !s.tolerance_on;
        }
        ui.add_enabled(
            s.tolerance_on,
            egui::TextEdit::singleline(&mut s.tolerance).desired_width(64.0),
        )
        .on_hover_text("The largest difference that still counts as the same");
        ui.add_enabled_ui(s.tolerance_on, |ui| {
            ui.radio_value(&mut s.tolerance_percent, false, "absolute");
            ui.radio_value(&mut s.tolerance_percent, true, "%");
        });
    });
    let note = match s.tolerance() {
        Err(e) => e,
        Ok(_) if s.tolerance_percent => {
            "Relative to the value in A: with 1 %, 200 and 202 count as the same.".to_owned()
        }
        Ok(_) => format!(
            "1.000 and 1.000 + {} count as the same.",
            s.tolerance.trim()
        ),
    };
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        let color = if s.tolerance().is_err() {
            t.error
        } else {
            t.muted
        };
        ui.label(egui::RichText::new(note).color(color).size(12.0));
    });
    option(
        ui,
        t,
        &mut s.numbers,
        NUMBERS_BY_VALUE,
        "1.50 and 1.5 count as the same; IDs like 007 stay text.",
    );
    option(ui, t, &mut s.ignore_case, IGNORE_CASE, "");
    option(ui, t, &mut s.trim, IGNORE_SPACES, "");
    option(
        ui,
        t,
        &mut s.ignore_order,
        IGNORE_ORDER,
        "Columns are matched by name. Off: by position.",
    );
}

/// Warnings found before the run: duplicate and empty keys, columns in one file, broken rows.
pub(super) fn warnings(ui: &mut egui::Ui, t: &Tokens, doc: &CompareDoc) {
    section(ui, t, BEFORE_YOU_START);
    let mut lines: Vec<String> = Vec::new();
    if let Some(p) = &doc.profile {
        for m in &p.missing {
            lines.push(format!("Profile “{}”: {m}", p.profile.name));
        }
    }
    let plan = doc.setup.plan();
    if let (Some(KeyState::Done(c)), Some((a, b))) = (doc.key.as_ref().map(|(_, k)| k), doc.ready())
    {
        let fields_a: Vec<usize> = doc.setup.keys.clone();
        let fields_b: Vec<usize> = doc
            .setup
            .keys
            .iter()
            .filter_map(|&f| plan.pairs.iter().find(|p| p.a == f).map(|p| p.b))
            .collect();
        for (name, dups, side, fields, extra) in [
            ("A", &c.duplicates_a, a, &fields_a, "removed"),
            ("B", &c.duplicates_b, b, &fields_b, "added"),
        ] {
            if dups.is_empty() {
                continue;
            }
            let examples: Vec<String> = dups
                .iter()
                .take(3)
                .map(|d| super::key_text(side.source, side.index, u64::from(d.first_row), fields))
                .collect();
            let more = if dups.len() > 3 { ", …" } else { "" };
            lines.push(format!(
                "{name} has {} ({}{more}). Their rows are paired in order; extra rows count as {extra}.",
                count(dups.len(), "duplicate key", "duplicate keys"),
                examples.join("; ")
            ));
        }
        for (name, empty) in [("A", &c.empty_a), ("B", &c.empty_b)] {
            if !empty.is_empty() {
                let have = if empty.len() == 1 { "has" } else { "have" };
                lines.push(format!(
                    "{} in {name} {have} an empty key (first: row {}). They are counted and listed, not compared.",
                    count(empty.len(), "row", "rows"),
                    format_count(u64::from(empty[0]) + 1)
                ));
            }
        }
    }
    let s = &doc.setup;
    for (name, only, names) in [
        ("A", &plan.only_a, &s.names_a),
        ("B", &plan.only_b, &s.names_b),
    ] {
        if !only.is_empty() {
            let list: Vec<&str> = only
                .iter()
                .take(5)
                .filter_map(|&f| names.get(f).map(String::as_str))
                .collect();
            let more = if only.len() > 5 { ", …" } else { "" };
            let are = if only.len() == 1 { "is" } else { "are" };
            lines.push(format!(
                "{} {are} only in {name} ({}{more}). {} not compared.",
                count(only.len(), "column", "columns"),
                list.join(", "),
                if only.len() == 1 { "It is" } else { "They are" }
            ));
        }
    }
    if let Some((a, b)) = doc.ready() {
        for (name, side) in [("A", a), ("B", b)] {
            let broken = side.index.broken().len();
            if broken > 0 {
                lines.push(format!(
                    "{name} has {} (wrong number of fields), compared as read.",
                    count(broken, "broken row", "broken rows")
                ));
            }
        }
    }
    if lines.is_empty() {
        let text = if matches!(doc.key, Some((_, KeyState::Running(_)))) {
            "Checking the key…"
        } else {
            "Nothing to warn about."
        };
        ui.label(egui::RichText::new(text).color(t.muted));
    }
    for line in lines {
        egui::Frame::new()
            .fill(t.warn_bg)
            .corner_radius(theme::ROUNDING)
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.label(egui::RichText::new(line).color(t.warn));
            });
        ui.add_space(4.0);
    }
}

/// `n` and the word for it: `1 column`, `2 columns`.
fn count(n: usize, one: &str, many: &str) -> String {
    let word = if n == 1 { one } else { many };
    format!("{} {word}", format_count(n as u64))
}
