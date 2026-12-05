//! Saved settings and recent files: one small JSON file in the OS config folder
//! (architecture.md §7).
//!
//! Loading never fails: a missing or unreadable file gives the defaults, and each field that
//! is missing, of the wrong type or out of range falls back to its default on its own.
//! Saving runs on a background thread and writes a temp file that is renamed over the old
//! one, so the UI thread never waits for the disk and a crash never leaves half a file.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::profiles::Profile;

/// Most recent files kept.
pub const MAX_RECENT: usize = 15;
/// Columns panel width limits, in points.
pub const COLUMNS_WIDTH: std::ops::RangeInclusive<f32> = 160.0..=420.0;
/// Files whose column layout is kept (most recently used first).
pub const MAX_LAYOUTS: usize = 50;
/// Files with more columns don't get their layout saved (keeps the settings file small).
pub const MAX_LAYOUT_COLUMNS: usize = 500;

/// Light, dark or follow the OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    /// Follow the OS setting.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

impl ThemeChoice {
    /// All choices, in menu order.
    pub const ALL: [ThemeChoice; 3] = [ThemeChoice::System, ThemeChoice::Light, ThemeChoice::Dark];

    /// Label in the UI.
    pub fn label(self) -> &'static str {
        match self {
            ThemeChoice::System => "System",
            ThemeChoice::Light => "Light",
            ThemeChoice::Dark => "Dark",
        }
    }
}

/// The column layout of one file: order, widths, hidden and frozen columns. Used again
/// only on a file at the same path whose header has the same hash and column count; no
/// header names are stored (DECISIONS 018).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedLayout {
    /// The file (absolute path).
    pub path: PathBuf,
    /// xxh3 hash of the header row.
    pub header: u64,
    /// Column ids, left to right (every id `0..order.len()` once).
    pub order: Vec<usize>,
    /// Hidden column ids.
    pub hidden: Vec<usize>,
    /// Frozen columns (visible positions from the left).
    pub frozen: usize,
    /// Width per column id.
    pub widths: Vec<f32>,
}

impl SavedLayout {
    /// `true` if the ids, widths and counts make sense (anything else is dropped on load).
    fn is_valid(&self) -> bool {
        let n = self.order.len();
        let mut seen = vec![false; n];
        let permutation = self
            .order
            .iter()
            .all(|&id| id < n && !std::mem::replace(&mut seen[id], true));
        n > 0
            && n <= MAX_LAYOUT_COLUMNS
            && permutation
            && self.path.is_absolute()
            && self.hidden.iter().all(|&id| id < n)
            && self.hidden.len() < n
            && self.widths.len() == n
            && self.widths.iter().all(|w| w.is_finite())
    }
}

/// Everything the app saves. Never holds file contents (profiles name columns by header), nor searches (they may be values
/// from a file; see [`crate::search_history`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Colour theme.
    pub theme: ThemeChoice,
    /// Recently opened files, newest first.
    pub recent_files: Vec<PathBuf>,
    /// The columns panel is shown.
    pub columns_visible: bool,
    /// Columns panel width in points.
    pub columns_width: f32,
    /// Spaces at the start and end of values are shown as `·` (display only).
    pub show_spaces: bool,
    /// Column layouts of recently used files, newest first.
    pub layouts: Vec<SavedLayout>,
    /// Saved comparison profiles, newest first (no paths, no cell values).
    pub profiles: Vec<Profile>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: ThemeChoice::System,
            recent_files: Vec::new(),
            columns_visible: true,
            columns_width: 210.0,
            show_spaces: false,
            layouts: Vec::new(),
            profiles: Vec::new(),
        }
    }
}

impl Settings {
    /// Puts `path` first in the recent list (once), keeping at most [`MAX_RECENT`].
    pub fn add_recent(&mut self, path: &Path) {
        self.recent_files.retain(|p| p != path);
        self.recent_files.insert(0, path.to_path_buf());
        self.recent_files.truncate(MAX_RECENT);
    }

