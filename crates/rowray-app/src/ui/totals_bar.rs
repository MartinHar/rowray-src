//! The totals of the selection, at the right of the status bar: `Sum 1 234.50`, Count,
//! Numeric, Avg, Min, Max, Skipped (click a value to copy it, click Skipped to list the
//! cells left out), or the progress of the job with Stop. Laid out right to left in one
//! pass, so nothing moves for a frame when the text changes.

use std::time::{Duration, Instant};

use eframe::egui::{self, RichText, Sense};
use rowray_core::Totals;

use super::status::{MIXED_CURRENCIES, SKIPPED_LABEL, SUM_LABEL, TOTALS_CANCEL, pair};
use crate::grid::{GridState, TotalsStatus};
use crate::theme;
use crate::ui::{format_count, format_decimal};

/// How long "Copied" shows after a click.
const COPIED_FOR: Duration = Duration::from_millis(1500);

/// One thing in the totals, in reading order.
enum Item {
    /// A plain line of text, with a tooltip.
    Text(RichText, Option<String>),
    /// `label value`; a click copies `plain`.
    Value {
        label: String,
        shown: String,
        plain: String,
        tip: String,
    },
    /// The skipped cells (click lists them when there are any).
    Skipped(u64),
    Progress(f32),
    Stop,
    AddUpAgain,
    /// Left out for room (listed in the "+N" note).
    Hidden,
}

/// Which items go first when there's no room: higher goes first; 0 never goes.
fn priority(item: &Item) -> u8 {
    match item {
        Item::Value { label, .. } => match label.as_str() {
            "Numeric" => 2,
            "Average" => 3,
            "Min" | "Max" => 4,
            _ => 0,
        },
        _ => 0,
    }
}

/// About how wide `item` is drawn.
fn width(ui: &egui::Ui, item: &Item) -> f32 {
    let w = |text: String| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(text, egui::FontId::proportional(13.0), egui::Color32::WHITE)
                .size()
                .x
        })
    };
    match item {
        Item::Text(text, _) => w(text.text().to_owned()),
        Item::Value { label, shown, .. } => w(format!("{label} {shown}")),
        Item::Skipped(n) => w(format!("{SKIPPED_LABEL} {}", format_count(*n))),
        Item::Progress(_) => 80.0,
        Item::Stop => w(TOTALS_CANCEL.to_owned()) + 14.0,
        Item::AddUpAgain => w("Add up again".to_owned()) + 14.0,
        Item::Hidden => 0.0,
    }
}

/// What a click asked for.
enum Clicked {
    Copy(String),
    Skipped,
    Stop,
    Retry,
}

/// Draws the totals in at most `room` points; `ui` must lay out right to left. When they
/// don't fit, Max, Min, Average and Numeric are left out first (a "+N" note lists them);
/// Sum, Count, Skipped and the warnings always show.
pub(super) fn draw(ui: &mut egui::Ui, grid: &mut GridState, room: f32) {
    let mut items = items(ui, grid.totals.status());
    let t = theme::tokens(ui);
    let mut clicked = None;
    copied_note(ui);
    let gap = ui.spacing().item_spacing.x;
    let widths: Vec<f32> = items.iter().map(|i| width(ui, i) + gap).collect();
    let mut total: f32 = widths.iter().sum();
    let mut hidden: Vec<String> = Vec::new();
    let more_w = 40.0;
    for rank in [4, 3, 2] {
        if total <= room {
            break;
        }
        for k in (0..items.len()).rev() {
            if total > room - more_w && priority(&items[k]) == rank {
                total -= widths[k];
                if let Item::Value { label, shown, .. } = &items[k] {
                    hidden.insert(0, format!("{label} {shown}"));
                }
                items[k] = Item::Hidden;
            }
        }
    }
    if !hidden.is_empty() {
        let r = ui.label(RichText::new(format!("+{}", hidden.len())).color(t.muted));
        r.on_hover_text(format!("Not shown for lack of room: {}", hidden.join(", ")));
    }
    for item in items.into_iter().rev() {
        if let Some(c) = show(ui, &t, item) {
            clicked = Some(c);
        }
    }
    match clicked {
        Some(Clicked::Copy(text)) => {
            ui.ctx().copy_text(text);
            ui.data_mut(|d| d.insert_temp(copy_id(), Instant::now()));
        }
        Some(Clicked::Skipped) => grid.skipped_open = true,
        Some(Clicked::Stop) => grid.totals.cancel(),
        Some(Clicked::Retry) => grid.totals.retry(),
        None => {}
    }
}

