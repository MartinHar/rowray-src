// No console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use std::path::PathBuf;

use rowray_app::{APP_NAME, AppConfig, MIN_WINDOW_SIZE, RowrayApp, crash};

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> eframe::Result {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    // `rowray --crash-report <log>`: the dialog process started by the panic hook.
    if let Some(i) = args.iter().position(|a| a == crash::CRASH_REPORT_FLAG) {
        if let Some(log) = args.get(i + 1) {
            crash::run_dialog(std::path::Path::new(log));
        }
        return Ok(());
    }
    crash::install(
        rowray_app::settings::default_path().and_then(|p| p.parent().map(PathBuf::from)),
    );
    if args.iter().any(|a| a == crash::CRASH_TEST_FLAG) {
        panic!("crash test requested with {}", crash::CRASH_TEST_FLAG);
    }
    // `rowray [file…]`: every argument that isn't a flag is opened. macOS sends Finder's
    // "Open With" as an Apple Event instead (see `open_requests`).
    let files: Vec<PathBuf> = args
        .into_iter()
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
        .with_drag_and_drop(true)
        .with_icon(window_icon());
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

/// The app icon for the window, the Dock and the taskbar (256 px PNG from `assets/icon/`,
/// rendered by `tools/icon`).
fn window_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon/icon-256.png")).unwrap_or_else(
        |e| {
            // The PNG is generated and committed; a broken one only costs the icon.
            eprintln!("app icon: {e}");
            egui::IconData::default()
        },
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn window_icon_decodes() {
        let icon = super::window_icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    }
}