    /// Removes `path` from the recent list.
    pub fn remove_recent(&mut self, path: &Path) {
        self.recent_files.retain(|p| p != path);
    }

    /// The saved layout of the file at `path` with this header, if any.
    pub fn layout(&self, path: &Path, header: u64, columns: usize) -> Option<&SavedLayout> {
        self.layouts
            .iter()
            .find(|l| l.path == path && l.header == header && l.order.len() == columns)
    }

    /// Keeps `layout` first (replacing the file's earlier one); at most [`MAX_LAYOUTS`].
    /// Returns `false` (and keeps nothing) for a layout that can't be saved.
    pub fn put_layout(&mut self, layout: SavedLayout) -> bool {
        if !layout.is_valid() {
            return false;
        }
        self.layouts.retain(|l| l.path != layout.path);
        self.layouts.insert(0, layout);
        self.layouts.truncate(MAX_LAYOUTS);
        true
    }

    /// Reads settings from JSON, field by field: anything unusable gets its default.
    pub fn from_json(text: &str) -> Settings {
        Settings::parse(text).0
    }

    /// [`from_json`](Self::from_json), and whether the text holds something no longer kept
    /// (a search history saved by an earlier build), so the file should be written again.
    fn parse(text: &str) -> (Settings, bool) {
        let mut s = Settings::default();
        let Ok(Value::Object(map)) = serde_json::from_str::<Value>(text) else {
            if !text.trim().is_empty() {
                tracing::warn!("settings: not a JSON object, using defaults");
            }
            return (s, false);
        };
        if let Some(theme) = field::<ThemeChoice>(&map, "theme") {
            s.theme = theme;
        }
        if let Some(Value::Array(items)) = map.get("recent_files") {
            for item in items {
                if let Value::String(p) = item
                    && Path::new(p).is_absolute()
                    && !s.recent_files.iter().any(|r| r.as_os_str() == p.as_str())
                    && s.recent_files.len() < MAX_RECENT
                {
                    s.recent_files.push(PathBuf::from(p));
                }
            }
        }
        if let Some(v) = field::<bool>(&map, "columns_visible") {
            s.columns_visible = v;
        }
        if let Some(w) = field::<f32>(&map, "columns_width")
            && w.is_finite()
        {
            s.columns_width = w.clamp(*COLUMNS_WIDTH.start(), *COLUMNS_WIDTH.end());
        }
        if let Some(v) = field::<bool>(&map, "show_spaces") {
            s.show_spaces = v;
        }
        if let Some(Value::Array(items)) = map.get("layouts") {
            for item in items {
                if let Ok(l) = serde_json::from_value::<SavedLayout>(item.clone())
                    && l.is_valid()
                    && !s.layouts.iter().any(|x| x.path == l.path)
                    && s.layouts.len() < MAX_LAYOUTS
                {
                    s.layouts.push(l);
                }
            }
        }
        if let Some(v) = map.get("profiles") {
            s.profiles = crate::profiles::from_json(v);
        }
        (s, map.contains_key("search_history"))
    }

    /// Pretty JSON.
    pub fn to_json(&self) -> String {
        // Serialising plain fields (enum, strings, bool, f32) can't fail; fall back to an
        // empty object anyway rather than panic.
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_owned())
    }
}

fn field<T: serde::de::DeserializeOwned>(map: &Map<String, Value>, key: &str) -> Option<T> {
    map.get(key)
        .and_then(|v| serde_json::from_value(v.clone()).ok())
}

/// `settings.json` in the OS config folder, or `None` if the folder is unknown.
pub fn default_path() -> Option<PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let dir = if cfg!(target_os = "macos") {
        env("HOME")?.join("Library/Application Support/io.github.martinhar.rowray")
    } else if cfg!(windows) {
        env("APPDATA")?
            .join("martinhar")
            .join("rowray")
            .join("config")
    } else {
        env("XDG_CONFIG_HOME")
            .filter(|p| p.is_absolute())
            .or_else(|| env("HOME").map(|h| h.join(".config")))?
            .join("rowray")
    };
    Some(dir.join("settings.json"))
}

