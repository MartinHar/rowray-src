//! Status bar: rows, the cursor's row, columns and size of the shown file and how far its
//! job got; encoding, delimiter and header row (the detection overrides: a change opens the
//! file again); then, at the right, the totals of the selection ([`super::totals_bar`]).

use eframe::egui::{self, RichText};
use rowray_core::{DELIMITERS, OpenOptions, TextEncoding};

use crate::app::{Action, RowrayApp};
use crate::open_file::{FileState, OpenFile};
use crate::theme;
use crate::ui::{delimiter_name, format_bytes, format_count, kit};

/// Status bar: the label before the sum.
pub const SUM_LABEL: &str = "Sum";
/// Status bar: the skipped cells (click to list them).
pub const SKIPPED_LABEL: &str = "Skipped";
/// Status bar: start of the mixed-currency warning.
pub const MIXED_CURRENCIES: &str = "Mixed currencies";
/// Status bar: cancel the running totals.
pub const TOTALS_CANCEL: &str = "Stop adding up";
/// Name of the encoding menu.
pub const ENCODING_LABEL: &str = "Encoding";
/// Name of the delimiter menu.
pub const DELIMITER_LABEL: &str = "Delimiter";
/// The header row checkbox.
pub const HEADER_LABEL: &str = "Header row";

pub(super) fn draw(ui: &mut egui::Ui, app: &mut RowrayApp, actions: &mut Vec<Action>) {
    let n_files = app.files.len();
    let calm = app.settings.window_layout == crate::settings::LayoutChoice::NativeCalm;
    let file = app
        .active
        .and_then(|id| app.files.iter_mut().find(|f| f.id == id));
    let Some(file) = file else {
        if let Some(doc) = app.active_compare() {
            if calm && let Some(done) = doc.done.as_ref().filter(|_| doc.show_results) {
                calm_compare(ui, done);
                return;
            }
            ui.horizontal(|ui| ui.weak(compare_text(doc)));
            return;
        }
        let text = match n_files {
            0 => "No file open".to_owned(),
            1 => "1 file open".to_owned(),
            n => format!("{n} files open"),
        };
        ui.horizontal(|ui| ui.weak(text));
        return;
    };
    // One line. The totals are laid out first, at the right, so Sum and Count are never
    // pushed off; the left side then drops its least important parts to fit what is left.
    let row_h = ui.spacing().interact_size.y;
    let row = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), row_h));
    let totals_room = (row.width() - MIN_LEFT).max(MIN_TOTALS);
    let totals_rect =
        egui::Rect::from_min_max(egui::pos2(row.right() - totals_room, row.top()), row.max);
    let used = ui
        .scope_builder(
            egui::UiBuilder::new()
                .max_rect(totals_rect)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let right = ui.max_rect().right();
                super::totals_bar::draw(ui, &mut file.grid, totals_room);
                (right - ui.min_rect().left()).max(0.0)
            },
        )
        .inner;
    let gap = if used > 1.0 { TOTALS_GAP } else { 0.0 };
    let left_rect = egui::Rect::from_min_max(
        row.min,
        egui::pos2((row.right() - used - gap).max(row.left()), row.bottom()),
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(left_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.set_clip_rect(left_rect.intersect(ui.clip_rect()));
            ui.spacing_mut().item_spacing.x = 10.0;
            left(ui, file, calm, actions);
        },
    );
    ui.advance_cursor_after_rect(row);
}

/// Space kept free between the left side and the totals.
const TOTALS_GAP: f32 = 24.0;
/// The left side keeps at least this much (the row count).
const MIN_LEFT: f32 = 150.0;
/// The totals get at least this much (Sum and Count).
const MIN_TOTALS: f32 = 160.0;

