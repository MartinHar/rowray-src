//! The column profile on the Health page: per column its type, empty cells (click to show
//! those rows), unique and duplicated values ("≈" when estimated), smallest and largest
//! value as stored. Only the rows on screen are drawn (files can have thousands of columns).

use eframe::egui::{self, Align, Layout, Sense, vec2};
use rowray_core::check::{ColumnProfile, DistinctCount, FileCheck};
use rowray_core::{ColumnKind, NumberFormat};

use crate::grid::cell::grid_text;
use crate::grid::{Columns, GridState, Page};
use crate::theme::Tokens;
use crate::ui::format_count;

/// Height of a row of the table.
const ROW_H: f32 = 24.0;
/// Height of a row in Native Calm.
const CALM_ROW_H: f32 = 31.0;
/// Characters of a smallest or largest value shown in the table (all of it in the tooltip,
/// up to [`TIP_CHARS`]).
const VALUE_CHARS: usize = 40;
const TIP_CHARS: usize = 2000;
/// Share of the width of each column of the table.
const WIDTHS: [f32; 7] = [0.19, 0.17, 0.09, 0.11, 0.11, 0.165, 0.165];
/// Headings of the table.
const HEADINGS: [&str; 7] = [
    "Column",
    "Type",
    "Empty",
    "Unique",
    "Duplicated",
    "Min",
    "Max",
];

/// Accessible name of the link on a column's empty count.
pub fn empty_link_label(column: &str) -> String {
    format!("Rows where {column} is empty")
}

/// A count, or "≈ 4 980 000" (three significant digits) when estimated.
pub fn distinct_text(n: u64, exact: bool) -> String {
    if exact {
        return format_count(n);
    }
    let digits = n.checked_ilog10().unwrap_or(0);
    let unit = 10u64.pow(digits.saturating_sub(2));
    let rounded = (n + unit / 2) / unit * unit;
    format!("≈ {}", format_count(rounded))
}

/// The type in words: "number · dot decimal", "ID", "date".
pub fn type_text(p: &ColumnProfile) -> String {
    let format = match p.format {
        NumberFormat::Dot => "dot decimal",
        NumberFormat::Comma => "comma decimal",
    };
    match p.kind {
        ColumnKind::Id => "ID".to_owned(),
        ColumnKind::Integer => "number · whole".to_owned(),
        ColumnKind::Decimal => format!("number · {format}"),
        ColumnKind::Date => "date".to_owned(),
        ColumnKind::Time => "time".to_owned(),
        ColumnKind::Text => "text".to_owned(),
        ColumnKind::Empty => "empty".to_owned(),
    }
}

/// What the type's tooltip says: what most cells hold, the others, missing fields.
fn type_hint(p: &ColumnProfile) -> String {
    let mut s = format!("Most values: {}.", p.kind.describe());
    if p.not_kind > 0 {
        s += &format!(
            " {} {} not.",
            format_count(p.not_kind),
            if p.not_kind == 1 {
                "value is"
            } else {
                "values are"
            }
        );
    }
    if p.missing > 0 {
        s += &format!(
            " {} broken {} lack this field.",
            format_count(p.missing),
            if p.missing == 1 { "row" } else { "rows" }
        );
    }
    s
}

/// The value as stored, as the grid draws it (marks for line breaks, tabs, control
/// characters and bytes that aren't UTF-8), cut to `chars` characters.
fn value_text(v: &[u8], chars: usize) -> String {
    let c = grid_text(v, chars);
    if c.cut {
        format!("{}…", c.text)
    } else {
        c.text
    }
}

/// The table, filling the rest of `ui`.
pub(super) fn table(
    ui: &mut egui::Ui,
    t: &Tokens,
    grid: &mut GridState,
    c: &FileCheck,
    columns: &Columns,
    file_id: u64,
) {
    let width = ui.available_width();
    let widths: Vec<f32> = WIDTHS.iter().map(|w| w * width).collect();
    // Native Calm (mockup): a grey header row, taller rows with lines between them.
    let calm = crate::theme::layout(ui.ctx()) == crate::settings::LayoutChoice::NativeCalm;
    let row_h = if calm { CALM_ROW_H } else { ROW_H };
    if calm {
        let cells: Vec<(f32, &str, bool)> = HEADINGS
            .iter()
            .enumerate()
            .map(|(k, h)| (widths[k], *h, (2..=4).contains(&k)))
            .collect();
        super::health_calm::header_row(ui, t, &cells);
    } else {
        heading_row(ui, &widths);
    }
    let mut empty_of = None;
    egui::ScrollArea::vertical()
        .id_salt(("health-columns", file_id))
        .auto_shrink([false, false])
        .show_rows(ui, row_h, c.columns.len(), |ui, range| {
            for p in &c.columns[range] {
                let r = ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.set_height(row_h);
                    if column_row(ui, t, p, columns, &widths, row_h, calm) {
                        empty_of = Some(p.column);
                    }
                });
                if calm {
                    let rect = r.response.rect;
                    ui.painter().hline(
                        ui.max_rect().x_range(),
                        rect.bottom() - 0.5,
                        (1.0, t.gline),
                    );
                }
            }
        });
    if let Some(column) = empty_of {
        grid.view.filter_empty(column);
        grid.page = Page::Data;
    }
}

