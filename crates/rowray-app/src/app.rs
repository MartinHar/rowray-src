//! The application state and what the user can do with it. Drawing is in [`crate::ui`];
//! widgets return [`Action`]s that are applied here after the frame's drawing.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use eframe::egui;
use rowray_core::OpenOptions;

use crate::compare::{CompareDoc, Which};
use crate::dialog::OpenDialog;
use crate::open_file::{OpenEnv, OpenFile, canonical_key};
use crate::profiles::ProfileEdit;
use crate::search_history::SearchHistory;
use crate::settings::{Settings, SettingsStore, ThemeChoice};
use crate::ui::debug_overlay::{self, FrameStats};
use crate::{open_requests, theme, ui};

/// Where the app keeps things, and test hooks. `Default` = in memory only.
#[derive(Debug, Clone, Default)]
pub struct AppConfig {
    /// Settings file; `None` keeps settings in memory only.
    pub settings_path: Option<PathBuf>,
    /// Folder for converted copies; `None` = the system temp folder.
    pub temp_dir: Option<PathBuf>,
    /// Files to open at start (command line).
    pub files: Vec<PathBuf>,
    /// Test hook: while set, every open job waits after its first rows.
    pub hold_indexing: Option<Arc<AtomicBool>>,
    /// Fonts to use (the system's, read before the window opens); `None`: the built-in
    /// fonts (tests).
    pub fonts: Option<egui::FontDefinitions>,
}

impl AppConfig {
    /// The real app: settings in the OS config folder, the given files opened.
    pub fn with_files(files: Vec<PathBuf>) -> Self {
        AppConfig {
            settings_path: crate::settings::default_path(),
            files,
            ..AppConfig::default()
        }
    }
}

/// Something the user asked for in this frame.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Show the Open dialog.
    OpenDialog,
    /// Open a file (or switch to it if it is open).
    Open(PathBuf),
    /// Show an open file.
    Select(u64),
    /// Show the Home tab.
    ShowHome,
    /// A new comparison of these files; a missing one is chosen in the Open dialog.
    NewCompare(Option<PathBuf>, Option<PathBuf>),
    /// Files dropped on a comparison tab.
    DropOnCompare(u64, Vec<PathBuf>),
    /// Show the next (or previous) tab, Home included, wrapping.
    CycleTab(bool),
    /// Close an open file.
    Close(u64),
    /// Stop opening or indexing.
    Cancel(u64),
    /// Open again with the same options (Reload, Retry).
    Reload(u64),
    /// Hide the "changed on disk" banner.
    DismissChange(u64),
    /// Open again with other detection overrides.
    SetOptions(u64, OpenOptions),
    /// Take a file off the Recent list.
    RemoveRecent(PathBuf),
    /// Empty the Recent list.
    ClearRecent,
    /// Change the theme.
    SetTheme(ThemeChoice),
    /// Show or hide the columns panel.
    ToggleColumns,
    /// Show spaces at the start and end of values as `·` (display only).
    ToggleSpaces,
    /// Save, rename or delete a comparison profile.
    Profile(ProfileEdit),
    /// A new comparison set up by the profile of this name; its files are chosen next.
    RunProfile(String),
    /// Show the About Rowray window.
    ShowAbout,
}

/// The application.
pub struct RowrayApp {
    /// Saved settings (theme, recent files, columns panel, column layouts).
    pub settings: Settings,
    store: SettingsStore,
    /// Recent searches, in memory only (never saved).
    pub search_history: SearchHistory,
    /// Open files, in tab order.
    pub files: Vec<OpenFile>,
    /// Comparison tabs (after the files).
    pub compares: Vec<CompareDoc>,
    /// Id of the file or comparison shown (`None`: the Home tab).
    pub active: Option<u64>,
    next_id: u64,
    pending: Vec<PathBuf>,
    dialog: Option<OpenDialog>,
    config: AppConfig,
    started: bool,
    focused: bool,
    /// Frame times for the debug overlay (Cmd/Ctrl+Shift+D).
    pub frame_stats: FrameStats,
    cpu_usage: Option<f32>,
    /// The window title last sent.
    title: String,
    /// The About Rowray window.
    pub about: crate::ui::about::About,
}

