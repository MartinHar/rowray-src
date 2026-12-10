//! Rowray desktop app (egui): the window around the data.

pub mod accent;
mod app;
pub mod compare;
pub mod crash;
pub mod dialog;
pub mod fonts;
pub mod grid;
mod layouts;
pub mod open_file;
pub mod open_requests;
pub mod profiles;
pub mod save_flow;
pub mod search_all;
pub mod search_history;
pub mod settings;
pub mod theme;
pub mod ui;

pub use app::{Action, AppConfig, RowrayApp, recovery};
pub use ui::EMPTY_HINT;

/// Window title.
pub const APP_NAME: &str = "Rowray";
/// Smallest window size, in points.
pub const MIN_WINDOW_SIZE: [f32; 2] = [900.0, 600.0];
