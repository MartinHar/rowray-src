//! Drawing. Two layouts share every screen and differ in the frame around them: Split
//! Desk (DECISIONS 018: the tab bar, the columns panel, Home) and Native Calm (DECISIONS
//! 025, [`calm`]: a toolbar, a sidebar, a start screen). Widgets push [`Action`]s; the app
//! applies them after the frame.

pub mod about;
mod body;
pub mod calm;
pub(crate) mod choice;
mod columns;
pub mod compare;
pub mod debug_overlay;
pub(crate) mod dialog;
pub mod grid;
mod home;
pub(crate) mod hover;
mod icon_only;
pub(crate) mod kit;
pub mod recovery;
pub mod save_prompt;
pub mod search_all;
mod segments;
pub mod settings_menu;
mod split_row;
mod status;
mod tabs;
mod totals_bar;

use eframe::egui;

use crate::app::{Action, RowrayApp};
use crate::settings::{COLUMNS_WIDTH, LayoutChoice};
use crate::theme;

pub use body::{CANCEL_LABEL, RELOAD_LABEL};
pub use columns::{COLUMNS_HEADING, FIND_COLUMN, PIN_HERE, SHOW_ALL as SHOW_ALL_IN_PANEL, UNPIN};
pub use home::{
    CHOOSE_TWO, COMPARE_SLOT, CONFIRM_DELETE, DELETE_PROFILE, EMPTY_HINT, HOME_HEADING, NEW_NAME,
    OPEN_LABEL, READ_ONLY_NOTE, RECENT_HEADING, RENAME_PROFILE, RUN_PROFILE, SAVED_COMPARISONS,
};
pub use status::{
    DELIMITER_LABEL, ENCODING_LABEL, HEADER_LABEL, MIXED_CURRENCIES, SKIPPED_LABEL, SUM_LABEL,
    TOTALS_CANCEL,
};
pub use tabs::{HOME_TAB, OPEN_TAB, SETTINGS_LABEL};

/// Draws the whole window.
pub fn draw(ui: &mut egui::Ui, app: &mut RowrayApp, actions: &mut Vec<Action>) {
    match app.settings.window_layout {
        LayoutChoice::SplitDesk => split_desk(ui, app, actions),
        LayoutChoice::NativeCalm => calm::draw(ui, app, actions),
    }
    app.about.show(ui.ctx());
    search_all::show(ui.ctx(), app);
    save_prompt::show(ui.ctx(), app, actions);
    recovery::show(ui.ctx(), app, actions);
    drop_overlay(ui);
}

/// The status bar at the bottom (both layouts).
fn status_panel(ui: &mut egui::Ui, app: &mut RowrayApp, actions: &mut Vec<Action>) {
    let t = theme::tokens(ui);
    egui::Panel::bottom("status")
        .frame(
            egui::Frame::new()
                .fill(t.panel)
                .stroke(egui::Stroke::new(1.0, t.line))
                .inner_margin(egui::Margin::symmetric(12, 2)),
        )
        .show(ui, |ui| status::draw(ui, app, actions));
}

/// The file, comparison or nothing shown, in the centre (both layouts).
fn centre(
    ui: &mut egui::Ui,
    app: &mut RowrayApp,
    actions: &mut Vec<Action>,
    empty: fn(&mut egui::Ui, &RowrayApp, &mut Vec<Action>),
) {
    let t = theme::tokens(ui);
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(t.bg))
        .show(ui, |ui| {
            if app.active_compare().is_some() {
                compare::draw(ui, app, actions);
            } else if app.active.is_some() {
                body::draw(ui, app, actions);
            } else {
                empty(ui, app, actions);
            }
        });
}

/// Split Desk: tabs, the columns panel, Home.
fn split_desk(ui: &mut egui::Ui, app: &mut RowrayApp, actions: &mut Vec<Action>) {
    let t = theme::tokens(ui);
    egui::Panel::top("tabs")
        .frame(
            egui::Frame::new()
                .fill(t.chrome)
                .inner_margin(egui::Margin {
                    left: 10,
                    right: 10,
                    top: 4,
                    bottom: 0,
                }),
        )
        .show(ui, |ui| tabs::draw(ui, app, actions));
    status_panel(ui, app, actions);
    let show_panel = app.settings.columns_visible
        && app
            .active_file()
            .is_some_and(|f| f.state.source().is_some() && f.grid.columns().is_some());
    if show_panel {
        let width = app.settings.columns_width;
        let panel = egui::Panel::left("columns")
            .resizable(true)
            .default_size(width)
            .size_range(COLUMNS_WIDTH)
            .frame(
                egui::Frame::new()
                    .fill(t.panel)
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ui, |ui| {
                if let Some(id) = app.active
                    && let Some(file) = app.files.iter_mut().find(|f| f.id == id)
                {
                    columns::draw(ui, &mut file.grid, id, true);
                }
            });
        let width = panel.response.rect.width().round();
        let dragging = ui.input(|i| i.pointer.any_down());
        if !dragging && (width - app.settings.columns_width).abs() >= 1.0 {
            app.settings.columns_width = width;
            app.store().save(&app.settings);
        }
    }
    centre(ui, app, actions, home::draw);
}

