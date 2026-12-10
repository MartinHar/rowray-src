//! The grid (step 06): a strip (row position, broken rows, frozen and hidden columns, Go to
//! row, cell details), a frozen header row, a row-number column, frozen columns and the
//! scrolling columns. Virtualized both ways: only the rows on screen are parsed and only
//! the columns on screen are drawn. The scroll position is kept in rows (`f64`), not
//! points, so 5 million rows scroll as precisely as fifty.

pub mod calm_search;
pub mod columns_edit;
mod detail;
pub mod edit_bar;
mod editor;
mod export;
mod filter;
mod fit;
mod geometry;
mod header;
mod health;
mod health_calm;
mod inspector;
mod keys;
pub mod menu;
mod profile;
pub mod replace;
mod results;
pub mod review;
mod rows;
pub mod rows_edit;
mod search;
mod search_menu;
mod sync;
mod toolbar;

use fit::fit_widths;
use geometry::{Geometry, cell_at, geometry, on_screen};
use rows::Paint;
pub(crate) mod scrollbar;
mod skipped;
mod strip;

use std::sync::Arc;

use eframe::egui::{self, FontId, Rect, Role, Sense, pos2};
use rowray_core::{CsvSource, RowIndex};

use crate::grid::selection::{Kind, Mode};
use crate::grid::{DrawStats, GridState};
use crate::theme;

pub use detail::{DETAIL_EMPTY, DETAIL_MAX_BYTES};
pub use editor::{EDITOR_LABEL, MAX_CLEAR_CELLS, MAX_EDIT_BYTES};
pub use export::{
    CLOSE_NOTE, COPY_BUTTON, COPY_TAB, EVERY_COLUMN, EXPORT_BUTTON, EXPORT_GO, EXPORT_TAB,
    OUT_TITLE, PROTECT, SHOWN_COLUMNS, STOP_OUT, WITH_HEADERS,
};
pub use filter::{
    ADD_CONDITION, APPLY_FILTER, CLEAR_VIEW, FILTER_LABEL, MATCH_ALL, MATCH_ANY, REMOVE_CONDITION,
    REMOVE_ROWS, STOP_VIEW, view_summary,
};
pub use header::{
    AUTO_FIT, AUTO_FIT_ALL, CLEAR_SORT, FILTER_COLUMN, FORMAT_AUTO, FORMAT_COMMA, FORMAT_DOT,
    FREEZE, HIDE, REMOVE_SORT, SHOW_ALL, SHOW_HIDDEN, SORT_AS, SORT_ASC, SORT_DESC, THEN_ASC,
    THEN_DESC, UNFREEZE,
};
pub use health::{
    CHECK_AGAIN, COLUMNS_HEADING, HEALTH_VIEW, PROBLEMS, ROWS_CHIP, SHOW_ROWS, STOP_CHECK,
    finding_text, summary,
};
pub use inspector::{
    CLOSE_INSPECTOR, FILTER_THIS, FORMAT_DETECT, HIDE_THIS, INSPECTOR_LABEL, PICK_A_COLUMN,
    SORT_LARGEST, SORT_SMALLEST,
};
pub use profile::{distinct_text, empty_link_label, type_text};
pub use results::RESULTS_LIST;
pub(crate) use results::hit_line;
pub use search::{
    ALL_COLUMNS, CLEAR_HISTORY, CLEAR_SEARCH, HISTORY, MATCH_CASE, NEXT, PREVIOUS, REGEX, RESULTS,
    SEARCH_HINT, STOP_SEARCH, WHOLE_WORD, count_text,
};
pub use search_menu::SEARCH_ALL_ITEM;
pub use skipped::SKIPPED_TITLE;
pub use strip::{DETAILS_LABEL, GOTO_HINT, GOTO_LABEL, NEXT_BROKEN, SHOW_ALL_COLUMNS};
pub use toolbar::{CLEAR_SORT_MENU, COMPARE_WITH, DATA_VIEW, MORE_LABEL, SHOW_SPACES, SORT_LABEL};

/// Height of a row (Split Desk).
pub const ROW_HEIGHT: f32 = 25.0;
/// Height of a row in Native Calm (the mockup's 24 px).
pub const CALM_ROW_HEIGHT: f32 = 24.0;