/// The left side of the status bar: what is known about the file, then the encoding,
/// delimiter and header chips. Parts that don't fit are left out, least important first:
/// size and columns, then the cursor's row, then the chips. The row count always shows.
fn left(ui: &mut egui::Ui, file: &OpenFile, calm: bool, actions: &mut Vec<Action>) {
    let t = theme::tokens(ui);
    let gap = ui.spacing().item_spacing.x;
    let chips_id = egui::Id::unique(("status-chips-width", calm));
    let chips_w = kit::stored_width(ui, chips_id, 260.0);
    let width = |ui: &egui::Ui, job: &egui::text::LayoutJob| {
        ui.fonts_mut(|f| f.layout_job(job.clone())).size().x
    };
    let plain = |text: &str, color| {
        egui::text::LayoutJob::simple_singleline(
            text.to_owned(),
            egui::FontId::proportional(13.0),
            color,
        )
    };
    // The parts in reading order; the first is always shown.
    let mut parts: Vec<egui::text::LayoutJob> = Vec::new();
    match &file.state {
        FileState::Opening => parts.push(plain("Opening…", t.text)),
        FileState::Indexing { first, .. } => {
            let pct = file.progress().map_or(0.0, |(f, _)| f * 100.0);
            parts.push(plain(&format!("Rows: counting… {pct:.0} %"), t.text));
            parts.push(plain(&file.grid.position_text(first, true), t.text));
        }
        FileState::Ready { index, .. } if calm => {
            // Native Calm (mockup): `5 111 750 rows · 11 columns`.
            let mut job = pair(&format_count(index.row_count()), " rows", &t, true);
            let mut more = format!(" · {} columns", format_count(file.grid.column_total(index)));
            let broken = index.broken().len() as u64;
            if broken > 0 {
                more.push_str(&format!(" · {} broken", format_count(broken)));
            }
            job.append(
                &more,
                0.0,
                egui::TextFormat::simple(egui::FontId::proportional(12.0), t.muted),
            );
            parts.push(job);
        }
        FileState::Ready { index, .. } => {
            parts.push(pair(&format_count(index.row_count()), " rows", &t, true));
            parts.push(plain(&file.grid.position_text(index, false), t.text));
            let mut more = vec![format!(
                "{} columns",
                format_count(file.grid.column_total(index))
            )];
            let broken = index.broken().len() as u64;
            if broken > 0 {
                more.push(format!("{} broken", format_count(broken)));
            }
            if let Some(source) = file.state.source() {
                more.push(format_bytes(source.file_len()));
            }
            parts.push(plain(&more.join(" · "), t.muted));
        }
        FileState::Failed { .. } => parts.push(plain("Couldn't open", t.text)),
        FileState::Cancelled => parts.push(plain("Cancelled", t.text)),
    }
    // Editing: the changed cells and rows, and the last note (saved, undo, why a cell can't be edited).
    let edit = &file.grid.edit;
    if edit.on || edit.is_dirty() || edit.note.is_some() {
        let e = edit.edits();
        let summary = crate::ui::change_summary(&crate::ui::ChangeCounts::of(e));
        let changed = !summary.is_empty();
        let mut text = if !changed && edit.on {
            "Editing".to_owned()
        } else {
            summary
        };
        if let Some(note) = &edit.note {
            if !text.is_empty() {
                text.push_str(" · ");
            }
            text.push_str(note);
        }
        let color = if changed { t.accent } else { t.muted };
        parts.insert(1.min(parts.len()), plain(&text, color));
    }
    let widths: Vec<f32> = parts.iter().map(|j| width(ui, j) + gap).collect();
    let has_chips = file.state.source().is_some();
    // Which parts to show: the first always; then the chips; then the others in order.
    let mut room = ui.available_width() - widths[0];
    let chips = has_chips && room >= chips_w;
    if chips {
        room -= chips_w;
    }
    let mut show = vec![true; parts.len()];
    for (k, w) in widths.iter().enumerate().skip(1) {
        show[k] = room >= *w;
        if show[k] {
            room -= w;
        }
    }
    for (job, on) in parts.into_iter().zip(show) {
        if on {
            ui.label(job);
        }
    }
    if chips {
        let start = ui.cursor().left();
        overrides(ui, file, calm, actions);
        kit::remember_width(ui, chips_id, ui.cursor().left() - start + gap);
    }
}