/// Dims the window while files are dragged over it.
fn drop_overlay(ui: &egui::Ui) {
    let hovering = ui.input(|i| !i.raw.hovered_files.is_empty());
    if !hovering {
        return;
    }
    let t = theme::tokens(ui);
    let rect = ui.ctx().content_rect();
    let painter = ui.ctx().layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("drop-overlay"),
    ));
    painter.rect_filled(rect, 0.0, t.bg.gamma_multiply(0.85));
    painter.rect_stroke(
        rect.shrink(8.0),
        theme::ROUNDING,
        egui::Stroke::new(2.0, t.accent),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "Drop to open",
        egui::FontId::proportional(20.0),
        t.text,
    );
}

/// Human-readable size: `512 B`, `1.4 MB`, `1.07 GB` (decimal units, as Finder and Explorer
/// show them).
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut v = bytes as f64;
    let mut unit = "B";
    for u in UNITS {
        if v < 1000.0 {
            break;
        }
        v /= 1000.0;
        unit = u;
    }
    if v < 10.0 {
        format!("{v:.2} {unit}")
    } else if v < 100.0 {
        format!("{v:.1} {unit}")
    } else {
        format!("{v:.0} {unit}")
    }
}

/// `5111750` → `5,111,750` (comma thousands, as in spreadsheets; DECISIONS 031).
pub fn format_count(n: u64) -> String {
    group_digits(&n.to_string())
}

/// "3 cells changed · 2 rows added · 1 row deleted": the parts that aren't zero, or "".
pub fn change_summary(c: &ChangeCounts) -> String {
    let part = |n: u64, what: &str, done: &str| {
        (n > 0).then(|| {
            let s = if n == 1 { "" } else { "s" };
            format!("{} {what}{s} {done}", format_count(n))
        })
    };
    let cols = &c.columns;
    [
        part(c.cells, "cell", "changed"),
        part(c.rows_added, "row", "added"),
        part(c.rows_deleted, "row", "deleted"),
        part(cols.added as u64, "column", "added"),
        part(cols.deleted as u64, "column", "deleted"),
        part(cols.renamed as u64, "column", "renamed"),
        cols.moved.then(|| "column order changed".to_owned()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

/// What an edit layer, or a save, changed (for [`change_summary`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChangeCounts {
    /// Cells changed.
    pub cells: u64,
    /// Rows added.
    pub rows_added: u64,
    /// Rows deleted.
    pub rows_deleted: u64,
    /// Columns added, deleted, renamed, moved.
    pub columns: rowray_core::edit::ColumnCounts,
}

impl ChangeCounts {
    /// The unsaved changes of `e`.
    pub fn of(e: &rowray_core::edit::Edits) -> Self {
        ChangeCounts {
            cells: e.cell_count() as u64,
            rows_added: e.rows_added(),
            rows_deleted: e.rows_deleted(),
            columns: e.column_counts(),
        }
    }

    /// What a save wrote.
    pub fn saved(s: &rowray_core::save::SaveStats) -> Self {
        ChangeCounts {
            cells: s.cells_changed,
            rows_added: s.rows_added,
            rows_deleted: s.rows_deleted,
            columns: s.columns,
        }
    }
}

/// A decimal with its whole part grouped like [`format_count`]; the decimals are shown
/// exactly (`-1234567.50` → `-1,234,567.50`).
pub fn format_decimal(d: &rowray_core::Decimal) -> String {
    let s = d.to_string();
    let (sign, rest) = s.strip_prefix('-').map_or(("", s.as_str()), |r| ("-", r));
    match rest.split_once('.') {
        Some((int, frac)) => format!("{sign}{}.{frac}", group_digits(int)),
        None => format!("{sign}{}", group_digits(rest)),
    }
}

fn group_digits(digits: &str) -> String {
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Name of a delimiter for the UI.
pub fn delimiter_name(d: u8) -> String {
    match d {
        b',' => "Comma".to_owned(),
        b';' => "Semicolon".to_owned(),
        b'\t' => "Tab".to_owned(),
        b'|' => "Pipe".to_owned(),
        other => format!("{:?}", other as char),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_counts() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(999), "999 B");
        assert_eq!(format_bytes(1_500), "1.50 KB");
        assert_eq!(format_bytes(105_000_000), "105 MB");
        assert_eq!(format_bytes(1_073_741_917), "1.07 GB");
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(5_111_750), "5,111,750");
        assert_eq!(delimiter_name(b'\t'), "Tab");
        let d = |s: &str| format_decimal(&s.parse().unwrap());
        assert_eq!(d("-1234567.50"), "-1,234,567.50");
        assert_eq!(d("999"), "999");
        assert_eq!(d("0.000001"), "0.000001");
    }
}