/// Height of a row in the grid of `view`.
fn row_height(view: &View<'_>) -> f32 {
    if view.calm {
        CALM_ROW_HEIGHT
    } else {
        ROW_HEIGHT
    }
}
/// Height of the header row.
pub const HEADER_HEIGHT: f32 = 29.0;
/// Accessible name of the grid body.
pub const GRID_LABEL: &str = "Rows";
/// Text size of cells.
const FONT_SIZE: f32 = 12.5;
/// Text size of number cells (monospace).
const NUMBER_CELL_SIZE: f32 = 12.0;
/// Text size of row numbers (monospace).
const NUMBER_SIZE: f32 = 11.5;
/// Cell padding left and right.
const PAD: f32 = 8.0;
/// Characters a fit measures per cell at most.
const FIT_CHARS: usize = 80;
/// Width a fit leaves for the type badge in the header.
const BADGE_ROOM: f32 = 40.0;
/// Bytes of a cut cell shown in its tooltip.
const TOOLTIP_BYTES: usize = 2000;

/// The file a grid shows.
#[derive(Clone, Copy)]
pub struct View<'a> {
    /// The opened file.
    pub source: &'a CsvSource,
    /// Its index (the first rows while the full index is being built).
    pub index: &'a RowIndex,
    /// Stable id of the open file (widget ids).
    pub file_id: u64,
    /// The full index isn't ready yet.
    pub counting: bool,
    /// The file and its full index, shared with workers (once fully indexed).
    pub shared: Option<(&'a Arc<CsvSource>, &'a Arc<RowIndex>)>,
    /// Recent searches, newest first.
    pub history: &'a [String],
    /// Spaces at the start and end of values show as `·` (display only).
    pub show_spaces: bool,
    /// The columns panel is shown (for its toggle).
    pub columns_panel: bool,
    /// Paths of every open file (an export never writes over one).
    pub open_paths: &'a [std::path::PathBuf],
    /// Native Calm (DECISIONS 025): the window's mode switch shows Data / Health and
    /// Compare, so the file toolbar leaves them out.
    pub calm: bool,
    /// Native Calm: the column inspector is shown at the right.
    pub inspector: bool,
}

/// A visible column on screen.
#[derive(Debug, Clone, Copy)]
struct Col {
    /// Position among visible columns.
    pos: usize,
    /// Column id.
    id: usize,
    /// Left edge.
    x: f32,
    /// Width.
    w: f32,
    /// Kept in place while the others scroll.
    frozen: bool,
}

/// Draws the grid of `view` into the rest of `ui`.
pub fn show(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    grid.sync(view.source, view.index);
    crate::grid::bulk::poll_bulk(ui.ctx(), grid);
    grid.share_edits();
    sync::view(ui.ctx(), grid, view);
    // Toolbar, strip and grid sit flush, divided by lines (as in the mockup).
    ui.spacing_mut().item_spacing.y = 0.0;
    // Native Calm: search and Export are in the window toolbar; the rest is in the
    // inspector, the menus and the strip (DECISIONS 026).
    if !view.calm {
        toolbar::show(ui, grid, view);
    }
    if grid.page == crate::grid::Page::Health {
        // Filter, sort or a search started from the toolbar are about rows: show them.
        if grid.view.bar_open || grid.search.pending || grid.scroll_to.is_some() {
            grid.page = crate::grid::Page::Data;
        } else {
            edit_bar::stale_line(ui, grid, view);
            health::show(ui, grid, view);
            export::sync(ui.ctx(), grid, view);
            export::dialog(ui.ctx(), grid, view);
            return;
        }
    }
    strip::show(ui, grid, view);
    filter::note_lines(ui, grid);
    edit_bar::stale_line(ui, grid, view);
    edit_bar::bulk_line(ui, grid);
    results::panel(ui, grid, view);
    if view.inspector {
        inspector::panel(ui, grid, view);
    }
    if grid.detail_open {
        let t = theme::tokens(ui);
        egui::Panel::right(egui::Id::unique(("cell-detail", view.file_id)))
            .resizable(true)
            .default_size(320.0)
            .size_range(220.0..=900.0)
            .frame(
                egui::Frame::new()
                    .fill(t.panel)
                    .inner_margin(egui::Margin::symmetric(16, 14)),
            )
            .show(ui, |ui| detail::show(ui, grid, view));
    }
    if grid.out.running().is_some() || grid.out.note.is_some() {
        egui::Panel::bottom(egui::Id::unique(("out-note", view.file_id)))
            .show_separator_line(false)
            .frame(egui::Frame::new())
            .show(ui, |ui| export::note(ui, grid));
    }
    table(ui, grid, view);
    sync::totals(ui.ctx(), grid, view);
    export::sync(ui.ctx(), grid, view);
    skipped::window(ui.ctx(), grid, view);
    export::dialog(ui.ctx(), grid, view);
    rows_edit::confirm(ui.ctx(), grid, view);
    columns_edit::rename_window(ui.ctx(), grid, view);
    review::window(ui.ctx(), grid, view);
    replace::window(ui.ctx(), grid, view);
}

