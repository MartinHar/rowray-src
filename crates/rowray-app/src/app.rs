//! The application state and what the user can do with it. Drawing is in [`crate::ui`];
//! widgets return [`Action`]s that are applied here after the frame's drawing.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use eframe::egui;
use rowray_core::OpenOptions;

use crate::dialog::OpenDialog;
use crate::open_file::{OpenEnv, OpenFile, canonical_key};
use crate::settings::{Settings, SettingsStore, ThemeChoice};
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
    /// Show or hide the sidebar.
    ToggleSidebar,
}

/// The application.
pub struct RowrayApp {
    /// Saved settings (theme, recent files, sidebar).
    pub settings: Settings,
    store: SettingsStore,
    /// Open files, in sidebar order.
    pub files: Vec<OpenFile>,
    /// Id of the file shown.
    pub active: Option<u64>,
    next_id: u64,
    pending: Vec<PathBuf>,
    dialog: Option<OpenDialog>,
    config: AppConfig,
    started: bool,
    focused: bool,
}

impl RowrayApp {
    /// A new app: loads the settings; the files of `config` open on the first frame.
    pub fn new(config: AppConfig) -> Self {
        let store = SettingsStore::new(config.settings_path.clone());
        let settings = store.load();
        RowrayApp {
            settings,
            store,
            files: Vec::new(),
            active: None,
            next_id: 1,
            pending: config.files.clone(),
            dialog: None,
            config,
            started: false,
            focused: true,
        }
    }

    /// The file shown, if any.
    pub fn active_file(&self) -> Option<&OpenFile> {
        let id = self.active?;
        self.files.iter().find(|f| f.id == id)
    }

    /// The settings store (tests flush it).
    pub fn store(&self) -> &SettingsStore {
        &self.store
    }

    /// Draws one frame and applies what the user did.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.started {
            self.started = true;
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

        ui::draw(ui, self, &mut actions);
        for action in actions {
            self.apply(&ctx, action);
        }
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
        ctx.input_mut(|i| {
            actions.extend(
                i.raw
                    .dropped_files
                    .drain(..)
                    .map(|f| Action::Open(f.path().to_path_buf())),
            );
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::O) {
                actions.push(Action::OpenDialog);
            }
            if i.consume_key(egui::Modifiers::COMMAND, egui::Key::W)
                && let Some(id) = self.active
            {
                actions.push(Action::Close(id));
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
                if self.files.iter().any(|f| f.id == id) {
                    self.active = Some(id);
                }
            }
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
            Action::ToggleSidebar => {
                self.settings.sidebar_visible = !self.settings.sidebar_visible;
                self.store.save(&self.settings);
            }
        }
        self.update_title(ctx);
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

    /// Closes a file: its job is cancelled and its mapping (and converted copy) is
    /// released once the worker has let go of it.
    fn close(&mut self, id: u64) {
        let Some(pos) = self.files.iter().position(|f| f.id == id) else {
            return;
        };
        self.files.remove(pos);
        if self.active == Some(id) {
            let next = pos.min(self.files.len().saturating_sub(1));
            self.active = self.files.get(next).map(|f| f.id);
        }
    }

    fn update_title(&self, ctx: &egui::Context) {
        let title = match self.active_file() {
            Some(f) => format!("{} — {}", f.name, crate::APP_NAME),
            None => crate::APP_NAME.to_owned(),
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
    }
}

impl eframe::App for RowrayApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    fn on_exit(&mut self) {
        self.store.flush();
    }
}
