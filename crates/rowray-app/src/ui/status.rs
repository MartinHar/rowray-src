//! Status bar: what the shown file is and how far its job got.

use eframe::egui;

use crate::app::RowrayApp;
use crate::open_file::FileState;
use crate::ui::{delimiter_name, format_bytes, format_count};

pub(super) fn draw(ui: &mut egui::Ui, app: &RowrayApp) {
    ui.horizontal(|ui| {
        let Some(file) = app.active_file() else {
            ui.weak("No file open");
            return;
        };
        let mut parts: Vec<String> = Vec::new();
        if let Some(source) = file.state.source() {
            let d = source.dialect();
            parts.push(format_bytes(source.file_len()));
            parts.push(source.encoding().name().to_owned());
            parts.push(delimiter_name(d.delimiter));
            if let Some(le) = d.line_ending {
                parts.push(le.name().to_owned());
            }
        }
        match &file.state {
            FileState::Opening => parts.push("opening…".to_owned()),
            FileState::Indexing { .. } => {
                let pct = file.progress().map_or(0.0, |(f, _)| f * 100.0);
                parts.push(format!("counting rows… {pct:.0} %"));
            }
            FileState::Ready { index, .. } => {
                parts.push(format!("{} rows", format_count(index.row_count())));
                parts.push(format!("{} columns", format_count(index.expected_fields())));
                let broken = index.broken().len() as u64;
                if broken > 0 {
                    parts.push(format!("{} broken", format_count(broken)));
                }
            }
            FileState::Failed { .. } => parts.push("couldn't open".to_owned()),
            FileState::Cancelled => parts.push("cancelled".to_owned()),
        }
        ui.weak(parts.join("  ·  "));
    });
}