fn table(ui: &mut egui::Ui, grid: &mut GridState, view: &View<'_>) {
    let Some(columns) = grid.columns().cloned() else {
        return;
    };
    let t = theme::tokens(ui);
    let font = FontId::proportional(FONT_SIZE);
    let num_font = FontId::monospace(NUMBER_SIZE);
    // Digits are drawn in slots of the widest digit's width, so numbers line up.
    // Native Calm: the system font (its digits are tabular), as in the mockup.
    let number_font = if view.calm {
        FontId::proportional(FONT_SIZE)
    } else {
        FontId::monospace(NUMBER_CELL_SIZE)
    };
    // Width per character for cutting and fitting: the wider of a digit in either font.
    let char_w = ui
        .fonts_mut(|f| {
            f.glyph_width(&font, '0')
                .max(f.glyph_width(&number_font, '0'))
        })
        .max(1.0);
    let num_char_w = ui.fonts_mut(|f| f.glyph_width(&num_font, '0')).max(1.0);
    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    response.widget_info(|| egui::WidgetInfo::labeled(Role::Table, true, GRID_LABEL));
    let total = grid.row_total(view.index);
    // Row numbers are the file's, so the column fits the file's largest.
    let g = geometry(
        rect,
        &grid.layout,
        view.index.row_count(),
        num_char_w,
        row_height(view),
    );
    let n_visible = grid.layout.visible().len();

    let ctx = ui.ctx().clone();
    if keys::has_keyboard(&ctx) {
        editor::keys(&ctx, grid, view);
        keys::keyboard(&ctx, grid, g.full_rows, total, n_visible);
    }
    // Wheel and trackpad: Shift (or a sideways swipe) scrolls sideways.
    if ui.rect_contains_pointer(rect) {
        let (d, shift) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers.shift));
        if shift && d.x == 0.0 {
            grid.scroll_x -= d.y;
        } else {
            grid.scroll -= f64::from(d.y / g.row_h);
            grid.scroll_x -= d.x;
        }
    }
    keys::bring_into_view(grid, g.full_rows, g.frozen, g.view_w);
    let max_scroll = total.saturating_sub(g.full_rows) as f64;
    scrollbar::vertical(
        ui,
        Rect::from_min_max(
            pos2(g.body.right(), g.body.top()),
            pos2(rect.right(), g.body.bottom()),
        ),
        &mut grid.scroll,
        total,
        g.full_rows,
        egui::Id::unique(("grid-vbar", view.file_id)),
    );
    grid.scroll = grid.scroll.clamp(0.0, max_scroll.max(0.0));
    if g.scroll_w > g.view_w {
        scrollbar::horizontal(
            ui,
            Rect::from_min_max(
                pos2(g.view_left, g.body.bottom()),
                pos2(g.body.right(), rect.bottom()),
            ),
            &mut grid.scroll_x,
            g.scroll_w,
            g.view_w,
            egui::Id::unique(("grid-hbar", view.file_id)),
        );
    }
    grid.scroll_x = grid.scroll_x.clamp(0.0, (g.scroll_w - g.view_w).max(0.0));

    let first = grid.scroll.floor() as u64;
    let offset = ((grid.scroll - first as f64) as f32) * g.row_h;
    let count = ((g.body.height() / g.row_h).ceil() as u64 + 1).min(total.saturating_sub(first));
    let layout = grid.layout.clone();
    let cols = on_screen(&layout, &g, grid.scroll_x);
    let cursor = grid.cursor;
    let selection = grid.selection.clone();
    let record = grid.record_cells;
    let hover = response.hover_pos();
    // A click selects on release; a drag from where the button went down.
    let press = if response.drag_started() {
        ui.input(|i| i.pointer.press_origin())
    } else if response.clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };
    let mods = ui.input(|i| i.modifiers);
    let double = response.double_clicked();

    // Out of the grid while its rows are borrowed; put back below.
    let search = std::mem::take(&mut grid.search);
    let row_view = grid.view.current().cloned();
    let kinds = grid.kinds.clone();
    let edits = std::sync::Arc::clone(grid.edit.edits());
    let rows = grid.read_rows(view.source, view.index, first, count);
    let paint = Paint {
        search: &search,
        row_view: row_view.as_deref(),
        ui,
        t: &t,
        font: &font,
        num_font: &num_font,
        char_w,
        number_font: &number_font,
        kinds: &kinds,
        g: &g,
        view,
        selection: &selection,
        edits: &edits,
    };
    let out = paint.rows(rows, first, offset, &cols, cursor, hover, record);
    let fit = (!layout.is_fitted() && !rows.is_empty())
        .then(|| fit_widths(ui, &columns, layout.visible(), rows, char_w));
    grid.stats = DrawStats {
        first_row: first,
        rows_parsed: rows.len(),
        columns_drawn: cols.len(),
    };
    grid.drawn = out.drawn;
    grid.search = search;
    editor::show(ui, grid, view, &g, &cols, first, offset);
    if let Some(widths) = fit {
        grid.layout.fit(widths);
        ui.ctx().request_repaint();
    }
    if let Some(text) = out.tooltip {
        response.clone().on_hover_ui_at_pointer(|ui| {
            ui.set_max_width(480.0);
            ui.label(egui::RichText::new(text).monospace());
        });
    }
    if let Some(p) = press
        && let Some((row, pos)) = cell_at(p, &g, first, offset, &cols, total)
    {
        let on_numbers = p.x < g.body.left() + g.num_w;
        let pos = if on_numbers {
            cursor.map_or(0, |(_, c)| c)
        } else {
            pos
        }
        .min(n_visible.saturating_sub(1));
        let kind = if on_numbers { Kind::Row } else { Kind::Cell };
        let mode = Mode::from_modifiers(mods.shift, mods.command);
        grid.selection.click(kind, row, pos, mode);
        grid.cursor = Some((row, pos));
        grid.selecting = response.drag_started();
        if double && !editor::double_click(grid, view) {
            grid.detail_open = true;
        }
    }
    if view.calm {
        menu::cells(&response, grid, view);
    } else if editor::can_edit(grid, view) {
        response.context_menu(|ui| rows_edit::menu_items(ui, grid, view));
    }
    if grid.selecting {
        drag_select(ui, grid, &response, &g, first, offset, &cols, total);
    }

    let filtered: Vec<usize> = grid
        .view
        .applied()
        .conditions
        .iter()
        .map(|c| c.column)
        .collect();
    let selected_columns = if editor::can_edit(grid, view) {
        columns_edit::selected_columns(grid, view)
    } else {
        Vec::new()
    };
    let edits_for_header = std::sync::Arc::clone(grid.edit.edits());
    let header = header::Header {
        layout: &layout,
        columns: &columns,
        g: &g,
        cols: &cols,
        view,
        selection: &selection,
        formats: &grid.formats,
        kinds: &grid.kinds,
        sort: grid.view.sort(),
        filtered: &filtered,
        can_sort: view.shared.is_some(),
        edits: &edits_for_header,
        edit: columns_edit::ColumnEdit {
            on: editor::can_edit(grid, view),
            has_header: view.index.has_header(),
            selected: &selected_columns,
        },
    };
    let action = header.show(ui);
    if let Some(action) = action {
        header::apply(ui, grid, view, &columns, action, first, count, char_w);
    }
    // Dividers: after the row numbers, after the frozen columns.
    let painter = ui.painter_at(rect);
    painter.vline(
        rect.left() + g.num_w - 0.5,
        rect.top()..=g.body.bottom(),
        (1.0, t.line),
    );
    if g.frozen > 0 {
        painter.vline(
            g.view_left - 0.5,
            rect.top()..=g.body.bottom(),
            (2.0, t.line),
        );
    }
}

