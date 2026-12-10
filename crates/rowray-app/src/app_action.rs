//! What the user can ask for in a frame: widgets push [`Action`]s, applied by
//! [`RowrayApp::apply`](super::RowrayApp::apply) after the frame's drawing.

use std::path::PathBuf;

use rowray_core::OpenOptions;

use super::{EditAction, RecoveryAnswer};
use crate::profiles::ProfileEdit;
use crate::settings::{AccentChoice, LayoutChoice, ThemeChoice};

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
    /// Change the accent colour.
    SetAccent(AccentChoice),
    /// Show or hide the columns panel.
    ToggleColumns,
    /// Show spaces at the start and end of values as `·` (display only).
    ToggleSpaces,
    /// Journal unsaved edits for crash recovery, or stop (and remove the journals).
    ToggleKeepUnsaved,
    /// Save, rename or delete a comparison profile.
    Profile(ProfileEdit),
    /// A new comparison set up by the profile of this name; its files are chosen next.
    RunProfile(String),
    /// Show the About Rowray window.
    ShowAbout,
    /// Switch the window layout (DECISIONS 025).
    SetLayout(LayoutChoice),
    /// Native Calm: show or hide the sidebar.
    ToggleSidebar,
    /// Native Calm: show or hide the column inspector.
    ToggleInspector,
    /// Show the search in all open files window (Cmd/Ctrl+Shift+F).
    SearchAll,
    /// Edit or save file `id` (step 20).
    Edit(u64, EditAction),
    /// The answer to the crash recovery prompt (step 22).
    Recovery(RecoveryAnswer),
}
