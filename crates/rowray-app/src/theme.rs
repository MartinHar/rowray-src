//! Colours and spacing: a calm, native-feeling look in light and dark (architecture.md §8).
//! Widgets read colours with [`tokens`].

use eframe::egui::{self, Color32, CornerRadius, Stroke, Theme, ThemePreference, Visuals};

use crate::settings::{AccentChoice, LayoutChoice, ThemeChoice};

/// Corner radius of controls.
pub const ROUNDING: u8 = 5;

/// Colours of one theme (Split Desk, DECISIONS 018; Native Calm, DECISIONS 025).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    /// Dark theme.
    pub dark: bool,
    /// Main background (content, the active tab).
    pub bg: Color32,
    /// Panels, toolbar, status bar, header row.
    pub panel: Color32,
    /// The tab bar behind the tabs.
    pub chrome: Color32,
    /// Hovered row or control.
    pub hover: Color32,
    /// Lines between areas.
    pub line: Color32,
    /// Lines between grid cells (fainter than [`line`](Self::line)).
    pub gline: Color32,
    /// Header row and row-number column.
    pub head: Color32,
    /// Every other row of the grid (Native Calm).
    pub zebra: Color32,
    /// Header of a selected column.
    pub selected_head: Color32,
    /// Outline of the current search match.
    pub match_ring: Color32,
    /// Main text.
    pub text: Color32,
    /// Secondary text.
    pub muted: Color32,
    /// Focus, selection, progress, the main button.
    pub accent: Color32,
    /// Text on an accent background.
    pub on_accent: Color32,
    /// Selected row background.
    pub selected: Color32,
    /// Banner background for "the file changed".
    pub warn_bg: Color32,
    /// Banner text / icon for warnings.
    pub warn: Color32,
    /// Error text.
    pub error: Color32,
    /// Background of a cell that matches the search.
    pub match_bg: Color32,
    /// Background of the current search match.
    pub match_current: Color32,
    /// Compare (step 12): added rows, background and text.
    pub added_bg: Color32,
    /// Compare: text of added rows.
    pub added: Color32,
    /// Compare: removed rows, background.
    pub removed_bg: Color32,
    /// Compare: text of removed rows.
    pub removed: Color32,
    /// Compare: changed cells, background.
    pub changed_bg: Color32,
    /// Compare: text and underline of changed cells.
    pub changed: Color32,
}

impl Tokens {
    /// The tokens of a layout's light or dark theme.
    pub fn of(layout: LayoutChoice, dark: bool) -> Tokens {
        match layout {
            LayoutChoice::SplitDesk => Tokens::new(dark),
            LayoutChoice::NativeCalm => Tokens::calm(dark),
        }
    }