/// Stretches the selection while the button is held; past the top or bottom edge the
/// grid scrolls a row per frame.
#[allow(clippy::too_many_arguments)]
fn drag_select(
    ui: &egui::Ui,
    grid: &mut GridState,
    response: &egui::Response,
    g: &Geometry,
    first: u64,
    offset: f32,
    cols: &[Col],
    total: u64,
) {
    if !response.dragged() {
        grid.selecting = false;
        return;
    }
    let Some(p) = response.interact_pointer_pos() else {
        return;
    };
    if p.y < g.body.top() {
        grid.scroll = (grid.scroll - 1.0).max(0.0);
        ui.ctx().request_repaint();
    } else if p.y > g.body.bottom() {
        grid.scroll += 1.0;
        ui.ctx().request_repaint();
    }
    let inside = pos2(
        p.x.clamp(g.body.left() + 1.0, g.body.right() - 1.0),
        p.y.clamp(g.body.top() + 1.0, g.body.bottom() - 1.0),
    );
    if let Some((row, pos)) = cell_at(inside, g, first, offset, cols, total) {
        grid.selection.drag_to(row, pos);
        let pos = if inside.x < g.body.left() + g.num_w {
            grid.cursor.map_or(pos, |(_, c)| c)
        } else {
            pos
        };
        grid.cursor = Some((row, pos));
    }
}
