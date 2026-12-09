//! The app's tabs (cycle, close), the window title, and eframe's entry points.

use eframe::egui;

use super::RowrayApp;

impl RowrayApp {
    /// Home, then the files and comparisons, in tab order; wraps around.
    pub(super) fn cycle_tab(&mut self, forward: bool) {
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
    pub(super) fn close(&mut self, id: u64) {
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

    pub(super) fn update_title(&mut self, ctx: &egui::Context) {
        let title = match (self.active_file(), self.active_compare()) {
            (Some(f), _) => format!("{} — {}", f.window_title(), crate::APP_NAME),
            (None, Some(c)) => format!("{} — {}", c.name(), crate::APP_NAME),
            (None, None) => crate::APP_NAME.to_owned(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}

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
