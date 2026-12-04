//! Files the operating system asks Rowray to open while it runs (macOS Finder "Open With"
//! or double-click). The OS side pushes paths here; the app takes them every frame and
//! opens them like any other file.
//!
//! Windows passes such files on the command line, which `main` handles.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};

use eframe::egui;

static QUEUE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static WAKE: OnceLock<egui::Context> = OnceLock::new();

/// Queues `paths` and wakes the UI (if it is running yet).
pub fn push(paths: impl IntoIterator<Item = PathBuf>) {
    QUEUE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(paths);
    if let Some(ctx) = WAKE.get() {
        ctx.request_repaint();
    }
}

/// Every frame: the paths queued since the last call.
pub fn take() -> Vec<PathBuf> {
    std::mem::take(&mut *QUEUE.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Lets [`push`] wake the UI from now on.
pub fn set_wake(ctx: &egui::Context) {
    let _ = WAKE.set(ctx.clone());
}