    /// Native Calm: macOS greys and the system blue (DECISIONS 025).
    pub fn calm(dark: bool) -> Tokens {
        let c = Color32::from_rgb;
        if dark {
            Tokens {
                dark,
                bg: c(0x1e, 0x1e, 0x1f),
                panel: c(0x27, 0x27, 0x29),
                chrome: c(0x2c, 0x2c, 0x2e),
                hover: c(0x36, 0x36, 0x39),
                line: c(0x3d, 0x3d, 0x41),
                gline: c(0x2d, 0x2d, 0x30),
                head: c(0x25, 0x25, 0x27),
                zebra: c(0x22, 0x22, 0x24),
                selected_head: c(0x1f, 0x3d, 0x63),
                match_ring: c(0xf2, 0xc1, 0x4e),
                text: c(0xec, 0xec, 0xee),
                muted: c(0xa1, 0xa1, 0xa8),
                accent: c(0x4d, 0xa3, 0xff),
                on_accent: c(0x0a, 0x18, 0x2b),
                selected: c(0x1c, 0x37, 0x58),
                warn_bg: c(0x3d, 0x33, 0x1a),
                warn: c(0xf2, 0xc1, 0x4e),
                error: c(0xff, 0x8a, 0x80),
                match_bg: c(0x3a, 0x36, 0x18),
                match_current: c(0x59, 0x42, 0x06),
                added_bg: c(0x17, 0x30, 0x22),
                added: c(0x5f, 0xd3, 0x8d),
                removed_bg: c(0x3a, 0x1c, 0x1e),
                removed: c(0xff, 0x8a, 0x80),
                changed_bg: c(0x35, 0x2c, 0x14),
                changed: c(0xf0, 0xc4, 0x5a),
            }
        } else {
            Tokens {
                dark,
                bg: c(0xff, 0xff, 0xff),
                panel: c(0xf5, 0xf5, 0xf7),
                chrome: c(0xec, 0xec, 0xef),
                hover: c(0xeb, 0xeb, 0xef),
                line: c(0xdc, 0xdc, 0xe0),
                gline: c(0xec, 0xec, 0xef),
                head: c(0xf7, 0xf7, 0xf9),
                zebra: c(0xfb, 0xfb, 0xfc),
                selected_head: c(0xc4, 0xda, 0xf7),
                match_ring: c(0xb7, 0x7f, 0x00),
                text: c(0x1d, 0x1d, 0x1f),
                muted: c(0x63, 0x63, 0x68),
                accent: c(0x00, 0x6a, 0xe0),
                on_accent: c(0xff, 0xff, 0xff),
                selected: c(0xd6, 0xe6, 0xfb),
                warn_bg: c(0xfd, 0xf0, 0xd5),
                warn: c(0x7f, 0x52, 0x00),
                error: c(0xc4, 0x2b, 0x1c),
                match_bg: c(0xff, 0xf1, 0xa8),
                match_current: c(0xff, 0xc8, 0x4a),
                added_bg: c(0xe3, 0xf6, 0xe8),
                added: c(0x15, 0x6b, 0x2e),
                removed_bg: c(0xfd, 0xe8, 0xe8),
                removed: c(0xb0, 0x26, 0x18),
                changed_bg: c(0xff, 0xf4, 0xd6),
                changed: c(0x85, 0x55, 0x00),
            }
        }
    }

    /// The Split Desk tokens of the light or dark theme.
    pub fn new(dark: bool) -> Tokens {
        let c = Color32::from_rgb;
        if dark {
            Tokens {
                dark,
                bg: c(0x1b, 0x1b, 0x24),
                panel: c(0x23, 0x23, 0x2e),
                chrome: c(0x15, 0x15, 0x1c),
                hover: c(0x2e, 0x2e, 0x3b),
                line: c(0x3a, 0x3a, 0x4a),
                gline: c(0x2b, 0x2b, 0x38),
                head: c(0x21, 0x21, 0x2b),
                zebra: c(0x1b, 0x1b, 0x24),
                selected_head: c(0x3f, 0x3b, 0x74),
                match_ring: c(0xf2, 0xc1, 0x4e),
                text: c(0xe6, 0xe6, 0xee),
                muted: c(0x9d, 0x9d, 0xb0),
                accent: c(0x8b, 0x86, 0xf5),
                on_accent: c(0x14, 0x12, 0x2e),
                selected: c(0x34, 0x31, 0x5f),
                warn_bg: c(0x3d, 0x33, 0x1a),
                warn: c(0xf2, 0xc1, 0x4e),
                error: c(0xff, 0x8a, 0x8a),
                match_bg: c(0x3a, 0x36, 0x18),
                match_current: c(0x59, 0x42, 0x06),
                added_bg: c(0x17, 0x30, 0x22),
                added: c(0x5f, 0xd3, 0x8d),
                removed_bg: c(0x3a, 0x1c, 0x22),
                removed: c(0xff, 0x8a, 0x8a),
                changed_bg: c(0x35, 0x2c, 0x14),
                changed: c(0xf0, 0xc4, 0x5a),
            }
        } else {
            Tokens {
                dark,
                bg: c(0xff, 0xff, 0xff),
                panel: c(0xf3, 0xf3, 0xf7),
                chrome: c(0xe7, 0xe7, 0xef),
                hover: c(0xe9, 0xe9, 0xf1),
                line: c(0xd6, 0xd6, 0xe0),
                gline: c(0xeb, 0xeb, 0xf1),
                head: c(0xf6, 0xf6, 0xfa),
                zebra: c(0xff, 0xff, 0xff),
                selected_head: c(0xcf, 0xcc, 0xf6),
                match_ring: c(0xb7, 0x7f, 0x00),
                text: c(0x1b, 0x1b, 0x2b),
                muted: c(0x63, 0x63, 0x78),
                accent: c(0x43, 0x38, 0xca),
                on_accent: c(0xff, 0xff, 0xff),
                selected: c(0xe0, 0xde, 0xfb),
                warn_bg: c(0xfd, 0xf0, 0xd5),
                warn: c(0x7f, 0x52, 0x00),
                error: c(0xb4, 0x23, 0x2f),
                match_bg: c(0xff, 0xf1, 0xa8),
                match_current: c(0xff, 0xc8, 0x4a),
                added_bg: c(0xdc, 0xf5, 0xe5),
                added: c(0x11, 0x70, 0x3b),
                removed_bg: c(0xfd, 0xe4, 0xe6),
                removed: c(0xb4, 0x23, 0x2f),
                changed_bg: c(0xff, 0xf2, 0xcc),
                changed: c(0x8f, 0x5b, 0x00),
            }
        }
    }
}