enum SaveMsg {
    Write(String),
    Flush(Sender<()>),
}

/// Where settings are loaded from and saved to.
#[derive(Debug)]
pub struct SettingsStore {
    path: Option<PathBuf>,
    tx: Option<Sender<SaveMsg>>,
}

impl SettingsStore {
    /// A store at `path`; `None` keeps settings in memory only.
    pub fn new(path: Option<PathBuf>) -> Self {
        let tx = path.clone().and_then(|path| {
            let (tx, rx) = mpsc::channel::<SaveMsg>();
            let spawned = std::thread::Builder::new()
                .name("settings-saver".to_owned())
                .spawn(move || {
                    while let Ok(msg) = rx.recv() {
                        match msg {
                            SaveMsg::Write(text) => {
                                if let Err(e) = write_atomic(&path, &text) {
                                    tracing::warn!("settings: can't save {}: {e}", path.display());
                                }
                            }
                            SaveMsg::Flush(done) => {
                                let _ = done.send(());
                            }
                        }
                    }
                });
            match spawned {
                Ok(_) => Some(tx),
                Err(e) => {
                    tracing::warn!("settings: can't start the saver thread: {e}");
                    None
                }
            }
        });
        SettingsStore { path, tx }
    }

    /// The settings file, if any.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Reads the settings (defaults when the file is missing or broken). Small file, read
    /// once at startup. A search history left by an earlier build is removed from the file.
    pub fn load(&self) -> Settings {
        let Some(path) = &self.path else {
            return Settings::default();
        };
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let (settings, rewrite) = Settings::parse(&text);
                if rewrite {
                    self.save(&settings);
                }
                settings
            }
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!("settings: can't read {}: {e}", path.display());
                }
                Settings::default()
            }
        }
    }

    /// Saves in the background (in call order).
    pub fn save(&self, settings: &Settings) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(SaveMsg::Write(settings.to_json()));
        }
    }

    /// Waits until every earlier [`save`](Self::save) is on disk (tests, app exit).
    pub fn flush(&self) {
        if let Some(tx) = &self.tx {
            let (done_tx, done_rx) = mpsc::channel();
            if tx.send(SaveMsg::Flush(done_tx)).is_ok() {
                let _ = done_rx.recv();
            }
        }
    }
}

