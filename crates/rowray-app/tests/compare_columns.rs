//! UI tests of the difference table's column widths (backlog I-003): a changed column is
//! wide enough for its old and new values (One table), dragging a header's right edge
//! resizes the column, and double-clicking it fits the column again.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{self, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::ui::compare::{COMPARE_BUTTON, RESIZE_COLUMN};
use rowray_app::{Action, AppConfig, RowrayApp};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("rowray-cmpcols-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Steps until `done` holds (60 s at most).
fn wait(h: &mut Harness<'_, RowrayApp>, what: &str, done: impl Fn(&RowrayApp) -> bool) {
    let start = Instant::now();
    while !done(h.state()) {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "timed out: {what}"
        );
        h.step();
        std::thread::sleep(Duration::from_millis(2));
    }
    h.run_steps(2);
}

/// The results of comparing `a` and `b` by their first column.
fn compared(a: &Path, b: &Path) -> Harness<'static, RowrayApp> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        // Real frames, so two clicks fall within egui's double-click time.
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(AppConfig::default()),
        );
    let ctx = h.ctx.clone();
    h.state_mut().apply(
        &ctx,
        Action::NewCompare(Some(a.to_path_buf()), Some(b.to_path_buf())),
    );
    wait(&mut h, "files ready", |app| {
        app.compares[0].ready().is_some()
    });
    h.state_mut().compares[0].setup.keys = vec![0];
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Button, COMPARE_BUTTON)
        .click();
    wait(&mut h, "compared", |app| app.compares[0].done.is_some());
    h
}

fn widths(h: &Harness<'_, RowrayApp>) -> Vec<f32> {
    h.state().compares[0].done.as_ref().unwrap().widths.clone()
}

fn press(h: &mut Harness<'_, RowrayApp>, pos: egui::Pos2, pressed: bool) {
    h.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    h.step();
}

/// `id,same,note`: `same` holds the same 24 characters in both files; `note` changes
/// from 20 characters to 24.
fn files(dir: &TempDir) -> (PathBuf, PathBuf) {
    let (a, b) = (dir.0.join("a.csv"), dir.0.join("b.csv"));
    let same = "abcdefghijklmnopqrstuvwx";
    std::fs::write(&a, format!("id,same,note\n1,{same},REJECTED_BY_REVIEWER\n")).unwrap();
    std::fs::write(
        &b,
        format!("id,same,note\n1,{same},rejected by the reviewer\n"),
    )
    .unwrap();
    (a, b)
}

#[test]
fn a_changed_column_fits_old_and_new() {
    let dir = TempDir::new("fit");
    let (a, b) = files(&dir);
    let h = compared(&a, &b);
    let w = widths(&h);
    // Pairs: id, same, note. The changed note needs room for both values.
    assert_eq!(w.len(), 3);
    assert!(
        w[2] > w[1] * 1.5,
        "changed column {} not wider than unchanged {}",
        w[2],
        w[1]
    );
}

#[test]
fn dragging_a_header_edge_resizes_and_double_click_fits() {
    let dir = TempDir::new("drag");
    let (a, b) = files(&dir);
    let mut h = compared(&a, &b);
    let before = widths(&h);
    let grip = h
        .get_by_label(&format!("{RESIZE_COLUMN} 2"))
        .rect()
        .center();
    h.event(egui::Event::PointerMoved(grip));
    h.step();
    press(&mut h, grip, true);
    for dx in [10.0, 30.0, 60.0] {
        h.event(egui::Event::PointerMoved(grip + egui::vec2(dx, 0.0)));
        h.step();
    }
    press(&mut h, grip + egui::vec2(60.0, 0.0), false);
    h.run_steps(2);
    let after = widths(&h);
    assert!(
        (after[1] - (before[1] + 60.0)).abs() < 2.0,
        "dragged 60: {} -> {}",
        before[1],
        after[1]
    );
    assert_eq!(after[0], before[0]);
    assert_eq!(after[2], before[2]);

    // Double-click the moved edge: back to the fitted width.
    let grip = h
        .get_by_label(&format!("{RESIZE_COLUMN} 2"))
        .rect()
        .center();
    h.event(egui::Event::PointerMoved(grip));
    h.step();
    // Half a second first, or egui counts an earlier click and makes it a triple-click.
    h.run_steps(30);
    for pressed in [true, false, true, false] {
        press(&mut h, grip, pressed);
    }
    h.run_steps(2);
    assert!(
        (widths(&h)[1] - before[1]).abs() < 0.5,
        "double-click fits: {} vs {}",
        widths(&h)[1],
        before[1]
    );
}