/// Native Calm's status bar with fewer than two cells selected.
pub const SELECT_TO_ADD: &str = "Select cells to see totals";

fn items(ui: &egui::Ui, status: TotalsStatus) -> Vec<Item> {
    let t = theme::tokens(ui);
    match status {
        // Native Calm says what to do (mockup); Split Desk stays quiet.
        TotalsStatus::None
            if theme::layout(ui.ctx()) == crate::settings::LayoutChoice::NativeCalm =>
        {
            vec![Item::Text(
                RichText::new(SELECT_TO_ADD).size(12.0).color(t.muted),
                None,
            )]
        }
        TotalsStatus::None => Vec::new(),
        TotalsStatus::Waiting => vec![Item::Text(
            RichText::new("Totals once the rows are counted…").color(t.muted),
            None,
        )],
        TotalsStatus::Running(f) => vec![
            Item::Progress(f),
            Item::Text(
                RichText::new(format!("Adding up… {:.0} %", f * 100.0)).color(t.muted),
                None,
            ),
            Item::Stop,
        ],
        TotalsStatus::Cancelled => vec![
            Item::Text(RichText::new("Totals stopped").color(t.muted), None),
            Item::AddUpAgain,
        ],
        TotalsStatus::Done(totals) => done(&t, &totals),
    }
}

/// One total: `label value`; a click copies `plain` (the exact value, ungrouped).
pub(crate) struct Value {
    pub label: &'static str,
    pub shown: String,
    pub plain: String,
    pub tip: String,
}

/// The totals as values, in reading order: Sum (unless too large or nothing numeric),
/// Count, Numeric, then Average, Min and Max when there are numbers. The status bar and
/// the Native Calm inspector show the same list.
pub(crate) fn values(t: &Totals) -> Vec<Value> {
    let mut out = Vec::new();
    let value = |label: &'static str, shown: String, plain: String, tip: &str| Value {
        label,
        shown,
        plain,
        tip: tip.to_owned(),
    };
    if !t.overflow && t.numeric > 0 {
        let mut tip = String::from("Exact decimal sum of the numeric cells.");
        if t.percent > 0 {
            tip.push_str(&format!(
                "\nIncludes {} percent cells read as fractions (12% = 0.12).",
                format_count(t.percent)
            ));
        }
        out.push(value(
            SUM_LABEL,
            format_decimal(&t.sum),
            t.sum.to_string(),
            &tip,
        ));
    } else if !t.overflow {
        // Sum always shows: "—" says there was nothing to add.
        out.push(value(
            SUM_LABEL,
            "—".to_owned(),
            String::new(),
            "No numbers in the selection, so nothing to add.",
        ));
    }
    out.push(value(
        "Count",
        format_count(t.count),
        t.count.to_string(),
        &format!(
            "Non-empty cells. {} empty cells are not counted.",
            format_count(t.empty)
        ),
    ));
    out.push(value(
        "Numeric",
        format_count(t.numeric),
        t.numeric.to_string(),
        "Cells used in the sum.",
    ));
    if !t.overflow && t.numeric > 0 {
        if let Some(avg) = t.average() {
            out.push(value(
                "Average",
                format_decimal(&avg),
                avg.to_string(),
                "Sum ÷ numeric count, to 10 decimals.",
            ));
        }
        if let (Some(min), Some(max)) = (t.min, t.max) {
            out.push(value(
                "Min",
                format_decimal(&min),
                min.to_string(),
                "Smallest number.",
            ));
            out.push(value(
                "Max",
                format_decimal(&max),
                max.to_string(),
                "Largest number.",
            ));
        }
    }
    out
}

