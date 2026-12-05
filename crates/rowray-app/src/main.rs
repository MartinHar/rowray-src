// No console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use std::path::PathBuf;

use rowray_app::{APP_NAME, AppConfig, MIN_WINDOW_SIZE, RowrayApp};

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> eframe::Result {
    // `rowray [file…]`: every argument that isn't a flag is opened. macOS sends Finder's
    // "Open With" as an Apple Event instead (see `open_requests`).
    let files: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .filter(|a| !a.to_string_lossy().starts_with("--"))
        .map(PathBuf::from)
        .collect();
    // Before the event loop: files of the launch itself arrive as the first Apple Event.
    rowray_app::open_requests::install();
    // Converted copies left by a Rowray that crashed or was killed. Off the UI thread; a
    // failure only means the files stay until the next start.
    let _ = std::thread::Builder::new()
        .name("temp-cleanup".into())
        .spawn(|| {
            let removed = rowray_core::cleanup_stale_temp_files();
            if removed > 0 {
                tracing::info!("removed {removed} stale temporary files");
            }
        });
    // The system's UI fonts, read before the window opens (a few megabytes).
    let config = AppConfig {
        fonts: Some(rowray_app::fonts::system()),
        ..AppConfig::with_files(files)
    };
    let viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_app_id("rowray")
        .with_inner_size([1200.0, 800.0])
        .with_min_inner_size(MIN_WINDOW_SIZE)
        .with_drag_and_drop(true);
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |_cc| Ok(Box::new(RowrayApp::new(config)))),
    )
}
