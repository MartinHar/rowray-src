//! The results list under the grid: one line per matching cell (row, column, the text
//! around the match, the match in bold). Only the lines on screen are read from the file.
//! A click moves the grid to that cell.

use std::ops::Range;

use eframe::egui::{self, FontId, TextFormat, text::LayoutJob};
use rowray_core::{FieldParser, Matcher, Record};

use super::View;
use crate::grid::cell::grid_text;
use crate::grid::{Columns, GridState, MAX_ROW_BYTES};
use crate::theme;
use crate::ui::format_count;

/// Accessible name of the list.
pub const RESULTS_LIST: &str = "Search results";
/// Height of one line.
const LINE: f32 = 20.0;
/// Bytes shown before the match.
const BEFORE: usize = 40;

pub(super) fn panel(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    if !grid.search.list_open || grid.search.results().is_none() {
        return;
    }
    let Some(columns) = grid.columns().cloned() else {
        return;
    };
    let t = theme::tokens(ui);
    egui::Panel::bottom(egui::Id::unique(("search-results", view.file_id)))
        .resizable(true)
        .default_size(180.0)
        .size_range(80.0..=600.0)
        .frame(
            egui::Frame::new()
                .fill(t.panel)
                .inner_margin(egui::Margin::symmetric(8, 6)),
        )
        .show(ui, |ui| list(ui, grid, view, &columns, &t));
}

fn list(
    ui: &mut egui::Ui,
    grid: &mut GridState,
    view: &View<'_>,
    columns: &Columns,
    t: &theme::Tokens,
) {
    let Some(r) = grid.search.results() else {
        return;
    };
    let (n, current, matcher) = (r.hits.len(), r.current, r.matcher.clone());
    let title = super::search::count_text(r);
    ui.horizontal(|ui| {
        ui.strong(RESULTS_LIST);
        ui.weak(title);
        if crate::ui::kit::icon_button(ui, crate::ui::kit::Icon::Close, "Close the list", true)
            .on_hover_text("Close the list")
            .clicked()
        {
            grid.search.list_open = false;
        }
    });
    let follow = std::mem::take(&mut grid.search.list_follow);
    let mut area = egui::ScrollArea::vertical()
        .id_salt(("search-results-scroll", view.file_id))
        .auto_shrink([false, false]);
    if follow && let Some(i) = current {
        // Keep the current match in view, a few lines from the top.
        area = area.vertical_scroll_offset(
            (i.saturating_sub(3)) as f32 * (LINE + ui.spacing().item_spacing.y),
        );
    }
    let mut parser = FieldParser::new(view.source.dialect().delimiter);
    let mut record = Record::default();
    let mut clicked = None;
    area.show_rows(ui, LINE, n, |ui, range| {
        let Some(r) = grid.search.results() else {
            return;
        };
        for i in range {
            let Some(hit) = r.hits.get(i) else {
                break;
            };
            // Results are grid rows (positions in the sort and filter view).
            let file_row = grid.view.file_row(hit.row);
            let raw = view
                .index
                .row_range(file_row)
                .and_then(|x| view.source.bytes().get(x))
                .unwrap_or(&[]);
            parser.parse(&raw[..raw.len().min(MAX_ROW_BYTES)], &mut record);
            let field = record.get(hit.field).unwrap_or(&[]);
            let job = hit_line(
                t,
                file_row,
                columns.name(hit.field),
                hit.field,
                field,
                &matcher,
            );
            let resp = ui.add_sized(
                [ui.available_width(), LINE],
                // Grows at the right: the text starts at the left edge.
                egui::Button::selectable(current == Some(i), job)
                    .right_text("")
                    .wrap_mode(egui::TextWrapMode::Truncate),
            );
            if resp.clicked() {
                clicked = Some(i);
            }
        }
    });
    if let Some(i) = clicked
        && let Some(hit) = grid.search.select(i)
    {
        super::search::jump(grid, columns, hit, None);
    }
}

/// `Row 1 234  column  …text [match] text…` (this list and the search in all open files
/// window).
pub(crate) fn hit_line(
    t: &theme::Tokens,
    row: u64,
    name: &str,
    field_id: usize,
    field: &[u8],
    matcher: &Matcher,
) -> LayoutJob {
    let font = FontId::monospace(12.0);
    let plain = TextFormat::simple(font.clone(), t.text);
    let muted = TextFormat::simple(font.clone(), t.muted);
    let strong = TextFormat {
        background: t.match_bg,
        ..TextFormat::simple(font, t.text)
    };
    let mut job = LayoutJob::default();
    let name = if name.is_empty() {
        format!("Column {}", field_id + 1)
    } else {
        grid_text(name.as_bytes(), 24).text
    };
    job.append(
        &format!("Row {:<10} {name:<16} ", format_count(row + 1)),
        0.0,
        muted,
    );
    let (before, hit, after) = split(field, matcher.find_first(field));
    let cut_before = before.start > 0;
    let before = grid_text(&field[before], BEFORE).text;
    job.append(
        &format!("{}{before}", if cut_before { "…" } else { "" }),
        0.0,
        plain.clone(),
    );
    job.append(&grid_text(&field[hit], 80).text, 0.0, strong);
    let after = grid_text(&field[after], 120);
    job.append(&after.text, 0.0, plain);
    job
}

/// The bytes before the match (at most [`BEFORE`], starting on a character), the match,
/// and the rest. Without a match (it lies past the part read): the start of the cell.
fn split(field: &[u8], hit: Option<Range<usize>>) -> (Range<usize>, Range<usize>, Range<usize>) {
    let Some(hit) = hit else {
        return (0..0, 0..0, 0..field.len());
    };
    let mut start = hit.start.saturating_sub(BEFORE);
    // Back to the start of a UTF-8 character.
    while start > 0 && field.get(start).is_some_and(|b| b & 0xC0 == 0x80) {
        start -= 1;
    }
    (start..hit.start, hit.clone(), hit.end..field.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_keeps_characters_whole() {
        let f = "ééééééééééééééééééééééééééééééééééé needle tail".as_bytes();
        let at = f.windows(6).position(|w| w == b"needle").unwrap();
        let (b, h, a) = split(f, Some(at..at + 6));
        assert!(std::str::from_utf8(&f[b.clone()]).is_ok());
        assert!(b.end - b.start <= BEFORE + 1);
        assert_eq!(&f[h], b"needle");
        assert_eq!(&f[a], b" tail");
        assert_eq!(split(b"abc", None), (0..0, 0..0, 0..3));
    }
}
