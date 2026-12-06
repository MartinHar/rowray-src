//! Accent colours the user can pick in Settings (DECISIONS 027). Each accent is tuned for
//! the light and the dark theme so text and buttons keep their contrast (tested in
//! [`crate::theme`]).

use eframe::egui::Color32;

use crate::settings::AccentChoice;
use crate::theme::Tokens;

/// The tokens an accent sets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AccentColors {
    /// Focus, selection outline, progress, the main button.
    pub accent: Color32,
    /// Text on an accent background.
    pub on_accent: Color32,
    /// Selected row background.
    pub selected: Color32,
    /// Header of a selected column.
    pub selected_head: Color32,
}

/// The colours of `choice` in the light or dark theme; `None` for the layout's own.
pub fn colors(choice: AccentChoice, dark: bool) -> Option<AccentColors> {
    let c = Color32::from_rgb;
    let a = |accent, on_accent, selected, selected_head| {
        Some(AccentColors {
            accent,
            on_accent,
            selected,
            selected_head,
        })
    };
    match (choice, dark) {
        (AccentChoice::Default, _) => None,
        (AccentChoice::Blue, false) => a(
            c(0x00, 0x6a, 0xe0),
            c(0xff, 0xff, 0xff),
            c(0xd6, 0xe6, 0xfb),
            c(0xc4, 0xda, 0xf7),
        ),
        (AccentChoice::Blue, true) => a(
            c(0x4d, 0xa3, 0xff),
            c(0x0a, 0x18, 0x2b),
            c(0x1c, 0x37, 0x58),
            c(0x1f, 0x3d, 0x63),
        ),
        (AccentChoice::Purple, false) => a(
            c(0x7c, 0x3a, 0xed),
            c(0xff, 0xff, 0xff),
            c(0xed, 0xe4, 0xfd),
            c(0xdc, 0xcd, 0xfb),
        ),
        (AccentChoice::Purple, true) => a(
            c(0xa7, 0x8b, 0xfa),
            c(0x1a, 0x0f, 0x33),
            c(0x33, 0x28, 0x5a),
            c(0x3d, 0x2f, 0x6e),
        ),
        (AccentChoice::Pink, false) => a(
            c(0xc0, 0x26, 0x6d),
            c(0xff, 0xff, 0xff),
            c(0xfb, 0xe3, 0xee),
            c(0xf6, 0xc9, 0xdc),
        ),
        (AccentChoice::Pink, true) => a(
            c(0xf4, 0x72, 0xb6),
            c(0x2e, 0x0a, 0x1c),
            c(0x4a, 0x1f, 0x36),
            c(0x5a, 0x25, 0x41),
        ),
        (AccentChoice::Red, false) => a(
            c(0xc4, 0x2b, 0x1c),
            c(0xff, 0xff, 0xff),
            c(0xfb, 0xe2, 0xdf),
            c(0xf6, 0xc8, 0xc2),
        ),
        (AccentChoice::Red, true) => a(
            c(0xff, 0x8a, 0x80),
            c(0x2b, 0x0a, 0x08),
            c(0x4a, 0x20, 0x20),
            c(0x5a, 0x26, 0x26),
        ),
        (AccentChoice::Orange, false) => a(
            c(0xb5, 0x47, 0x08),
            c(0xff, 0xff, 0xff),
            c(0xfd, 0xeb, 0xd9),
            c(0xf9, 0xd6, 0xb3),
        ),
        (AccentChoice::Orange, true) => a(
            c(0xfb, 0x92, 0x3c),
            c(0x2b, 0x15, 0x03),
            c(0x45, 0x2c, 0x16),
            c(0x55, 0x36, 0x1a),
        ),
        (AccentChoice::Green, false) => a(
            c(0x15, 0x80, 0x3d),
            c(0xff, 0xff, 0xff),
            c(0xdc, 0xf3, 0xe4),
            c(0xbf, 0xe7, 0xcd),
        ),
        (AccentChoice::Green, true) => a(
            c(0x4a, 0xde, 0x80),
            c(0x0a, 0x26, 0x14),
            c(0x17, 0x3a, 0x26),
            c(0x1c, 0x47, 0x2e),
        ),
        (AccentChoice::Graphite, false) => a(
            c(0x4b, 0x55, 0x63),
            c(0xff, 0xff, 0xff),
            c(0xe5, 0xe7, 0xeb),
            c(0xd1, 0xd5, 0xdb),
        ),
        (AccentChoice::Graphite, true) => a(
            c(0xa1, 0xa1, 0xaa),
            c(0x18, 0x18, 0x1b),
            c(0x3a, 0x3a, 0x40),
            c(0x46, 0x46, 0x4d),
        ),
    }
}

impl Tokens {
    /// These tokens with `choice`'s accent (unchanged for [`AccentChoice::Default`]).
    pub fn with_accent(mut self, choice: AccentChoice) -> Tokens {
        if let Some(a) = colors(choice, self.dark) {
            self.accent = a.accent;
            self.on_accent = a.on_accent;
            self.selected = a.selected;
            self.selected_head = a.selected_head;
        }
        self
    }
}

/// The swatch colour of `choice` in the menu (the accent itself; the layout's own for
/// [`AccentChoice::Default`]).
pub fn swatch(choice: AccentChoice, layout_tokens: &Tokens) -> Color32 {
    colors(choice, layout_tokens.dark).map_or(layout_tokens.accent, |a| a.accent)
}
