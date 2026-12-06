//! The cell detail pane: the selected cell's full value, exactly as stored (selectable, line
//! breaks kept), with its column, row and what is easy to miss in a grid: spaces at the
//! ends, line breaks, length.

use eframe::egui;

use super::View;
use crate::grid::cell::{detail_text, facts};
use crate::grid::{GridState, broken_row, row_is_cut};
use crate::theme;
use crate::ui::format_count;

/// Shown when no cell is selected.
pub const DETAIL_EMPTY: &str = "Click a cell to see its full value.";
/// Bytes of a value shown in the pane at most.
pub const DETAIL_MAX_BYTES: usize = 256 << 10;

pub(super) fn show(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    let t = theme::tokens(ui);
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.label(
        crate::fonts::bold(super::DETAILS_LABEL)
            .size(14.0)
            .color(t.text),
    );
    ui.add_space(6.0);
    let Some((row, pos)) = grid.cursor else {
        ui.weak(DETAIL_EMPTY);
        return;
    };
    let Some(&id) = grid.layout.visible().get(pos) else {
        ui.weak(DETAIL_EMPTY);
        return;
    };
    let name = grid
        .columns()
        .map(|c| c.name(id).to_owned())
        .unwrap_or_default();
    ui.label(crate::fonts::bold(&name).color(t.text));
    // The cursor is on a grid row; the file's row number is shown.
    let file_row = grid.file_row(row);
    let mut place = format!(
        "Row {}, column {}",
        format_count(file_row.saturating_add(1)),
        id + 1
    );
    if let Some(b) = broken_row(view.index, file_row) {
        place.push_str(&format!(" · line {}", format_count(b.line)));
    }
    ui.weak(place);
    if let Some(b) = broken_row(view.index, file_row) {
        ui.label(
            egui::RichText::new(format!(
                "Broken row: {} ({} fields, expected {})",
                b.kind.describe(),
                b.fields,
                view.index.expected_fields()
            ))
            .color(t.warn),
        );
    }
    ui.add_space(6.0);
    let Some(value) = grid.cell_bytes(view.source, view.index, row, id) else {
        if row_is_cut(view.index, file_row) {
            ui.weak("This row is too long to read here; this field lies past the part shown.");
        } else {
            ui.weak("This row has no field in this column.");
        }
        return;
    };
    let f = facts(&value);
    let mut lines = vec![if f.bytes == 0 {
        "Empty".to_owned()
    } else if f.chars == f.bytes {
        format!("{} characters", format_count(f.chars as u64))
    } else {
        format!(
            "{} characters, {} bytes",
            format_count(f.chars as u64),
            format_count(f.bytes as u64)
        )
    }];
    if f.leading_spaces > 0 {
        lines.push(format!("{} space(s) at the start", f.leading_spaces));
    }
    if f.trailing_spaces > 0 {
        lines.push(format!("{} space(s) at the end", f.trailing_spaces));
    }
    if f.line_breaks > 0 {
        lines.push(format!("{} line break(s)", f.line_breaks));
    }
    if f.invalid_bytes > 0 {
        lines.push(format!(
            "{} byte(s) that aren't valid UTF-8",
            f.invalid_bytes
        ));
    }
    for l in &lines {
        let warn = l.contains("space") || l.contains("UTF-8");
        if warn {
            ui.label(egui::RichText::new(l).color(t.warn));
        } else {
            ui.weak(l);
        }
    }
    let (text, cut) = detail_text(&value, DETAIL_MAX_BYTES);
    if cut {
        ui.label(
            egui::RichText::new(format!(
                "Only the first {} of this value are shown here.",
                crate::ui::format_bytes(DETAIL_MAX_BYTES as u64)
            ))
            .color(t.warn),
        );
    } else if row_is_cut(view.index, row) {
        ui.label(
            egui::RichText::new(
                "This row is very long: only its first part is read here, so this value may be cut.",
            )
            .color(t.warn),
        );
    }
    ui.add_space(8.0);
    egui::Frame::new()
        .fill(t.bg)
        .stroke(egui::Stroke::new(1.0, t.line))
        .corner_radius(theme::ROUNDING)
        .show(ui, |ui| {
            egui::ScrollArea::both()
                .id_salt(("detail-value", view.file_id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut shown: &str = &text;
                    ui.add(
                        egui::TextEdit::multiline(&mut shown)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY)
                            .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 8))),
                    );
                });
        });
}