/// The tokens for `ui`'s layout, accent and theme.
pub fn tokens(ui: &egui::Ui) -> Tokens {
    let (layout, accent) = palette(ui.ctx());
    Tokens::of(layout, ui.visuals().dark_mode).with_accent(accent)
}

/// The tokens outside any `Ui` (a window's frame), from the global style.
pub fn tokens_ctx(ctx: &egui::Context) -> Tokens {
    let (layout, accent) = palette(ctx);
    Tokens::of(layout, ctx.global_style().visuals.dark_mode).with_accent(accent)
}

fn palette_id() -> egui::Id {
    egui::Id::unique("rowray-window-palette")
}

/// The layout whose palette is in use.
pub fn layout(ctx: &egui::Context) -> LayoutChoice {
    palette(ctx).0
}

/// The layout and accent in use.
pub fn palette(ctx: &egui::Context) -> (LayoutChoice, AccentChoice) {
    ctx.data(|d| d.get_temp(palette_id())).unwrap_or_default()
}

/// Sets spacing and both themes' visuals for `layout` and `accent` (at startup and when
/// either changes).
pub fn install(ctx: &egui::Context, layout: LayoutChoice, accent: AccentChoice) {
    ctx.data_mut(|d| d.insert_temp(palette_id(), (layout, accent)));
    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |style| {
            style.spacing.item_spacing = egui::vec2(8.0, 6.0);
            style.spacing.button_padding = egui::vec2(10.0, 4.0);
            style.spacing.interact_size.y = 26.0;
            // Text is not selectable by default, as in native apps: hovering a label, a tab or
            // a button shows the arrow, not the text cursor. Text worth copying (an error,
            // the cell detail pane) opts in.
            style.interaction.selectable_labels = false;
            // Type sizes of the mockup: 13 body, 12.5 controls, 11.5 small.
            use egui::{FontFamily, FontId, TextStyle};
            let sizes = [
                (TextStyle::Body, FontId::new(13.0, FontFamily::Proportional)),
                (
                    TextStyle::Button,
                    FontId::new(12.5, FontFamily::Proportional),
                ),
                (
                    TextStyle::Small,
                    FontId::new(11.5, FontFamily::Proportional),
                ),
                (
                    TextStyle::Monospace,
                    FontId::new(12.5, FontFamily::Monospace),
                ),
                (
                    TextStyle::Heading,
                    FontId::new(22.0, crate::fonts::bold_family()),
                ),
            ];
            style.text_styles.extend(sizes);
        });
        ctx.set_visuals_of(
            theme,
            visuals(&Tokens::of(layout, theme == Theme::Dark).with_accent(accent)),
        );
    }
}

