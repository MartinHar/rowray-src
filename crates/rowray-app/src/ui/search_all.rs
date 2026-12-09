//! The "Search in open files" window (Cmd/Ctrl+Shift+F, DECISIONS 036): one field with
//! Match case / Whole word / Regex, a summary, and the matching cells grouped by file. A
//! click on a match shows that file's tab and moves its grid to the cell; the window stays
//! open. It floats over the grid (not modal), the same in both layouts.

use eframe::egui::{self, Key, RichText, TextFormat, text::LayoutJob};
use rowray_core::{FieldParser, Record, SearchMode};

use crate::RowrayApp;
use crate::grid::MAX_ROW_BYTES;
use crate::open_file::OpenFile;
use crate::search_all::{FileStatus, SearchAll, ready};
use crate::theme;
use crate::ui::grid::{MATCH_CASE, REGEX, WHOLE_WORD, hit_line};
use crate::ui::{dialog, format_count, kit};

/// Window title.
pub const TITLE: &str = "Search in open files";
/// Label and hint of the field.
pub const FIELD: &str = "Search all open files";
/// Button that runs the search.
pub const SEARCH_BUTTON: &str = "Search";
/// Button that stops the searches.
pub const STOP: &str = "Stop";
/// Height of one line of the list.
const LINE: f32 = 20.0;
/// Width the window starts with.
const WIDTH: f32 = 600.0;

/// Draws the window when it is open.
pub fn show(ctx: &egui::Context, app: &mut RowrayApp) {
    if !app.search_all.open {
        return;
    }
    let mut close = false;
    let area = ctx.content_rect();
    let t = theme::tokens_ctx(ctx);
    let frame = egui::Frame::new()
        .fill(t.bg)
        .stroke(egui::Stroke::new(1.0, t.line))
        .corner_radius(12)
        .shadow(ctx.global_style().visuals.popup_shadow)
        .inner_margin(dialog::MARGIN);
    egui::Window::new(TITLE)
        .id(egui::Id::unique("search-all-window"))
        .title_bar(false)
        .collapsible(false)
        .resizable(true)
        .frame(frame)
        .default_width(WIDTH)
        .default_height(460.0)
        .min_width(380.0)
        .min_height(200.0)
        .default_pos(egui::pos2(
            (area.right() - WIDTH - 60.0).max(area.left() + 20.0),
            area.top() + 90.0,
        ))
        .show(ctx, |ui| body(ui, app, &mut close));
    if close {
        app.search_all.open = false;
    }
}

fn body(ui: &mut egui::Ui, app: &mut RowrayApp, close: &mut bool) {
    let t = theme::tokens(ui);
    dialog::header(ui, Some(kit::Icon::Search), TITLE, close);
    let ctx = ui.ctx().clone();
    let running = app.search_all.is_running(&app.files);
    let (run, stop) = field_row(ui, &mut app.search_all, running);
    if run {
        app.search_all.run(&ctx, &mut app.files);
    }
    if stop {
        app.search_all.stop(&mut app.files);
    }
    summary(ui, &t, &app.search_all, &app.files, app.compares.len());
    ui.add_space(6.0);
    ui.separator();
    match list(ui, &t, app) {
        Some(Pick::Hit(file, i)) => {
            let f = &mut app.files[file];
            f.grid.search.select_hit = Some(i);
            app.active = Some(f.id);
        }
        Some(Pick::Fold(id)) if !app.search_all.collapsed.remove(&id) => {
            app.search_all.collapsed.insert(id);
        }
        Some(Pick::Fold(_)) | None => {}
    }
}

/// What was clicked in the list.
enum Pick {
    /// A match: (file position, match index).
    Hit(usize, usize),
    /// A file's header (fold or unfold it), by file id.
    Fold(u64),
}

