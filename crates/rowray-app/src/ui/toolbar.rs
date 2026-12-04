//! Toolbar: sidebar toggle, Open, detection overrides of the shown file, theme.

use eframe::egui;
use rowray_core::{DELIMITERS, OpenOptions, TextEncoding};

use crate::app::{Action, RowrayApp};
use crate::open_file::OpenFile;
use crate::settings::ThemeChoice;
use crate::ui::delimiter_name;

/// Label of the Open button.
pub const OPEN_LABEL: &str = "Open…";

pub(super) fn draw(ui: &mut egui::Ui, app: &RowrayApp, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        if ui
            .selectable_label(app.settings.sidebar_visible, "Sidebar")
            .on_hover_text("Show or hide the sidebar")
            .clicked()
        {
            actions.push(Action::ToggleSidebar);
        }
        if ui
            .button(OPEN_LABEL)
            .on_hover_text(format!(
                "Open a CSV file ({})",
                ui.ctx().format_shortcut(&egui::KeyboardShortcut::new(
                    egui::Modifiers::COMMAND,
                    egui::Key::O
                ))
            ))
            .clicked()
        {
            actions.push(Action::OpenDialog);
        }
        if let Some(file) = app.active_file() {
            ui.separator();
            overrides(ui, file, actions);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            theme_menu(ui, app.settings.theme, actions);
        });
    });
}

/// Delimiter, encoding and header: the detected (or chosen) value is shown; "Auto" goes
/// back to detection. A change opens the file again.
fn overrides(ui: &mut egui::Ui, file: &OpenFile, actions: &mut Vec<Action>) {
    let source = file.state.source();
    let opts = &file.options;
    let id = file.id;
    let set = |actions: &mut Vec<Action>, f: &dyn Fn(&mut OpenOptions)| {
        let mut o = opts.clone();
        f(&mut o);
        actions.push(Action::SetOptions(id, o));
    };

    let shown = |chosen: bool, value: String| {
        if chosen {
            value
        } else {
            format!("{value} (auto)")
        }
    };

    let label = ui.label("Delimiter");
    let current = source.map(|s| s.dialect().delimiter);
    let text = current.map_or_else(
        || "Auto".to_owned(),
        |d| shown(opts.delimiter.is_some(), delimiter_name(d)),
    );
    egui::ComboBox::from_id_salt(("delimiter", id))
        .selected_text(text)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(opts.delimiter.is_none(), "Auto")
                .clicked()
            {
                set(actions, &|o| o.delimiter = None);
            }
            for d in DELIMITERS {
                if ui
                    .selectable_label(opts.delimiter == Some(d), delimiter_name(d))
                    .clicked()
                {
                    set(actions, &|o| o.delimiter = Some(d));
                }
            }
        })
        .response
        .labelled_by(label.id);

    let label = ui.label("Encoding");
    let current = source.map(|s| s.encoding());
    let text = current.map_or_else(
        || "Auto".to_owned(),
        |e| shown(opts.encoding.is_some(), e.name().to_owned()),
    );
    egui::ComboBox::from_id_salt(("encoding", id))
        .selected_text(text)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(opts.encoding.is_none(), "Auto")
                .clicked()
            {
                set(actions, &|o| o.encoding = None);
            }
            for e in TextEncoding::ALL {
                if ui
                    .selectable_label(opts.encoding == Some(e), e.name())
                    .clicked()
                {
                    set(actions, &|o| o.encoding = Some(e));
                }
            }
        })
        .response
        .labelled_by(label.id);

    let mut header = source.map_or(opts.has_header.unwrap_or(true), |s| s.dialect().has_header);
    let tip = if opts.has_header.is_some() {
        "First row holds the column names (your choice)"
    } else {
        "First row holds the column names (detected)"
    };
    if ui
        .add_enabled(
            source.is_some(),
            egui::Checkbox::new(&mut header, "Header row"),
        )
        .on_hover_text(tip)
        .changed()
    {
        set(actions, &|o| o.has_header = Some(header));
    }
}

fn theme_menu(ui: &mut egui::Ui, current: ThemeChoice, actions: &mut Vec<Action>) {
    let combo = egui::ComboBox::from_id_salt("theme")
        .selected_text(current.label())
        .show_ui(ui, |ui| {
            for choice in ThemeChoice::ALL {
                if ui
                    .selectable_label(current == choice, choice.label())
                    .clicked()
                {
                    actions.push(Action::SetTheme(choice));
                }
            }
        })
        .response;
    let label = ui.label("Theme");
    combo.labelled_by(label.id);
}
