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
    // Width the totals took last frame: when the row has less room left, they go on a
    // second line instead of being drawn over the encoding, delimiter and header chips.
    let width_id = egui::Id::unique("status-totals-width");
    let need = ui.data(|d| d.get_temp::<f32>(width_id)).unwrap_or(0.0);
    let mut wrapped = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let t = theme::tokens(ui);
        match &file.state {
            FileState::Opening => {
                ui.label("Opening…");
            }
            FileState::Indexing { first, .. } => {
                let pct = file.progress().map_or(0.0, |(f, _)| f * 100.0);
                ui.label(format!("Rows: counting… {pct:.0} %"));
                ui.label(file.grid.position_text(first, true));
            }
            FileState::Ready { index, .. } if calm => {
                // Native Calm (mockup): `5 111 750 rows · 11 columns`.
                let mut job = pair(&format_count(index.row_count()), " rows", &t, true);
                let mut more = format!(" · {} columns", format_count(index.expected_fields()));
                let broken = index.broken().len() as u64;
                if broken > 0 {
                    more.push_str(&format!(" · {} broken", format_count(broken)));
                }
                job.append(
                    &more,
                    0.0,
                    egui::TextFormat::simple(egui::FontId::proportional(12.0), t.muted),
                );
                ui.label(job);
            }
            FileState::Ready { index, .. } => {
                ui.label(pair(&format_count(index.row_count()), " rows", &t, true));
                ui.label(file.grid.position_text(index, false));
                let mut more = vec![format!("{} columns", format_count(index.expected_fields()))];
                let broken = index.broken().len() as u64;
                if broken > 0 {
                    more.push(format!("{} broken", format_count(broken)));
                }
                if let Some(source) = file.state.source() {
                    more.push(format_bytes(source.file_len()));
                }
                ui.label(RichText::new(more.join(" · ")).color(t.muted));
            }
            FileState::Failed { .. } => {
                ui.label("Couldn't open");
            }
            FileState::Cancelled => {
                ui.label("Cancelled");
            }
        }
        if file.state.source().is_some() {
            overrides(ui, file, calm, actions);
        }
        // The totals keep to the right edge, with a gap before the chips.
        if ui.available_width() >= need + TOTALS_GAP {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                totals(ui, file, width_id, need);
            });
        } else {
            wrapped = true;
        }
    });
    if wrapped {
        let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            totals(ui, file, width_id, need);
        });
    }
}

/// Space kept free between the chips and the totals.
const TOTALS_GAP: f32 = 24.0;

/// Draws the totals in a right-to-left `ui` and remembers how wide they were.
fn totals(ui: &mut egui::Ui, file: &mut OpenFile, width_id: egui::Id, before: f32) {
    let right = ui.max_rect().right();
    super::totals_bar::draw(ui, &mut file.grid);
    let width = right - ui.min_rect().left();
    if (width - before).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(width_id, width));
        // Lay out again at once with the new width, so a wrong line shows for no frame.
        ui.ctx().request_repaint();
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
