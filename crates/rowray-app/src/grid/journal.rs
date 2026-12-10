//! The recovery journal of one file (step 22): each undo step, undo and redo is appended
//! to a private file in the app's data folder by a background thread, so the UI never
//! waits for the disk. The file is made on the first record (a file opened and never
//! edited leaves nothing behind) and removed on save, discard or close; a crash leaves it,
//! and the next start offers to restore it ([`crate::app_recovery`]).
//!
//! The format is [`rowray_core::edit::journal`]'s; the header is [`JournalMeta`] as JSON.
//! Cell values are written only to this file, never logged.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::time::{SystemTime, UNIX_EPOCH};

use rowray_core::edit::journal::{Record, encode_header, encode_record};
use rowray_core::{CsvSource, OpenOptions, RowIndex, TextEncoding};
use serde::{Deserialize, Serialize};

/// Journal files end with this.
pub const EXTENSION: &str = "rwj";

/// What a journal was made against: the file, as it was opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalMeta {
    /// The file (canonical path).
    pub path: PathBuf,
    /// Its size in bytes.
    pub size: u64,
    /// Its modified time (seconds and nanoseconds since 1970), if the OS gives one.
    pub modified: Option<(u64, u32)>,
    /// Encoding chosen by the user (name), if not detected.
    pub encoding: Option<String>,
    /// Delimiter chosen by the user, if not detected.
    pub delimiter: Option<u8>,
    /// Header row chosen by the user, if not detected.
    pub has_header: Option<bool>,
    /// Data rows in the file.
    pub rows: u64,
}

impl JournalMeta {
    /// The meta of `source` opened at `key` with `options`.
    pub fn of(key: &Path, options: &OpenOptions, source: &CsvSource, index: &RowIndex) -> Self {
        JournalMeta {
            path: key.to_path_buf(),
            size: source.file_len(),
            modified: source.file_modified().and_then(time_parts),
            encoding: options.encoding.map(|e| e.name().to_owned()),
            delimiter: options.delimiter,
            has_header: options.has_header,
            rows: index.row_count(),
        }
    }

    /// Reads the JSON header of a journal.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes).ok()
    }

    /// The JSON header.
    pub fn to_bytes(&self) -> Vec<u8> {
        // Plain fields: serialising can't fail; an empty header is never read back.
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// The open options the journal was made with (`temp_dir` from `base`).
    pub fn options(&self, base: &OpenOptions) -> OpenOptions {
        OpenOptions {
            encoding: self
                .encoding
                .as_deref()
                .and_then(|n| TextEncoding::ALL.into_iter().find(|e| e.name() == n)),
            delimiter: self.delimiter,
            has_header: self.has_header,
            temp_dir: base.temp_dir.clone(),
        }
    }
}

/// Seconds and nanoseconds since 1970.
pub fn time_parts(t: SystemTime) -> Option<(u64, u32)> {
    let d = t.duration_since(UNIX_EPOCH).ok()?;
    Some((d.as_secs(), d.subsec_nanos()))
}

/// The journal of the file at `key` (its canonical path) in `dir`.
pub fn journal_path(dir: &Path, key: &Path) -> PathBuf {
    let hash = xxhash_rust::xxh3::xxh3_64(key.as_os_str().as_encoded_bytes());
    dir.join(format!("{hash:016x}.{EXTENSION}"))
}

enum Msg {
    Write(Vec<u8>),
    Delete,
}

/// Appends one file's journal on a background thread. Dropping it removes the journal
/// (except while panicking: a crash keeps it).
#[derive(Debug)]
pub struct JournalWriter {
    tx: Sender<Msg>,
    path: PathBuf,
    gone: Arc<AtomicBool>,
    /// Rows added (their starting lines) already written.
    added: usize,
}

impl JournalWriter {
    /// A writer of a new journal at `path` that starts with `meta` (the file is made on
    /// the first record). `added`: rows added already written (0 for a new journal).
    pub fn start(path: PathBuf, meta: &JournalMeta, added: usize) -> Option<Self> {
        let (tx, rx) = mpsc::channel::<Msg>();
        let gone = Arc::new(AtomicBool::new(false));
        let header = encode_header(&meta.to_bytes());
        let thread_path = path.clone();
        let thread_gone = Arc::clone(&gone);
        std::thread::Builder::new()
            .name("journal".to_owned())
            .spawn(move || run(&thread_path, header, &rx, &thread_gone))
            .ok()?;
        Some(JournalWriter {
            tx,
            path,
            gone,
            added,
        })
    }

    /// The journal file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Appends a record. `added_total`: rows added in the layer so far (after the step).
    pub fn write(&mut self, record: &Record) {
        let _ = self.tx.send(Msg::Write(encode_record(record)));
    }

    /// Appends a step: the rows it added (`edits.added_since(written)`) and the step.
    pub fn step(&mut self, edits: &rowray_core::edit::Edits, step: Arc<rowray_core::edit::Step>) {
        let added = edits.added_since(self.added).to_vec();
        self.added = edits.added_count();
        self.write(&Record::Step { added, step });
    }
}

impl Drop for JournalWriter {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        // Removed here too, so a quit right after a save or discard leaves nothing even if
        // the thread doesn't get to run; the thread removes it again if it was writing.
        self.gone.store(true, Ordering::SeqCst);
        let _ = std::fs::remove_file(&self.path);
        let _ = self.tx.send(Msg::Delete);
    }
}

fn run(path: &Path, header: Vec<u8>, rx: &mpsc::Receiver<Msg>, gone: &AtomicBool) {
    let mut file: Option<File> = None;
    let mut failed = false;
    for msg in rx {
        match msg {
            Msg::Write(bytes) => {
                if failed || gone.load(Ordering::SeqCst) {
                    continue;
                }
                if file.is_none() {
                    match create(path).and_then(|mut f| f.write_all(&header).map(|()| f)) {
                        Ok(f) => file = Some(f),
                        Err(e) => {
                            tracing::warn!("recovery journal not written: {e}");
                            failed = true;
                            continue;
                        }
                    }
                }
                if let Some(f) = file.as_mut()
                    && let Err(e) = f.write_all(&bytes).and_then(|()| f.sync_data())
                {
                    tracing::warn!("recovery journal not written: {e}");
                    failed = true;
                }
            }
            Msg::Delete => break,
        }
    }
    drop(file);
    if gone.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(path);
    }
}

/// Makes the journal file (and its folder), readable only by the user. On Windows the
/// app data folder is already the user's own.
fn create(path: &Path) -> std::io::Result<File> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path)
}