/// Split Desk's headings: grey words.
fn heading_row(ui: &mut egui::Ui, widths: &[f32]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (k, h) in HEADINGS.iter().enumerate() {
            let right = (2..=4).contains(&k);
            cell(ui, widths[k], ROW_H, false, right, |ui| {
                ui.weak(*h);
            });
        }
    });
}

/// One column's row; `true` when its empty count was clicked.
fn column_row(
    ui: &mut egui::Ui,
    t: &Tokens,
    p: &ColumnProfile,
    columns: &Columns,
    w: &[f32],
    h: f32,
    calm: bool,
) -> bool {
    let name = columns.name(p.column).to_owned();
    cell(ui, w[0], h, calm, false, |ui| {
        ui.add(egui::Label::new(&name).truncate());
    });
    cell(ui, w[1], h, calm, false, |ui| {
        crate::ui::kit::tag(ui, t, &type_text(p)).on_hover_text(type_hint(p));
    });
    let mut clicked = false;
    cell(ui, w[2], h, calm, true, |ui| {
        if p.empty == 0 {
            ui.label("0");
        } else {
            clicked = link(ui, t, &format_count(p.empty), &empty_link_label(&name))
                .on_hover_text(format!("Show the rows where {name} is empty"))
                .clicked();
        }
    });
    let DistinctCount { count, exact } = p.unique;
    let estimated = "Estimated: past this many different values, Rowray counts them in fixed memory (about 1 % off).";
    for (k, n) in [(3, count), (4, p.duplicated())] {
        cell(ui, w[k], h, calm, true, |ui| {
            let r = ui.label(distinct_text(n, exact));
            if !exact {
                r.on_hover_text(estimated);
            }
        });
    }
    for (k, v) in [(5, &p.min), (6, &p.max)] {
        cell(ui, w[k], h, calm, false, |ui| match v {
            Some(v) => {
                let text = egui::RichText::new(value_text(v, VALUE_CHARS)).monospace();
                ui.add(egui::Label::new(text).truncate())
                    .on_hover_text(value_text(v, TIP_CHARS));
            }
            None => {
                ui.weak("—");
            }
        });
    }
    clicked
}

/// A cell of width `w` and height `h`, contents left or right aligned (Native Calm pads
/// both sides by 10, as the header row).
fn cell(
    ui: &mut egui::Ui,
    w: f32,
    h: f32,
    calm: bool,
    right: bool,
    add: impl FnOnce(&mut egui::Ui),
) {
    let layout = if right {
        Layout::right_to_left(Align::Center)
    } else {
        Layout::left_to_right(Align::Center)
    };
    ui.allocate_ui_with_layout(vec2(w, h), layout, |ui| {
        ui.set_width(w);
        ui.add_space(match (calm, right) {
            (true, _) => 10.0,
            (false, true) => 14.0,
            (false, false) => 0.0,
        });
        add(ui);
    });
}

/// Accent text that acts as a button, named `label` for screen readers.
fn link(ui: &mut egui::Ui, t: &Tokens, text: &str, label: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        egui::TextStyle::Body.resolve(ui.style()),
        t.accent,
    );
    let (rect, r) = ui.allocate_exact_size(galley.size(), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, label));
    if r.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().hline(
            rect.x_range(),
            rect.bottom(),
            egui::Stroke::new(1.0, t.accent),
        );
    }
    ui.painter().galley(rect.min, galley, t.accent);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimates_show_three_digits() {
        let f = format_count;
        assert_eq!(
            distinct_text(5_064_926, false),
            format!("≈ {}", f(5_060_000))
        );
        assert_eq!(
            distinct_text(5_065_000, false),
            format!("≈ {}", f(5_070_000))
        );
        assert_eq!(distinct_text(999, false), "≈ 999");
        assert_eq!(distinct_text(5_064_926, true), f(5_064_926));
        assert_eq!(distinct_text(0, false), "≈ 0");
    }

    #[test]
    fn values_are_cut_by_characters() {
        assert_eq!(value_text("Zoë Tanaka".as_bytes(), 3), "Zoë…");
        assert_eq!(value_text(b"abc", 3), "abc");
        assert_eq!(value_text(b"a\xFFb", 9), "a□b");
    }
}
