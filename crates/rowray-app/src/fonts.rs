//! Fonts (Split Desk, DECISIONS 018): the system's own UI font, read at start from the
//! system's font folder and never bundled: San Francisco on macOS, Segoe UI on Windows,
//! with their monospace fonts. A [`BOLD`] family gives headings and header names a real
//! bold weight. Whatever is missing falls back to egui's built-in fonts, which the tests
//! always use (the same layout on every machine).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontTweak, RichText};
use eframe::epaint::text::VariationCoords;

/// Name of the bold family.
pub const BOLD: &str = "bold";

/// The bold family (the regular font where no bold face was found).
pub fn bold_family() -> FontFamily {
    FontFamily::Name(BOLD.into())
}

/// `text` in the bold family.
pub fn bold(text: impl Into<String>) -> RichText {
    RichText::new(text).family(bold_family())
}

/// egui's built-in fonts, with the bold family pointing at the regular font.
pub fn builtin() -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    let regular = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    defs.families.insert(bold_family(), regular);
    defs
}

/// The system's UI fonts in front of the built-in ones (which stay as fallbacks for
/// characters the system fonts lack). Reads a few megabytes: call it before the window
/// opens, not on the UI thread.
pub fn system() -> FontDefinitions {
    let mut defs = builtin();
    let Some(set) = SystemSet::find() else {
        return defs;
    };
    let read = |p: &Path| std::fs::read(p).ok().map(Arc::new);
    let Some(ui) = read(&set.ui) else {
        return defs;
    };
    // San Francisco is one variable font: its text optical size (as browsers pick at UI
    // sizes) and weight 600 for bold. Segoe UI has a separate semibold file.
    let regular = FontData::from_blob(ui.clone(), 0).tweak(FontTweak {
        coords: VariationCoords::new(set.coords(400.0)),
        ..FontTweak::default()
    });
    let bold = match set.bold.as_deref().and_then(read) {
        Some(b) => FontData::from_blob(b, 0),
        None if set.variable => FontData::from_blob(ui, 0).tweak(FontTweak {
            coords: VariationCoords::new(set.coords(600.0)),
            ..FontTweak::default()
        }),
        None => regular.clone(),
    };
    put(&mut defs, "system-ui", regular, &[FontFamily::Proportional]);
    put(&mut defs, "system-ui-bold", bold, &[bold_family()]);
    if let Some(mono) = set.mono.as_deref().and_then(read) {
        put(
            &mut defs,
            "system-mono",
            FontData::from_blob(mono, 0),
            &[FontFamily::Monospace],
        );
    }
    defs
}

/// Adds `data` as the first font of `families`.
fn put(defs: &mut FontDefinitions, name: &str, data: FontData, families: &[FontFamily]) {
    defs.font_data.insert(name.to_owned(), Arc::new(data));
    for f in families {
        defs.families
            .entry(f.clone())
            .or_default()
            .insert(0, name.to_owned());
    }
}

/// Where the system keeps its UI fonts.
struct SystemSet {
    ui: PathBuf,
    /// A separate bold (semibold) file.
    bold: Option<PathBuf>,
    mono: Option<PathBuf>,
    /// `ui` is a variable font with weight and optical-size axes.
    variable: bool,
}

impl SystemSet {
    fn find() -> Option<SystemSet> {
        let set = if cfg!(target_os = "macos") {
            let dir = Path::new("/System/Library/Fonts");
            SystemSet {
                ui: dir.join("SFNS.ttf"),
                bold: None,
                mono: Some(dir.join("SFNSMono.ttf")),
                variable: true,
            }
        } else if cfg!(windows) {
            let dir = PathBuf::from(std::env::var_os("WINDIR")?).join("Fonts");
            SystemSet {
                ui: dir.join("segoeui.ttf"),
                bold: Some(dir.join("seguisb.ttf")),
                mono: Some(dir.join("consola.ttf")),
                variable: false,
            }
        } else {
            return None;
        };
        set.ui.is_file().then_some(set)
    }

    /// Variation coordinates for `weight` (none for a static font).
    fn coords(&self, weight: f32) -> Vec<(&'static [u8; 4], f32)> {
        if self.variable {
            vec![(b"wght", weight), (b"opsz", 17.0)]
        } else {
            Vec::new()
        }
    }
}

/// Installs `defs` (the built-in fonts if `None`).
pub fn install(ctx: &egui::Context, defs: Option<&FontDefinitions>) {
    ctx.set_fonts(defs.cloned().unwrap_or_else(builtin));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bold_family_always_exists() {
        assert!(builtin().families.contains_key(&bold_family()));
        assert!(system().families.contains_key(&bold_family()));
    }

    #[test]
    fn system_fonts_come_first_and_built_in_ones_stay_as_fallbacks() {
        let defs = system();
        let built = builtin();
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let list = &defs.families[&family];
            for name in &built.families[&family] {
                assert!(list.contains(name), "{name} kept in {family:?}");
            }
        }
    }
}
