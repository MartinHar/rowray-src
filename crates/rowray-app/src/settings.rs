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

/// Most recent files kept.
pub const MAX_RECENT: usize = 15;
/// Most searches kept in the history.
pub const MAX_SEARCH_HISTORY: usize = 20;
/// Longest search kept in the history, in characters.
pub const MAX_SEARCH_CHARS: usize = 500;
/// Sidebar width limits, in points.
pub const SIDEBAR_WIDTH: std::ops::RangeInclusive<f32> = 160.0..=480.0;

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

/// Everything the app saves. Never holds file contents.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Colour theme.
    pub theme: ThemeChoice,
    /// Recently opened files, newest first.
    pub recent_files: Vec<PathBuf>,
    /// The sidebar is shown.
    pub sidebar_visible: bool,
    /// Sidebar width in points.
    pub sidebar_width: f32,
    /// Recent searches, newest first (what the user typed, never file contents).
    pub search_history: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: ThemeChoice::System,
            recent_files: Vec::new(),
            sidebar_visible: true,
            sidebar_width: 220.0,
            search_history: Vec::new(),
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

    /// Puts `text` first in the search history (once), keeping at most
    /// [`MAX_SEARCH_HISTORY`]. Empty or very long text isn't kept.
    pub fn add_search(&mut self, text: &str) {
        if text.is_empty() || text.chars().count() > MAX_SEARCH_CHARS {
            return;
        }
        self.search_history.retain(|t| t != text);
        self.search_history.insert(0, text.to_owned());
        self.search_history.truncate(MAX_SEARCH_HISTORY);
    }

    /// Removes `path` from the recent list.
    pub fn remove_recent(&mut self, path: &Path) {
        self.recent_files.retain(|p| p != path);
    }

    /// Reads settings from JSON, field by field: anything unusable gets its default.
    pub fn from_json(text: &str) -> Settings {
        let mut s = Settings::default();
        let Ok(Value::Object(map)) = serde_json::from_str::<Value>(text) else {
            if !text.trim().is_empty() {
                tracing::warn!("settings: not a JSON object, using defaults");
            }
            return s;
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
        if let Some(Value::Array(items)) = map.get("search_history") {
            for item in items.iter().rev() {
                if let Value::String(t) = item {
                    s.add_search(t);
                }
            }
        }
        if let Some(v) = field::<bool>(&map, "sidebar_visible") {
            s.sidebar_visible = v;
        }
        if let Some(w) = field::<f32>(&map, "sidebar_width")
            && w.is_finite()
        {
            s.sidebar_width = w.clamp(*SIDEBAR_WIDTH.start(), *SIDEBAR_WIDTH.end());
        }
        s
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
    /// once at startup.
    pub fn load(&self) -> Settings {
        let Some(path) = &self.path else {
            return Settings::default();
        };
        match std::fs::read_to_string(path) {
            Ok(text) => Settings::from_json(&text),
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
            sidebar_visible: false,
            sidebar_width: 300.0,
            ..Settings::default()
        };
        s.add_recent(Path::new("/a.csv"));
        s.add_search("needle");
        s.add_search("(?i)^x$");
        assert_eq!(Settings::from_json(&s.to_json()), s);
    }

    #[test]
    fn search_history_is_newest_first_unique_and_capped() {
        let mut s = Settings::default();
        for i in 0..30 {
            s.add_search(&format!("q{i}"));
        }
        s.add_search("q12");
        s.add_search("");
        s.add_search(&"x".repeat(MAX_SEARCH_CHARS + 1));
        assert_eq!(s.search_history.len(), MAX_SEARCH_HISTORY);
        assert_eq!(s.search_history[..2], ["q12", "q29"]);
        assert_eq!(s.search_history.iter().filter(|t| *t == "q12").count(), 1);
        let back = Settings::from_json(r#"{"search_history":["a",3,"b","a",""]}"#);
        assert_eq!(back.search_history, ["a", "b"]);
    }

    #[test]
    fn bad_fields_fall_back_one_by_one() {
        let s = Settings::from_json(
            r#"{"theme":"purple","recent_files":["/a.csv",3,"","rel/x.csv","/a.csv","/b.csv"],
                "sidebar_visible":"yes","sidebar_width":99999}"#,
        );
        assert_eq!(s.theme, ThemeChoice::System);
        assert_eq!(
            s.recent_files,
            vec![PathBuf::from("/a.csv"), PathBuf::from("/b.csv")]
        );
        assert!(s.sidebar_visible);
        assert_eq!(s.sidebar_width, *SIDEBAR_WIDTH.end());
        assert_eq!(Settings::from_json("not json"), Settings::default());
        assert_eq!(Settings::from_json(""), Settings::default());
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