/// The warning shown instead of a sum that needs more than 28 digits.
pub(crate) const OVERFLOW_TEXT: &str = "Sum too large to add exactly";
pub(crate) const OVERFLOW_TIP: &str =
    "The sum needs more than 28 digits; no total is shown rather than a rounded one.";

fn done(tk: &theme::Tokens, t: &Totals) -> Vec<Item> {
    let mut out = Vec::new();
    if t.overflow {
        out.push(Item::Text(
            RichText::new(OVERFLOW_TEXT).color(tk.warn),
            Some(OVERFLOW_TIP.to_owned()),
        ));
    }
    out.extend(values(t).into_iter().map(|v| Item::Value {
        label: v.label.to_owned(),
        shown: v.shown,
        plain: v.plain,
        tip: v.tip,
    }));
    out.push(Item::Skipped(t.skipped));
    if t.missing > 0 {
        out.push(Item::Text(
            RichText::new(format!("{} missing fields", format_count(t.missing))).color(tk.muted),
            Some("Selected fields that broken rows don't have. Not counted.".to_owned()),
        ));
    }
    if t.mixed_currencies() {
        let codes: Vec<String> = t.currencies.iter().map(|(c, _)| c.to_string()).collect();
        let detail: Vec<String> = t
            .currencies
            .iter()
            .map(|(c, n)| format!("{c}: {} cells", format_count(*n)))
            .collect();
        out.push(Item::Text(
            RichText::new(format!("{MIXED_CURRENCIES}: {}", codes.join(", "))).color(tk.warn),
            Some(format!(
                "The sum adds amounts in different currencies.\n{}",
                detail.join("\n")
            )),
        ));
    }
    out
}

fn show(ui: &mut egui::Ui, t: &theme::Tokens, item: Item) -> Option<Clicked> {
    match item {
        Item::Text(text, tip) => {
            let r = ui.label(text);
            if let Some(tip) = tip {
                r.on_hover_text(tip);
            }
        }
        Item::Value {
            label,
            shown,
            plain,
            tip,
        } => {
            let job = pair(&shown, &format!("{label} "), t, false);
            let r = ui
                .add(egui::Label::new(job).sense(Sense::click()))
                .on_hover_text(format!("{tip}\nClick to copy {plain}"));
            if r.clicked() && !plain.is_empty() {
                return Some(Clicked::Copy(plain));
            }
        }
        Item::Skipped(n) => {
            let job = pair(&format_count(n), &format!("{SKIPPED_LABEL} "), t, false);
            let r = if n > 0 {
                let text = RichText::new(format!("{SKIPPED_LABEL} {}", format_count(n)))
                    .color(t.warn)
                    .underline();
                ui.add(egui::Label::new(text).sense(Sense::click()))
                    .on_hover_text(
                        "Cells that aren't numbers, left out of the sum. Click to list them.",
                    )
            } else {
                ui.add(egui::Label::new(job))
            };
            if n > 0 && r.clicked() {
                return Some(Clicked::Skipped);
            }
        }
        Item::Progress(f) => {
            ui.add(egui::ProgressBar::new(f).desired_width(80.0));
        }
        Item::Stop => {
            if super::kit::small_button(ui, None, TOTALS_CANCEL).clicked() {
                return Some(Clicked::Stop);
            }
        }
        Item::AddUpAgain => {
            if super::kit::small_button(ui, None, "Add up again").clicked() {
                return Some(Clicked::Retry);
            }
        }
        Item::Hidden => {}
    }
    None
}

fn copy_id() -> egui::Id {
    egui::Id::unique("status-copied")
}

/// "Copied" for a moment after a click (at the right end).
fn copied_note(ui: &mut egui::Ui) {
    let at: Option<Instant> = ui.data(|d| d.get_temp(copy_id()));
    if let Some(at) = at {
        let left = COPIED_FOR.saturating_sub(at.elapsed());
        if left.is_zero() {
            ui.data_mut(|d| d.remove::<Instant>(copy_id()));
        } else {
            ui.weak("Copied");
            ui.ctx().request_repaint_after(left);
        }
    }
}