/// The field, the three options, and Search or Stop. Returns (run, stop).
fn field_row(ui: &mut egui::Ui, sa: &mut SearchAll, running: bool) -> (bool, bool) {
    let before = (sa.mode, sa.match_case, sa.whole_word);
    let (mut run, mut stop) = (false, false);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let right = 3.0 * 30.0 + 110.0;
        let t = theme::tokens(ui);
        let icon = kit::icon(ui, kit::Icon::Search, t.muted);
        icon.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, FIELD));
        let edit = ui
            .add(
                egui::TextEdit::singleline(&mut sa.text)
                    .id(egui::Id::unique("search-all-field"))
                    .hint_text(FIELD)
                    .min_size(egui::vec2(0.0, kit::CONTROL_H))
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width((ui.available_width() - right).max(120.0)),
            )
            .labelled_by(icon.id);
        if std::mem::take(&mut sa.focus) {
            edit.request_focus();
        }
        if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            run = true;
            sa.focus = true;
        }
        kit::toggle(ui, &mut sa.match_case, "Aa", MATCH_CASE)
            .on_hover_text("Match case: upper and lower case must match");
        kit::toggle(ui, &mut sa.whole_word, "ab", WHOLE_WORD)
            .on_hover_text("Whole word: no letter, digit or _ right before or after");
        let mut regex = sa.mode == SearchMode::Regex;
        if kit::toggle(ui, &mut regex, ".*", REGEX)
            .on_hover_text("Regex: the text is a regular expression")
            .changed()
        {
            sa.mode = if regex {
                SearchMode::Regex
            } else {
                SearchMode::Plain
            };
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if running {
                stop = kit::small_button(ui, None, STOP)
                    .on_hover_text("Stop searching (the matches found so far stay)")
                    .clicked();
            } else {
                run |= kit::primary(ui, Some(kit::Icon::Search), SEARCH_BUTTON).clicked();
            }
        });
    });
    // As in a tab's search bar: changing an option runs a search made before again.
    if before != (sa.mode, sa.match_case, sa.whole_word) && sa.ran().is_some() {
        run = true;
    }
    (run && !sa.text.is_empty(), stop)
}

/// "128 matching cells in 3 of 4 files", the error, and what wasn't searched.
fn summary(
    ui: &mut egui::Ui,
    t: &theme::Tokens,
    sa: &SearchAll,
    files: &[OpenFile],
    compares: usize,
) {
    if let Some(e) = &sa.error {
        ui.label(RichText::new(e).color(t.error));
        return;
    }
    if files.is_empty() {
        ui.weak("No files are open. Open files to search them together.");
        return;
    }
    let Some(_) = sa.ran() else {
        ui.weak("Searches every open file tab at once. Each tab then shows its own matches.");
        return;
    };
    let total: u64 = files.iter().map(|f| sa.count(f)).sum();
    let with = files.iter().filter(|f| sa.count(f) > 0).count();
    let so_far = if sa.is_running(files) { " so far" } else { "" };
    let n = files.len();
    let of = if n == 1 {
        "file".to_owned()
    } else {
        format!("{n} files")
    };
    let text = match total {
        0 if so_far.is_empty() => format!("No matches in {of}"),
        0 => "Searching…".to_owned(),
        1 => format!("1 matching cell in 1 of {of}{so_far}"),
        _ => format!(
            "{} matching cells in {with} of {of}{so_far}",
            format_count(total)
        ),
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(text).color(t.text));
        if !sa.is_current() && !sa.text.is_empty() {
            ui.weak("· Press Enter to search again");
        }
    });
    if compares > 0 {
        ui.weak("Comparison tabs aren't searched.");
    }
}

/// One line of the list: a file's header, or one of its matches.
enum Line {
    Header(usize),
    Hit(usize, usize),
}

/// The list, grouped by file (only the lines on screen are read).
fn list(ui: &mut egui::Ui, t: &theme::Tokens, app: &RowrayApp) -> Option<Pick> {
    let sa = &app.search_all;
    sa.ran()?;
    let lines: Vec<usize> = app
        .files
        .iter()
        .map(|f| {
            let hits = match sa.status(f) {
                FileStatus::Running(_) | FileStatus::Done | FileStatus::Stopped
                    if !sa.collapsed.contains(&f.id) =>
                {
                    f.grid.search.results().map_or(0, |r| r.hits.len())
                }
                _ => 0,
            };
            1 + hits
        })
        .collect();
    let total: usize = lines.iter().sum();
    let line_at = |mut n: usize| -> Option<Line> {
        for (i, &k) in lines.iter().enumerate() {
            if n < k {
                return Some(if n == 0 {
                    Line::Header(i)
                } else {
                    Line::Hit(i, n - 1)
                });
            }
            n -= k;
        }
        None
    };
    let mut picked = None;
    egui::ScrollArea::vertical()
        .id_salt("search-all-list")
        .auto_shrink([false, false])
        .show_rows(ui, LINE, total, |ui, range| {
            for n in range {
                match line_at(n) {
                    Some(Line::Header(i)) => {
                        if header(ui, t, sa, &app.files[i]).clicked() {
                            picked = Some(Pick::Fold(app.files[i].id));
                        }
                    }
                    Some(Line::Hit(i, k)) => {
                        if hit(ui, t, app, &app.files[i], k) {
                            picked = Some(Pick::Hit(i, k));
                        }
                    }
                    None => break,
                }
            }
        });
    picked
}

