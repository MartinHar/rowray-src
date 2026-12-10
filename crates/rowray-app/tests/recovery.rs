//! UI tests of step 22's crash recovery: edits are journaled in the recovery folder only;
//! a "killed" app (its state leaked, so nothing is cleaned up) is restored identically at
//! the next start; a cut-short last record is left out and counted; a file changed since
//! opens as a Save As copy; Discard, Save and the setting remove the journal.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use rowray_app::grid::edit::Change;
use rowray_app::open_file::{FileState, OpenFile};
use rowray_app::recovery::FileNow;
use rowray_app::ui::recovery::{DISCARD, OPEN_COPY, RESTORE};
use rowray_app::ui::save_prompt::SAVE;
use rowray_app::ui::{ChangeCounts, change_summary};
use rowray_app::{AppConfig, RowrayApp};
use rowray_core::edit::Edits;
use rowray_core::edit::journal::read_journal;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let p = std::env::temp_dir().join(format!(
            "rowray-recovery-{name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn recovery(&self) -> PathBuf {
        self.0.join("recovery")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const CSV: &[u8] = b"id,name,amount\r\n1,a,10\r\n2,b,20\r\n3,c,30\r\n";

fn harness(dir: &TempDir, files: Vec<PathBuf>) -> Harness<'static, RowrayApp> {
    let config = AppConfig {
        files,
        recovery_dir: Some(dir.recovery()),
        ..AppConfig::default()
    };
    Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .build_ui_state(
            |ui, app: &mut RowrayApp| app.show(ui),
            RowrayApp::new(config),
        )
}

fn wait_until(h: &mut Harness<'_, RowrayApp>, done: impl Fn(&Harness<'_, RowrayApp>) -> bool) {
    let start = Instant::now();
    while !done(h) {
        assert!(start.elapsed() < Duration::from_secs(20), "timed out");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_steps(2);
}

fn ready(h: &Harness<'_, RowrayApp>) -> bool {
    h.state()
        .files
        .first()
        .is_some_and(|f| matches!(f.state, FileState::Ready { .. }) && f.save.is_none())
}

fn file<'a>(h: &'a mut Harness<'_, RowrayApp>) -> &'a mut OpenFile {
    &mut h.state_mut().files[0]
}

/// Turns editing on once the file is ready and makes: a cell, a row added, a column added,
/// a column renamed (undone), a cell (undone and redone). Returns the edits made.
fn edit(h: &mut Harness<'_, RowrayApp>) -> Edits {
    wait_until(h, ready);
    h.key_press_modifiers(Modifiers::COMMAND, Key::E);
    h.run();
    let f = file(h);
    assert!(f.grid.edit.on);
    let FileState::Ready { source, index, .. } = &f.state else {
        unreachable!()
    };
    let (source, index) = (Arc::clone(source), Arc::clone(index));
    let e = &mut f.grid.edit;
    assert!(e.set_cells(&source, &index, [(0, 1, b"zz".to_vec())]));
    let change = Change {
        insert: Some((1, vec![b"7,g,70".to_vec().into_boxed_slice()])),
        cells: Vec::new(),
    };
    assert!(e.apply(&source, &index, change).is_some());
    assert!(e.insert_column(&source, &index, 2, "tag").is_some());
    assert!(e.rename_column(&source, &index, 0, "key").is_some());
    assert!(e.undo(&source, &index).is_some());
    assert!(e.set_cells(&source, &index, [(3, 2, b"t".to_vec())]));
    assert!(e.undo(&source, &index).is_some());
    assert!(e.redo(&source, &index).is_some());
    let edits = (**e.edits()).clone();
    h.run();
    edits
}

/// The journals in the recovery folder.
fn journals(dir: &TempDir) -> Vec<PathBuf> {
    std::fs::read_dir(dir.recovery())
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default()
}

/// Waits for the journal's records to be written (`n` of them).
fn wait_records(dir: &TempDir, n: usize) -> PathBuf {
    let start = Instant::now();
    loop {
        if let [j] = journals(dir).as_slice()
            && let Ok(bytes) = std::fs::read(j)
            && read_journal(&bytes).is_some_and(|r| r.records.len() == n)
        {
            return j.clone();
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "journal not written"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A crash: nothing is dropped, so nothing is cleaned up.
fn kill(h: Harness<'static, RowrayApp>) {
    std::mem::forget(h);
}

fn restored(h: &mut Harness<'_, RowrayApp>, button: &str) {
    wait_until(h, |h| h.state().recovery.current().is_some());
    h.get_by_label(button).click();
    h.run_steps(2);
    wait_until(h, |h| ready(h) && h.state().files[0].grid.edit.is_dirty());
}

#[test]
fn a_killed_app_restores_identical_edits_and_save_removes_the_journal() {
    let dir = TempDir::new("kill");
    let path = dir.file("t.csv", CSV);
    let mut h = harness(&dir, vec![path.clone()]);
    // Opening and not editing leaves no journal.
    wait_until(&mut h, ready);
    h.run_steps(3);
    assert!(journals(&dir).is_empty());
    let made = edit(&mut h);
    // 5 steps, 2 undos, 1 redo.
    let journal = wait_records(&dir, 8);
    // Only in the recovery folder, readable by the user alone.
    assert_eq!(journal.parent(), Some(dir.recovery().as_path()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&journal).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
    }
    kill(h);

    let mut h = harness(&dir, Vec::new());
    wait_until(&mut h, |h| h.state().recovery.current().is_some());
    h.get_by_label_contains("Restore unsaved changes to t.csv?");
    restored(&mut h, RESTORE);
    let f = &h.state().files[0];
    assert_eq!(**f.grid.edit.edits(), made);
    assert!(f.grid.edit.on && f.grid.edit.can_undo() && !f.grid.edit.save_as_only);
    let note = f.grid.edit.note.clone().unwrap_or_default();
    assert!(
        note.starts_with("Restored unsaved changes to t.csv"),
        "{note}"
    );
    assert!(!note.contains("left out"), "{note}");
    let names: Vec<String> = {
        let c = f.grid.columns().unwrap();
        (0..c.len()).map(|i| c.name(i).to_owned()).collect()
    };
    assert_eq!(names, ["id", "name", "tag", "amount"]);

    // Still journaled after the restore (rewritten, same records).
    wait_records(&dir, 8);

    // Save writes the edits and removes the journal.
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    h.get_all_by_label(SAVE).last().unwrap().click();
    h.step();
    wait_until(&mut h, ready);
    let saved = std::fs::read_to_string(&path).unwrap();
    assert_eq!(
        saved,
        "id,name,tag,amount\r\n1,zz,,10\r\n7,g,,70\r\n2,b,,20\r\n3,c,t,30\r\n"
    );
    assert!(!journal.exists());
}

#[test]
fn a_cut_short_last_record_is_left_out_and_counted() {
    let dir = TempDir::new("torn");
    let path = dir.file("t.csv", CSV);
    let mut h = harness(&dir, vec![path]);
    wait_until(&mut h, ready);
    h.key_press_modifiers(Modifiers::COMMAND, Key::E);
    h.run();
    let f = file(&mut h);
    let FileState::Ready { source, index, .. } = &f.state else {
        unreachable!()
    };
    let (source, index) = (Arc::clone(source), Arc::clone(index));
    let e = &mut f.grid.edit;
    assert!(e.set_cells(&source, &index, [(0, 1, b"first".to_vec())]));
    let first = (**e.edits()).clone();
    assert!(e.set_cells(&source, &index, [(1, 1, b"second".to_vec())]));
    h.run();
    let journal = wait_records(&dir, 2);
    kill(h);
    // The crash cut the last record short.
    let bytes = std::fs::read(&journal).unwrap();
    std::fs::write(&journal, &bytes[..bytes.len() - 3]).unwrap();

    let mut h = harness(&dir, Vec::new());
    wait_until(&mut h, |h| h.state().recovery.current().is_some());
    h.get_by_label_contains("cut short");
    restored(&mut h, RESTORE);
    let f = &h.state().files[0];
    assert_eq!(**f.grid.edit.edits(), first);
    let note = f.grid.edit.note.clone().unwrap_or_default();
    assert!(
        note.contains("1 damaged change at the end was left out"),
        "{note}"
    );
    // The journal now holds the whole record only.
    wait_records(&dir, 1);
}

#[test]
fn a_file_changed_since_opens_as_a_save_as_copy() {
    let dir = TempDir::new("changed");
    let path = dir.file("t.csv", CSV);
    let mut h = harness(&dir, vec![path.clone()]);
    let made = edit(&mut h);
    wait_records(&dir, 8);
    kill(h);
    // Same rows, another value and time.
    std::fs::write(&path, b"id,name,amount\r\n1,a,11\r\n2,b,20\r\n3,c,30\r\n").unwrap();
    let f = std::fs::File::options().write(true).open(&path).unwrap();
    f.set_modified(std::time::SystemTime::now() - Duration::from_secs(3600))
        .unwrap();
    drop(f);

    let mut h = harness(&dir, Vec::new());
    wait_until(&mut h, |h| h.state().recovery.current().is_some());
    assert_eq!(h.state().recovery.current().unwrap().now, FileNow::Changed);
    assert!(h.query_by_label(RESTORE).is_none());
    restored(&mut h, OPEN_COPY);
    let f = &h.state().files[0];
    // The same changes, on the file as it is now (its new amount 11 kept on row 1).
    let summary = |e: &Edits| change_summary(&ChangeCounts::of(e));
    assert_eq!(summary(f.grid.edit.edits()), summary(&made));
    assert_eq!(f.grid.edit.edits().columns(), made.columns());
    let FileState::Ready { source, index, .. } = &f.state else {
        unreachable!()
    };
    let rows = f.grid.edit.rows(source, index);
    let mut record = rowray_core::Record::default();
    let mut parser = rowray_core::FieldParser::new(source.dialect().delimiter);
    rows.read(0, &mut parser, &mut record);
    assert_eq!(record.get(1), Some(&b"zz"[..]));
    assert_eq!(record.get(3), Some(&b"11"[..]));
    assert!(f.grid.edit.save_as_only);
    // Cmd+S goes to Save As (the test hook path), never over the file.
    let copy = dir.0.join("copy.csv");
    file(&mut h).grid.out.save_as_path = Some(copy.clone());
    h.key_press_modifiers(Modifiers::COMMAND, Key::S);
    h.run();
    let start = Instant::now();
    while !copy.exists() || h.state().files[0].save.is_some() {
        assert!(start.elapsed() < Duration::from_secs(20), "timed out");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"id,name,amount\r\n1,a,11\r\n2,b,20\r\n3,c,30\r\n"
    );
}

#[test]
fn discard_and_the_setting_remove_the_journal() {
    let dir = TempDir::new("discard");
    let path = dir.file("t.csv", CSV);
    let mut h = harness(&dir, vec![path.clone()]);
    edit(&mut h);
    let journal = wait_records(&dir, 8);
    kill(h);

    let mut h = harness(&dir, Vec::new());
    wait_until(&mut h, |h| h.state().recovery.current().is_some());
    h.get_by_label(DISCARD).click();
    h.run();
    assert!(h.state().recovery.current().is_none());
    assert!(!journal.exists());
    assert!(h.state().files.is_empty());
    drop(h);

    // With the setting off nothing is journaled; turning it off removes a journal.
    let mut h = harness(&dir, vec![path.clone()]);
    edit(&mut h);
    wait_records(&dir, 8);
    let ctx = h.ctx.clone();
    h.state_mut()
        .apply(&ctx, rowray_app::Action::ToggleKeepUnsaved);
    h.run_steps(3);
    wait_gone(&journal);
    assert!(!h.state().settings.keep_unsaved_edits);
    file(&mut h).grid.edit.clear();
    edit_again(&mut h);
    h.run_steps(5);
    std::thread::sleep(Duration::from_millis(50));
    assert!(journals(&dir).is_empty());
}

fn edit_again(h: &mut Harness<'_, RowrayApp>) {
    let f = file(h);
    let FileState::Ready { source, index, .. } = &f.state else {
        unreachable!()
    };
    let (source, index) = (Arc::clone(source), Arc::clone(index));
    assert!(
        f.grid
            .edit
            .set_cells(&source, &index, [(0, 0, b"9".to_vec())])
    );
}

fn wait_gone(p: &Path) {
    let start = Instant::now();
    while p.exists() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "journal not removed"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