/// Writes `text` to a temp file next to `path` and renames it over `path`.
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut s = Settings {
            theme: ThemeChoice::Dark,
            columns_visible: false,
            columns_width: 300.0,
            show_spaces: true,
            ..Settings::default()
        };
        s.add_recent(Path::new("/a.csv"));
        assert!(s.put_layout(layout("/a.csv", 3)));
        assert_eq!(Settings::from_json(&s.to_json()), s);
    }

    #[test]
    fn old_search_history_is_removed_from_the_file() {
        let dir = std::env::temp_dir().join(format!(
            "rowray-settings-history-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let path = dir.join("settings.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            &path,
            r#"{"theme":"dark","search_history":["ACC-0001234","needle"]}"#,
        )
        .unwrap();
        let store = SettingsStore::new(Some(path.clone()));
        let s = store.load();
        assert_eq!(s.theme, ThemeChoice::Dark);
        store.flush();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("search_history") && !text.contains("ACC-0001234"));
        assert!(text.contains("dark"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bad_fields_fall_back_one_by_one() {
        let s = Settings::from_json(
            r#"{"theme":"purple","recent_files":["/a.csv",3,"","rel/x.csv","/a.csv","/b.csv"],
                "columns_visible":"yes","columns_width":99999,"show_spaces":1}"#,
        );
        assert_eq!(s.theme, ThemeChoice::System);
        assert_eq!(
            s.recent_files,
            vec![PathBuf::from("/a.csv"), PathBuf::from("/b.csv")]
        );
        assert!(s.columns_visible && !s.show_spaces);
        assert_eq!(s.columns_width, *COLUMNS_WIDTH.end());
        assert_eq!(Settings::from_json("not json"), Settings::default());
        assert_eq!(Settings::from_json(""), Settings::default());
    }

    fn layout(path: &str, n: usize) -> SavedLayout {
        SavedLayout {
            path: PathBuf::from(path),
            header: 42,
            order: (0..n).rev().collect(),
            hidden: vec![0],
            frozen: 1,
            widths: vec![80.0; n],
        }
    }

    #[test]
    fn layouts_are_checked_matched_and_capped() {
        let mut s = Settings::default();
        assert!(s.put_layout(layout("/a.csv", 3)));
        assert!(s.layout(Path::new("/a.csv"), 42, 3).is_some());
        // Another header hash or column count, or another file: no layout.
        assert!(s.layout(Path::new("/a.csv"), 43, 3).is_none());
        assert!(s.layout(Path::new("/a.csv"), 42, 4).is_none());
        assert!(s.layout(Path::new("/b.csv"), 42, 3).is_none());
        // Bad layouts are refused.
        let mut bad = layout("/a.csv", 3);
        bad.order = vec![0, 0, 1];
        assert!(!s.put_layout(bad));
        let mut bad = layout("/a.csv", 3);
        bad.hidden = vec![0, 1, 2];
        assert!(!s.put_layout(bad));
        assert!(!s.put_layout(layout("rel.csv", 3)));
        assert!(!s.put_layout(layout("/wide.csv", MAX_LAYOUT_COLUMNS + 1)));
        // Newest first, one per file, capped.
        for i in 0..(MAX_LAYOUTS + 5) {
            assert!(s.put_layout(layout(&format!("/f{i}.csv"), 2)));
        }
        assert!(s.put_layout(layout("/f3.csv", 4)));
        assert_eq!(s.layouts.len(), MAX_LAYOUTS);
        assert_eq!(s.layouts[0].path, PathBuf::from("/f3.csv"));
        assert_eq!(
            s.layouts
                .iter()
                .filter(|l| l.path.ends_with("f3.csv"))
                .count(),
            1
        );
        // Loading drops broken entries one by one.
        let json = r#"{"layouts":[{"path":"/x.csv","header":1,"order":[1,0],"hidden":[],"frozen":0,"widths":[50,60]},
            {"path":"/y.csv","header":1,"order":[0,5],"hidden":[],"frozen":0,"widths":[50,60]},
            {"nonsense":true}]}"#;
        let s = Settings::from_json(json);
        assert_eq!(s.layouts.len(), 1);
        assert_eq!(s.layouts[0].order, vec![1, 0]);
    }

    #[test]
    fn recent_is_newest_first_unique_and_capped() {
        let mut s = Settings::default();
        for i in 0..20 {
            s.add_recent(Path::new(&format!("/f{i}.csv")));
        }
        s.add_recent(Path::new("/f10.csv"));
        assert_eq!(s.recent_files.len(), MAX_RECENT);
        assert_eq!(s.recent_files[0], PathBuf::from("/f10.csv"));
        assert_eq!(s.recent_files[1], PathBuf::from("/f19.csv"));
        assert_eq!(
            s.recent_files
                .iter()
                .filter(|p| p.ends_with("f10.csv"))
                .count(),
            1
        );
        s.remove_recent(Path::new("/f10.csv"));
        assert_eq!(s.recent_files[0], PathBuf::from("/f19.csv"));
    }

    #[test]
    fn store_saves_and_loads() {
        let dir = std::env::temp_dir().join(format!(
            "rowray-settings-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let path = dir.join("nested/settings.json");
        let store = SettingsStore::new(Some(path.clone()));
        assert_eq!(store.load(), Settings::default());
        let s = Settings {
            theme: ThemeChoice::Light,
            ..Settings::default()
        };
        store.save(&s);
        store.flush();
        assert_eq!(SettingsStore::new(Some(path)).load(), s);
        let _ = std::fs::remove_dir_all(dir);
    }
}