/// `▾ orders.csv   97 matching cells · status` (the arrow is drawn: the fonts lack ▾ ▸).
/// A click folds or unfolds the file.
fn header(ui: &mut egui::Ui, t: &theme::Tokens, sa: &SearchAll, file: &OpenFile) -> egui::Response {
    let folded = sa.collapsed.contains(&file.id);
    let font = egui::FontId::proportional(12.5);
    let mut job = LayoutJob::default();
    job.append(
        &format!("{}   ", file.name),
        ARROW_ROOM,
        TextFormat::simple(egui::FontId::new(12.5, crate::fonts::bold_family()), t.text),
    );
    let count = sa.count(file);
    let status = sa.status(file);
    let mut notes: Vec<String> = Vec::new();
    match status {
        FileStatus::Running(f) => notes.push(format!("searching… {:.0} %", f * 100.0)),
        FileStatus::Waiting => notes.push("searching once the rows are counted…".to_owned()),
        FileStatus::Stopped => notes.push("stopped: not every row was searched".to_owned()),
        FileStatus::NotOpened => notes.push("couldn't be opened: not searched".to_owned()),
        FileStatus::NotSearched => {
            notes.push("not searched: opened later or searched for something else".to_owned());
        }
        FileStatus::Done => {}
    }
    if matches!(
        status,
        FileStatus::Running(_) | FileStatus::Done | FileStatus::Stopped
    ) {
        let what = if count == 1 {
            "matching cell"
        } else {
            "matching cells"
        };
        let text = if count == 0 {
            "no matches".to_owned()
        } else {
            format!("{} {what}", format_count(count))
        };
        job.append(&text, 0.0, TextFormat::simple(font.clone(), t.muted));
        if let Some(r) = file.grid.search.results()
            && r.is_capped()
        {
            notes.push(format!(
                "the list holds the first {}",
                format_count(r.hits.len() as u64)
            ));
        }
        if !file.grid.view.applied().is_empty() {
            notes.push("rows the filter shows only".to_owned());
        }
    }
    for n in notes {
        let warn =
            n.starts_with("stopped") || n.starts_with("couldn't") || n.starts_with("the list");
        job.append(" · ", 0.0, TextFormat::simple(font.clone(), t.muted));
        job.append(
            &n,
            0.0,
            TextFormat::simple(font.clone(), if warn { t.warn } else { t.muted }),
        );
    }
    let label = format!("{} {}", if folded { "Unfold" } else { "Fold" }, job.text);
    let resp = ui
        .add_sized(
            [ui.available_width(), LINE],
            egui::Button::selectable(false, job)
                .right_text("")
                .wrap_mode(egui::TextWrapMode::Truncate),
        )
        .on_hover_text(file.path.display().to_string());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    // A small filled triangle: ▸ folded, ▾ open.
    let c = egui::pos2(
        resp.rect.left() + ui.spacing().button_padding.x + ARROW_ROOM / 2.0 - 2.0,
        resp.rect.center().y,
    );
    let r = 3.5;
    let points = if folded {
        vec![
            c + egui::vec2(-r * 0.6, -r),
            c + egui::vec2(r * 0.8, 0.0),
            c + egui::vec2(-r * 0.6, r),
        ]
    } else {
        vec![
            c + egui::vec2(-r, -r * 0.6),
            c + egui::vec2(r, -r * 0.6),
            c + egui::vec2(0.0, r * 0.8),
        ]
    };
    ui.painter().add(egui::Shape::convex_polygon(
        points,
        t.muted,
        egui::Stroke::NONE,
    ));
    resp
}

/// Room before a file's name for its fold arrow.
const ARROW_ROOM: f32 = 14.0;

/// One matching cell of `file`, indented under its header. Returns `true` when clicked.
fn hit(ui: &mut egui::Ui, t: &theme::Tokens, app: &RowrayApp, file: &OpenFile, k: usize) -> bool {
    let (Some(r), Some((source, index))) = (file.grid.search.results(), ready(&file.state)) else {
        return false;
    };
    let Some(cell) = r.hits.get(k) else {
        return false;
    };
    let file_row = file.grid.view.file_row(cell.row);
    let raw = index
        .row_range(file_row)
        .and_then(|x| source.bytes().get(x))
        .unwrap_or(&[]);
    let mut record = Record::default();
    FieldParser::new(source.dialect().delimiter)
        .parse(&raw[..raw.len().min(MAX_ROW_BYTES)], &mut record);
    let name = file.grid.columns().map_or("", |c| c.name(cell.field));
    let job = hit_line(
        t,
        file_row,
        name,
        cell.field,
        record.get(cell.field).unwrap_or(&[]),
        &r.matcher,
    );
    let current = app.active == Some(file.id) && r.current == Some(k);
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        ui.add_sized(
            [ui.available_width(), LINE],
            egui::Button::selectable(current, job)
                .right_text("")
                .wrap_mode(egui::TextWrapMode::Truncate),
        )
        .clicked()
    })
    .inner
}
