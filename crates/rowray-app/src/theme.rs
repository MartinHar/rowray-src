//! Colours and spacing: a calm, native-feeling look in light and dark (architecture.md §8).
//! Widgets read colours with [`tokens`].

use eframe::egui::{self, Color32, CornerRadius, Stroke, Theme, ThemePreference, Visuals};

use crate::settings::ThemeChoice;

/// Corner radius of controls.
pub const ROUNDING: u8 = 6;

/// Colours of one theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    /// Dark theme.
    pub dark: bool,
    /// Main background (content).
    pub bg: Color32,
    /// Sidebar, toolbar and status bar.
    pub panel: Color32,
    /// Hovered row.
    pub hover: Color32,
    /// Lines between areas.
    pub line: Color32,
    /// Main text.
    pub text: Color32,
    /// Secondary text.
    pub muted: Color32,
    /// Focus, selection, progress.
    pub accent: Color32,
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
}

impl Tokens {
    /// The tokens of the light or dark theme.
    pub fn new(dark: bool) -> Tokens {
        if dark {
            Tokens {
                dark,
                bg: Color32::from_rgb(0x1e, 0x1f, 0x22),
                panel: Color32::from_rgb(0x26, 0x27, 0x2b),
                hover: Color32::from_rgb(0x30, 0x32, 0x37),
                line: Color32::from_rgb(0x3a, 0x3c, 0x42),
                text: Color32::from_rgb(0xe4, 0xe5, 0xe8),
                muted: Color32::from_rgb(0x9a, 0x9d, 0xa5),
                accent: Color32::from_rgb(0x4c, 0x9a, 0xff),
                selected: Color32::from_rgb(0x23, 0x3c, 0x5e),
                warn_bg: Color32::from_rgb(0x3d, 0x33, 0x1a),
                warn: Color32::from_rgb(0xf2, 0xc1, 0x4e),
                error: Color32::from_rgb(0xff, 0x7b, 0x72),
                match_bg: Color32::from_rgb(0x3a, 0x36, 0x18),
                match_current: Color32::from_rgb(0x59, 0x42, 0x06),
            }
        } else {
            Tokens {
                dark,
                bg: Color32::from_rgb(0xff, 0xff, 0xff),
                panel: Color32::from_rgb(0xf5, 0xf5, 0xf7),
                hover: Color32::from_rgb(0xe9, 0xe9, 0xed),
                line: Color32::from_rgb(0xdc, 0xdc, 0xe0),
                text: Color32::from_rgb(0x1d, 0x1d, 0x1f),
                muted: Color32::from_rgb(0x6e, 0x6e, 0x73),
                accent: Color32::from_rgb(0x00, 0x6a, 0xe0),
                selected: Color32::from_rgb(0xd6, 0xe6, 0xfb),
                warn_bg: Color32::from_rgb(0xfd, 0xf3, 0xd8),
                warn: Color32::from_rgb(0x8a, 0x5a, 0x00),
                error: Color32::from_rgb(0xc4, 0x2b, 0x1c),
                match_bg: Color32::from_rgb(0xff, 0xf1, 0xa8),
                match_current: Color32::from_rgb(0xff, 0xc8, 0x4a),
            }
        }
    }
}

/// The tokens for `ui`'s theme.
pub fn tokens(ui: &egui::Ui) -> Tokens {
    Tokens::new(ui.visuals().dark_mode)
}

/// Sets spacing and both themes' visuals (once, at startup).
pub fn install(ctx: &egui::Context) {
    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |style| {
            style.spacing.item_spacing = egui::vec2(8.0, 6.0);
            style.spacing.button_padding = egui::vec2(10.0, 4.0);
            style.spacing.interact_size.y = 26.0;
        });
        ctx.set_visuals_of(theme, visuals(&Tokens::new(theme == Theme::Dark)));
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
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_fill = t.panel;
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
    fn text_is_readable_in_both_themes() {
        for dark in [false, true] {
            let t = Tokens::new(dark);
            for bg in [
                t.bg,
                t.panel,
                t.hover,
                t.selected,
                t.match_bg,
                t.match_current,
            ] {
                assert!(contrast(t.text, bg) >= 7.0, "text on {bg:?}, dark {dark}");
                assert!(contrast(t.muted, bg) >= 3.0, "muted on {bg:?}, dark {dark}");
            }
            assert!(contrast(t.warn, t.warn_bg) >= 4.5, "warn, dark {dark}");
            assert!(contrast(t.error, t.bg) >= 4.5, "error, dark {dark}");
        }
    }
}