impl RowrayApp {
    /// A new app: loads the settings; the files of `config` open on the first frame.
    pub fn new(config: AppConfig) -> Self {
        let store = SettingsStore::new(config.settings_path.clone());
        let settings = store.load();
        RowrayApp {
            settings,
            store,
            search_history: SearchHistory::default(),
            files: Vec::new(),
            compares: Vec::new(),
            active: None,
            next_id: 1,
            pending: config.files.clone(),
            dialog: None,
            config,
            started: false,
            focused: true,
            frame_stats: FrameStats::default(),
            cpu_usage: None,
            title: String::new(),
            about: Default::default(),
        }
    }

    /// The file shown, if any.
    pub fn active_file(&self) -> Option<&OpenFile> {
        let id = self.active?;
        self.files.iter().find(|f| f.id == id)
    }

    /// The comparison shown, if any.
    pub fn active_compare(&self) -> Option<&CompareDoc> {
        let id = self.active?;
        self.compares.iter().find(|c| c.id == id)
    }

    /// Ids of every tab after Home, in order: files, then comparisons.
    pub fn tab_ids(&self) -> Vec<u64> {
        let files = self.files.iter().map(|f| f.id);
        files.chain(self.compares.iter().map(|c| c.id)).collect()
    }

    /// The settings store (tests flush it).
    pub fn store(&self) -> &SettingsStore {
        &self.store
    }

    /// Draws one frame and applies what the user did.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        let frame_start = Instant::now();
        let ctx = ui.ctx().clone();
        if !self.started {
            self.started = true;
            crate::fonts::install(&ctx, self.config.fonts.as_ref());
            theme::install(&ctx);
            theme::apply(&ctx, self.settings.theme);
            open_requests::set_wake(&ctx);
        }
        let mut actions: Vec<Action> = self.take_inputs(&ctx);

        let focused = ctx.input(|i| i.focused);
        let regained = focused && !self.focused;
        self.focused = focused;
        for file in &mut self.files {
            file.poll(regained);
            if file.take_opened() {
                self.settings.add_recent(&file.path);
                self.store.save(&self.settings);
            }
        }
        let open: Vec<PathBuf> = if self.compares.is_empty() {
            Vec::new()
        } else {
            self.files.iter().map(|f| f.path.clone()).collect()
        };
        for doc in &mut self.compares {
            for path in doc.poll(regained, &open) {
                self.settings.add_recent(&path);
                self.store.save(&self.settings);
            }
        }