/// Switches the theme (applies on the next frame).
pub fn apply(ctx: &egui::Context, choice: ThemeChoice) {
    ctx.set_theme(match choice {
        ThemeChoice::System => ThemePreference::System,
        ThemeChoice::Dark => ThemePreference::Dark,
        ThemeChoice::Light => ThemePreference::Light,
    });
}

fn visuals(t: &Tokens) -> Visuals {
    let mut v = if t.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let r = CornerRadius::same(ROUNDING);
    v.weak_text_color = Some(t.muted);
    v.panel_fill = t.bg;
    v.window_fill = t.panel;
    v.window_stroke = Stroke::new(1.0, t.line);
    v.extreme_bg_color = t.bg;
    v.faint_bg_color = t.panel;
    v.hyperlink_color = t.accent;
    v.selection.bg_fill = t.selected;
    v.selection.stroke = Stroke::new(1.0, t.accent);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = r;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, t.line);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, t.text);
    // Buttons and fields have a thin border (Split Desk): a button never reads as text.
    v.widgets.inactive.weak_bg_fill = t.bg;
    v.widgets.inactive.bg_fill = t.bg;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, t.line);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, t.text);
    v.widgets.hovered.weak_bg_fill = t.hover;
    v.widgets.hovered.bg_fill = t.hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, t.line);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, t.text);
    v.widgets.active.weak_bg_fill = t.hover;
    v.widgets.active.fg_stroke = Stroke::new(1.0, t.text);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance contrast.
    fn contrast(a: Color32, b: Color32) -> f32 {
        fn lum(c: Color32) -> f32 {
            let ch = |x: u8| {
                let x = x as f32 / 255.0;
                if x <= 0.039_28 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
        }
        let (x, y) = (lum(a) + 0.05, lum(b) + 0.05);
        x.max(y) / x.min(y)
    }

    #[test]
    fn text_is_readable_in_both_themes_and_every_accent() {
        let palettes = [
            (LayoutChoice::SplitDesk, false),
            (LayoutChoice::SplitDesk, true),
            (LayoutChoice::NativeCalm, false),
            (LayoutChoice::NativeCalm, true),
        ]
        .into_iter()
        .flat_map(|p| AccentChoice::ALL.map(|a| (p, a)));
        for ((layout, dark), accent) in palettes {
            let t = Tokens::of(layout, dark).with_accent(accent);
            for bg in [
                t.bg,
                t.panel,
                t.hover,
                t.selected,
                t.match_bg,
                t.match_current,
                t.head,
                t.zebra,
                t.selected_head,
            ] {
                assert!(contrast(t.text, bg) >= 7.0, "text on {bg:?}, dark {dark}");
                assert!(contrast(t.muted, bg) >= 3.0, "muted on {bg:?}, dark {dark}");
            }
            assert!(contrast(t.warn, t.warn_bg) >= 4.5, "warn, dark {dark}");
            assert!(contrast(t.error, t.bg) >= 4.5, "error, dark {dark}");
            assert!(
                contrast(t.text, t.chrome) >= 7.0,
                "text on tab bar, dark {dark}"
            );
            assert!(
                contrast(t.muted, t.chrome) >= 3.0,
                "muted on tab bar, dark {dark}"
            );
            assert!(
                contrast(t.on_accent, t.accent) >= 4.5,
                "button, dark {dark}"
            );
            assert!(contrast(t.accent, t.bg) >= 4.5, "accent text, dark {dark}");
            for (ink, bg) in [
                (t.added, t.added_bg),
                (t.removed, t.removed_bg),
                (t.changed, t.changed_bg),
            ] {
                assert!(
                    contrast(ink, bg) >= 4.5,
                    "diff {ink:?} on {bg:?}, dark {dark}"
                );
                assert!(
                    contrast(t.text, bg) >= 7.0,
                    "text on diff {bg:?}, dark {dark}"
                );
            }
        }
    }
}