/// Encoding, delimiter and header row: the detected (or chosen) value is shown; "Auto"
/// goes back to detection. A change opens the file again.
fn overrides(ui: &mut egui::Ui, file: &OpenFile, calm: bool, actions: &mut Vec<Action>) {
    let source = file.state.source();
    let opts = &file.options;
    let id = file.id;
    let set = |actions: &mut Vec<Action>, f: &dyn Fn(&mut OpenOptions)| {
        let mut o = opts.clone();
        f(&mut o);
        actions.push(Action::SetOptions(id, o));
    };
    let shown = |chosen: bool, value: String| {
        if chosen {
            value
        } else {
            format!("{value} (auto)")
        }
    };
    // Borderless chips: the value only; the name and "(auto)" are in the tooltip and for
    // screen readers.
    let w = &mut ui.visuals_mut().widgets;
    w.inactive.bg_stroke = egui::Stroke::NONE;
    w.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
    w.hovered.bg_stroke = egui::Stroke::NONE;

    let current = source.map(|s| s.encoding());
    let text = current.map_or_else(
        || "Auto".to_owned(),
        |e| shown(opts.encoding.is_some(), e.name().to_owned()),
    );
    let short = current.map_or_else(|| "Auto".to_owned(), |e| e.name().to_owned());
    egui::ComboBox::from_id_salt(("encoding", id))
        .width(text_w(ui, &short) + 20.0)
        .icon(kit::combo_icon)
        .selected_text(short)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(opts.encoding.is_none(), "Auto")
                .clicked()
            {
                set(actions, &|o| o.encoding = None);
            }
            for e in TextEncoding::ALL {
                if ui
                    .selectable_label(opts.encoding == Some(e), e.name())
                    .clicked()
                {
                    set(actions, &|o| o.encoding = Some(e));
                }
            }
        })
        .response
        .on_hover_text(format!("{ENCODING_LABEL}: {text}"))
        .widget_info(|| named(ENCODING_LABEL, &text));

    let current = source.map(|s| s.dialect().delimiter);
    let text = current.map_or_else(
        || "Auto".to_owned(),
        |d| shown(opts.delimiter.is_some(), delimiter_name(d)),
    );
    let short = current.map_or_else(|| "Auto".to_owned(), delimiter_name);
    egui::ComboBox::from_id_salt(("delimiter", id))
        .width(text_w(ui, &short) + 20.0)
        .icon(kit::combo_icon)
        .selected_text(short)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(opts.delimiter.is_none(), "Auto")
                .clicked()
            {
                set(actions, &|o| o.delimiter = None);
            }
            for d in DELIMITERS {
                if ui
                    .selectable_label(opts.delimiter == Some(d), delimiter_name(d))
                    .clicked()
                {
                    set(actions, &|o| o.delimiter = Some(d));
                }
            }
        })
        .response
        .on_hover_text(format!("{DELIMITER_LABEL}: {text}"))
        .widget_info(|| named(DELIMITER_LABEL, &text));

    let header = source.map_or(opts.has_header.unwrap_or(true), |s| s.dialect().has_header);
    let tip = if opts.has_header.is_some() {
        "First row holds the column names (your choice)"
    } else {
        "First row holds the column names (detected)"
    };
    // The check mark only where the font has it.
    let tick = ui.fonts_mut(|f| f.has_glyph(&egui::FontId::proportional(13.0), '✓'));
    let on_text = match (tick, calm) {
        (true, true) => "Header row ✓",
        (true, false) => "Header ✓",
        (false, _) => "Header row",
    };
    let r = kit::chip(ui, if header { on_text } else { "No header" }.into());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, header, HEADER_LABEL));
    if r.on_hover_text(tip).clicked() {
        set(actions, &|o| o.has_header = Some(!header));
    }
    if let Some(le) = source
        .and_then(|s| s.dialect().line_ending)
        .filter(|_| !calm)
    {
        ui.weak(le.name());
    }
}

/// Width of `text` in the button font.
fn text_w(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
        .size()
        .x
}

/// Accessible name and value of a status-bar menu.
fn named(label: &str, value: &str) -> egui::WidgetInfo {
    let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, true, label);
    info.current_text_value = Some(value.to_owned());
    info
}

/// `5 111 750 rows` with the number bold (one label: its text is the whole phrase).
pub(super) fn pair(
    strong: &str,
    rest: &str,
    t: &theme::Tokens,
    number_first: bool,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let bold =
        egui::TextFormat::simple(egui::FontId::new(12.0, crate::fonts::bold_family()), t.text);
    let plain = egui::TextFormat::simple(egui::FontId::proportional(12.0), t.muted);
    if number_first {
        job.append(strong, 0.0, bold);
        job.append(rest, 0.0, plain);
    } else {
        job.append(rest, 0.0, plain);
        job.append(strong, 0.0, bold);
    }
    job
}

/// Native Calm, a comparison's results: `131 differences` at the left; the key and
/// tolerance at the right (mockup).
fn calm_compare(ui: &mut egui::Ui, done: &crate::compare::Done) {
    let c = &done.comparison.counts;
    let diffs = c.changed + c.added + c.removed;
    let word = if diffs == 1 {
        "difference"
    } else {
        "differences"
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} {word}", format_count(diffs))).size(12.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(done.setup.summary()).size(12.0));
        });
    });
}

/// The status line of a comparison tab: each file with its rows, once open.
fn compare_text(doc: &crate::compare::CompareDoc) -> String {
    use crate::compare::Which;
    let side = |w: Which, label: &str| match doc.file(w) {
        None => format!("{label}: not chosen"),
        Some(f) => match &f.state {
            crate::open_file::FileState::Ready { index, .. } => {
                format!(
                    "{label}: {} · {} rows",
                    f.name,
                    format_count(index.row_count())
                )
            }
            _ => format!("{label}: {} · opening…", f.name),
        },
    };
    format!("{}   ·   {}", side(Which::A, "A"), side(Which::B, "B"))
}