        ui::draw(ui, self, &mut actions);
        self.take_search_history();
        self.take_grid_requests(&mut actions);
        self.sync_layouts(&ctx);
        for action in actions {
            self.apply(&ctx, action);
        }
        // Every frame: a comparison's files are named only once they open.
        self.update_title(&ctx);
        let lines = self.debug_lines();
        debug_overlay::show(&ctx, &mut self.frame_stats, &lines);
        let cpu_ms = self.cpu_usage.take().map(|s| s * 1000.0);
        self.frame_stats
            .record(frame_start.elapsed().as_secs_f32() * 1000.0, cpu_ms);
    }

    /// Takes searches made (and Clear history) from the grids into the in-memory history.
    fn take_search_history(&mut self) {
        for file in &mut self.files {
            let s = &mut file.grid.search;
            if std::mem::take(&mut s.history_clear) {
                self.search_history.clear();
            }
            if let Some(text) = s.history_add.take() {
                self.search_history.add(&text);
            }
        }
    }

    /// Toggles asked for from inside a grid (its toolbar), as actions.
    fn take_grid_requests(&mut self, actions: &mut Vec<Action>) {
        for file in &mut self.files {
            let r = std::mem::take(&mut file.grid.requests);
            if r.toggle_spaces {
                actions.push(Action::ToggleSpaces);
            }
            if r.toggle_columns {
                actions.push(Action::ToggleColumns);
            }
            if r.compare_with {
                actions.push(Action::NewCompare(Some(file.path.clone()), None));
            }
        }
    }

    /// Puts saved column layouts back and saves changed ones (see [`crate::layouts`]).
    fn sync_layouts(&mut self, ctx: &egui::Context) {
        let dragging = ctx.input(|i| i.pointer.any_down());
        if crate::layouts::sync(&mut self.files, &mut self.settings, dragging) {
            self.store.save(&self.settings);
        }
    }

    /// The full CPU time of the previous frame, from eframe (for the debug overlay).
    pub fn set_cpu_usage(&mut self, seconds: Option<f32>) {
        self.cpu_usage = seconds;
    }

    /// Grid numbers for the debug overlay (only while it is open; no cell values).
    fn debug_lines(&self) -> Vec<String> {
        if !self.frame_stats.open {
            return Vec::new();
        }
        let Some(file) = self.active_file() else {
            return vec!["No file".to_owned()];
        };
        let s = &file.grid.stats;
        vec![
            format!("First row on screen: {}", s.first_row + 1),
            format!("Rows parsed: {}", s.rows_parsed),
            format!("Columns drawn: {}", s.columns_drawn),
        ]
    }

    /// Files to open from the command line, the OS, the dialog, drag & drop; shortcuts.
    fn take_inputs(&mut self, ctx: &egui::Context) -> Vec<Action> {
        let mut actions: Vec<Action> = std::mem::take(&mut self.pending)
            .into_iter()
            .chain(open_requests::take())
            .map(Action::Open)
            .collect();
        if let Some(paths) = self.dialog.as_ref().and_then(OpenDialog::poll) {
            self.dialog = None;
            actions.extend(paths.into_iter().map(Action::Open));
        }
        let on_compare = self.active_compare().map(|c| c.id);
        let on_home = self.active.is_none();
        ctx.input_mut(|i| {
            let dropped: Vec<PathBuf> = i
                .raw
                .dropped_files
                .drain(..)
                .map(|f| f.path().to_path_buf())
                .collect();
            match (on_compare, on_home, dropped.as_slice()) {
                (_, _, []) => {}
                (Some(id), ..) => actions.push(Action::DropOnCompare(id, dropped)),
                // Two files dropped on Home: compare them.
                (None, true, [a, b]) => {
                    actions.push(Action::NewCompare(Some(a.clone()), Some(b.clone())));
                }
                _ => actions.extend(dropped.into_iter().map(Action::Open)),
            }
            if i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::D,
            ) {
                self.frame_stats.open = !self.frame_stats.open;
            }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::O) {
                actions.push(Action::OpenDialog);
            }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::W)
                && let Some(id) = self.active
            {
                actions.push(Action::Close(id));
            }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::Period) {
                actions.push(Action::ToggleSpaces);
            }
            // Shift first: a plain key also matches the key with Shift held.
            if i.consume_key(
                egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
                egui::Key::Tab,
            ) {
                actions.push(Action::CycleTab(false));
            }
            if i.consume_key(egui::Modifiers::CTRL, egui::Key::Tab) {
                actions.push(Action::CycleTab(true));
            }
            let tabs = self.tab_ids();
            for (n, key) in TAB_KEYS.iter().enumerate() {
                if i.consume_key(egui::Modifiers::COMMAND, *key)
                    && let Some(&id) = tabs.get(n)
                {
                    actions.push(Action::Select(id));
                }
            }
        });
        actions
    }

    fn env(&self, ctx: &egui::Context) -> OpenEnv {
        OpenEnv {
            ctx: ctx.clone(),
            temp_dir: self.config.temp_dir.clone(),
            hold: self.config.hold_indexing.clone(),
        }
    }

    fn file_mut(&mut self, id: u64) -> Option<&mut OpenFile> {
        self.files.iter_mut().find(|f| f.id == id)
    }

    /// Applies one action.
    pub fn apply(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::OpenDialog => {
                if self.dialog.is_none() {
                    self.dialog = OpenDialog::show(ctx);
                }
            }
            Action::Open(path) => self.open(ctx, &path),
            Action::Select(id) => {
                if self.tab_ids().contains(&id) {
                    self.active = Some(id);
                }
            }
            Action::ShowHome => self.active = None,
            Action::NewCompare(a, b) => {
                let id = self.next_id;
                self.next_id += 1;
                let mut doc = CompareDoc::new(id, a.as_deref(), b.as_deref(), self.env(ctx));
                if a.is_none() {
                    doc.choose(Which::A, ctx);
                } else if b.is_none() {
                    doc.choose(Which::B, ctx);
                }
                self.compares.push(doc);
                self.active = Some(id);
            }
            Action::DropOnCompare(id, paths) => {
                if let Some(doc) = self.compares.iter_mut().find(|c| c.id == id) {
                    doc.drop_files(&paths);
                }
            }
            Action::CycleTab(forward) => self.cycle_tab(forward),
            Action::Close(id) => self.close(id),
            Action::Cancel(id) => {
                if let Some(f) = self.file_mut(id) {
                    f.cancel();
                }
            }
            Action::Reload(id) => {
                if let Some(f) = self.file_mut(id) {
                    let options = f.options.clone();
                    f.reopen(options);
                }
            }
            Action::DismissChange(id) => {
                if let Some(f) = self.file_mut(id) {
                    f.dismiss_change();
                }
            }
            Action::SetOptions(id, options) => {
                if let Some(f) = self.file_mut(id) {
                    f.reopen(options);
                }
            }
            Action::RemoveRecent(path) => {
                self.settings.remove_recent(&path);
                self.store.save(&self.settings);
            }
            Action::ClearRecent => {
                self.settings.recent_files.clear();
                self.store.save(&self.settings);
            }
            Action::SetTheme(choice) => {
                self.settings.theme = choice;
                theme::apply(ctx, choice);
                self.store.save(&self.settings);
            }
            Action::ToggleColumns => {
                self.settings.columns_visible = !self.settings.columns_visible;
                self.store.save(&self.settings);
            }
            Action::ShowAbout => self.about.open = true,
            Action::ToggleSpaces => {
                self.settings.show_spaces = !self.settings.show_spaces;
                self.store.save(&self.settings);
            }
            Action::Profile(edit) => {
                match crate::profiles::edit(&mut self.settings.profiles, edit) {
                    Ok(()) => self.store.save(&self.settings),
                    Err(e) => tracing::warn!("profile not changed: {e}"),
                }
            }
            Action::RunProfile(name) => {
                let Some(p) = self
                    .settings
                    .profiles
                    .iter()
                    .find(|p| p.name == name)
                    .cloned()
                else {
                    return;
                };
                self.apply(ctx, Action::NewCompare(None, None));
                if let Some(doc) = self.compares.last_mut() {
                    doc.load_profile(p);
                }
            }
        }
    }

    fn open(&mut self, ctx: &egui::Context, path: &Path) {
        let key = canonical_key(path);
        if let Some(f) = self.files.iter().find(|f| f.key == key) {
            self.active = Some(f.id);
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        // Opened by its absolute path (as given, symlinks kept), so Recent and the
        // sidebar never hold a relative path that breaks from another folder.
        let shown = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let file = OpenFile::open(id, &shown, OpenOptions::default(), self.env(ctx));
        self.files.push(file);
        self.active = Some(id);
    }

    /// Home, then the files and comparisons, in tab order; wraps around.
    fn cycle_tab(&mut self, forward: bool) {
        // Tab 0 is Home, tab k is tab_ids()[k - 1].
        let tabs = self.tab_ids();
        let n = tabs.len() + 1;
        let now = self
            .active
            .and_then(|id| tabs.iter().position(|&t| t == id))
            .map_or(0, |p| p + 1);
        let next = if forward {
            (now + 1) % n
        } else {
            (now + n - 1) % n
        };
        self.active = next.checked_sub(1).map(|k| tabs[k]);
    }

    /// Closes a file: its job is cancelled and its mapping (and converted copy) is
    /// released once the worker has let go of it.
    fn close(&mut self, id: u64) {
        let tabs = self.tab_ids();
        let Some(pos) = tabs.iter().position(|&t| t == id) else {
            return;
        };
        self.files.retain(|f| f.id != id);
        self.compares.retain(|c| c.id != id);
        if self.active == Some(id) {
            let tabs = self.tab_ids();
            let next = pos.min(tabs.len().saturating_sub(1));
            self.active = tabs.get(next).copied();
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let title = match (self.active_file(), self.active_compare()) {
            (Some(f), _) => format!("{} — {}", f.name, crate::APP_NAME),
            (None, Some(c)) => format!("{} — {}", c.name(), crate::APP_NAME),
            (None, None) => crate::APP_NAME.to_owned(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}

/// Cmd/Ctrl+1…9 show the first nine files.
const TAB_KEYS: [egui::Key; 9] = [
    egui::Key::Num1,
    egui::Key::Num2,
    egui::Key::Num3,
    egui::Key::Num4,
    egui::Key::Num5,
    egui::Key::Num6,
    egui::Key::Num7,
    egui::Key::Num8,
    egui::Key::Num9,
];

impl eframe::App for RowrayApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.set_cpu_usage(frame.info().cpu_usage);
        self.show(ui);
        if self.frame_stats.open {
            // Keep measuring while the overlay is open.
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    fn on_exit(&mut self) {
        self.store.flush();
    }
}
