//! A comparison tab (step 12, Split Desk mockup): the setup screen, then the results (a
//! headline, counts with a proportion bar, filters, one table of old → new values and a
//! difference ruler). Status is always written as a symbol and a word, never colour alone.

mod dialogs;
mod explain;
mod options;
mod results;
mod results_calm;
mod setup;
mod setup_files;
mod table;
mod table_parts;

use eframe::egui::{self, Color32};
use rowray_core::compare::Status;
use rowray_core::{CsvSource, FieldParser, Record, RowIndex};

use crate::app::{Action, RowrayApp};
use crate::theme::Tokens;

pub use dialogs::{
    CSV_DIFFERENCES, HTML_REPORT, LOAD_PROFILE, PROFILE_NAME, REPLACE, REPORT_BUTTON, REPORT_TITLE,
    SAVE, SAVE_PROFILE, SAVE_REPORT, STOP_REPORT,
};
pub use options::{
    BEFORE_YOU_START, IGNORE_CASE, IGNORE_ORDER, IGNORE_SPACES, NUMBERS_BY_VALUE, TOLERANCE,
};
pub use results::{
    ALL_ROWS, CHANGE_SETUP, CHANGED_IN, DIFFERENCES_ONLY, NEXT_DIFFERENCE, ONE_TABLE,
    PREVIOUS_DIFFERENCE, SHOW_WARNINGS, SIDE_BY_SIDE,
};
pub use results_calm::ALL_DIFFERENCES;
pub use setup::{
    ADD_KEY, BY_KEY, BY_ROW, CHOOSE_FILE, COMPARE_BUTTON, SETUP_HEADING, SHOW_RESULTS,
    STOP_COMPARE, SWAP,
};
pub use table::{HEADER_H, ROW_H, TABLE_LABEL};
pub use table_parts::RESIZE_COLUMN;

/// Draws the comparison shown.
pub fn draw(ui: &mut egui::Ui, app: &mut RowrayApp, actions: &mut Vec<Action>) {
    let Some(id) = app.active else { return };
    let profiles = &app.settings.profiles;
    let Some(doc) = app.compares.iter_mut().find(|c| c.id == id) else {
        return;
    };
    let calm = crate::theme::layout(ui.ctx()) == crate::settings::LayoutChoice::NativeCalm;
    if doc.show_results && doc.done.is_some() && calm {
        results_calm::draw(ui, doc);
    } else if doc.show_results && doc.done.is_some() {
        results::draw(ui, doc);
    } else {
        setup::draw(ui, doc, profiles);
    }
    dialogs::report_dialog(ui.ctx(), doc);
    dialogs::save_dialog(ui.ctx(), doc, profiles, actions);
}

/// `~ Changed`, `+ Added`, `− Removed`, `= Same`.
pub fn status_label(s: Status) -> &'static str {
    match s {
        Status::Changed => "~ Changed",
        Status::Added => "+ Added",
        Status::Removed => "− Removed",
        Status::Unchanged => "= Same",
    }
}

/// Ink and background of a status.
fn status_colors(t: &Tokens, s: Status) -> (Color32, Color32) {
    match s {
        Status::Changed => (t.changed, t.changed_bg),
        Status::Added => (t.added, t.added_bg),
        Status::Removed => (t.removed, t.removed_bg),
        Status::Unchanged => (t.muted, Color32::TRANSPARENT),
    }
}

/// The cells of data row `row` (empty if out of range).
fn read_row(source: &CsvSource, index: &RowIndex, row: u64, out: &mut Record) {
    let raw = index
        .row_range(row)
        .and_then(|r| source.bytes().get(r))
        .unwrap_or(&[]);
    FieldParser::new(source.dialect().delimiter).parse(raw, out);
}

/// The values of `fields` in data row `row`, joined with `, ` (at most 60 characters
/// each): to name a key on screen.
fn key_text(source: &CsvSource, index: &RowIndex, row: u64, fields: &[usize]) -> String {
    let mut rec = Record::default();
    read_row(source, index, row, &mut rec);
    fields
        .iter()
        .map(|&f| crate::grid::cell::grid_text(rec.get(f).unwrap_or_default(), 60).text)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fonts_have_the_status_symbols() {
        use eframe::egui::{Context, FontId};
        let ctx = Context::default();
        let mut out = ctx.run_ui(Default::default(), |_| {});
        out.textures_delta.clear();
        for s in [
            Status::Changed,
            Status::Added,
            Status::Removed,
            Status::Unchanged,
        ] {
            for c in status_label(s).chars() {
                assert!(
                    ctx.fonts_mut(|f| f.has_glyph(&FontId::proportional(13.0), c)),
                    "no glyph for {c:?}"
                );
            }
        }
        // The rename arrow is drawn in monospace.
        assert!(ctx.fonts_mut(|f| f.has_glyph(&FontId::monospace(13.0), '→')));
    }
}
