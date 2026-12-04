//! Private temporary UTF-8 copies of non-UTF-8 files (architecture.md §2).
//!
//! Each copy is a pair in `<temp>/rowray/`: `<id>.utf8.csv` (the data) and `<id>.lock`, which
//! the owning process keeps locked for as long as the copy is open. A copy whose lock can be
//! taken belongs to a process that ended without cleaning up (crash, kill), so
//! [`cleanup_stale_temp_files`] removes it. Locks are released by the OS when a process
//! ends. Both files are created readable by the current user only.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use crate::error::Error;

const DATA_EXT: &str = "utf8.csv";
const LOCK_EXT: &str = "lock";

/// Files younger than this are never removed by cleanup: their owner may be between
/// creating the lock file and locking it.
const MIN_AGE: Duration = Duration::from_secs(60);

/// The default folder for converted copies.
pub(crate) fn default_dir() -> PathBuf {
    std::env::temp_dir().join("rowray")
}

/// A converted copy being written or in use. Removes both files on drop.
#[derive(Debug)]
pub(crate) struct TempCopy {
    /// The data file, open for reading and writing. `None` only inside `drop`.
    file: Option<File>,
    data_path: PathBuf,
    /// Held locked until drop. `None` only inside `drop`.
    lock: Option<File>,
    lock_path: PathBuf,
}

impl TempCopy {
    /// Creates a new, locked, empty copy in `dir` (created if needed).
    pub(crate) fn create(dir: &Path) -> Result<Self, Error> {
        let err = |source| Error::TempFile {
            dir: dir.to_path_buf(),
            source,
        };
        create_private_dir(dir).map_err(err)?;
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let id = format!(
            "{}-{nanos}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let lock_path = dir.join(format!("{id}.{LOCK_EXT}"));
        let data_path = dir.join(format!("{id}.{DATA_EXT}"));
        // `create_new` never follows a link at the file name itself.
        let lock = create_private_file(&lock_path).map_err(err)?;
        let own = lock.metadata().map_err(err)?;
        let mut copy = TempCopy {
            file: None,
            data_path,
            lock: None,
            lock_path,
        };
        // Drops `copy` (removing the lock file) if the folder isn't ours alone.
        check_private_dir(dir, Some(&own)).map_err(err)?;
        // Lock first, then create the data file: cleanup never sees data without a lock
        // that is held.
        lock.try_lock().map_err(|e| err(io::Error::other(e)))?;
        copy.lock = Some(lock);
        copy.file = Some(create_private_file(&copy.data_path).map_err(err)?);
        Ok(copy)
    }

    /// The data file.
    pub(crate) fn file(&self) -> &File {
        // Invariant: `file` is `Some` from `create` until `drop`.
        #[allow(clippy::expect_used)]
        self.file
            .as_ref()
            .expect("temp copy file is open until drop")
    }

    /// Path of the data file.
    #[cfg(test)]
    pub(crate) fn path(&self) -> &Path {
        &self.data_path
    }
}

impl Drop for TempCopy {
    fn drop(&mut self) {
        // Close before removing (Windows can't delete an open file). Any mapping of the
        // data file must already be dropped: `CsvSource` declares it first.
        drop(self.file.take());
        let _ = fs::remove_file(&self.data_path);
        drop(self.lock.take());
        let _ = fs::remove_file(&self.lock_path);
    }
}

fn create_private_dir(dir: &Path) -> io::Result<()> {
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir)
}

/// Refuses a folder that is a link, or (Unix) that other users can write to or that belongs
/// to someone else than the owner of `own` (a file this process just created). Guards
/// against a prepared `rowray` folder in a shared temp folder; on macOS and Windows the
/// temp folder is per-user anyway.
fn check_private_dir(dir: &Path, own: Option<&fs::Metadata>) -> io::Result<()> {
    let meta = fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(io::Error::other(
            "the temporary folder is a link or not a folder",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.mode() & 0o022 != 0 || own.is_some_and(|own| own.uid() != meta.uid()) {
            return Err(io::Error::other(
                "the temporary folder belongs to another user or others can write to it",
            ));
        }
    }
    #[cfg(not(unix))]
    let _ = own;
    Ok(())
}

fn create_private_file(path: &Path) -> io::Result<File> {
    let mut o = OpenOptions::new();
    o.read(true).write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(path)
}

/// Removes converted copies left behind by Rowray processes that ended without cleaning
/// up. Copies of running processes are kept. Returns the number of files removed. Call it
/// once at start.
pub fn cleanup_stale_temp_files() -> usize {
    cleanup_stale_in(&default_dir(), MIN_AGE)
}

/// [`cleanup_stale_temp_files`] for any folder and minimum age (tests).
pub fn cleanup_stale_in(dir: &Path, min_age: Duration) -> usize {
    if check_private_dir(dir, None).is_err() {
        return 0;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let old = |p: &Path| {
        fs::metadata(p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= min_age)
    };
    let mut removed = 0;
    let paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    for path in &paths {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if let Some(id) = name.strip_suffix(&format!(".{LOCK_EXT}")) {
            if !old(path) || !lock_is_free(path) {
                continue;
            }
            let data = dir.join(format!("{id}.{DATA_EXT}"));
            removed += usize::from(fs::remove_file(&data).is_ok());
            removed += usize::from(fs::remove_file(path).is_ok());
        } else if let Some(id) = name.strip_suffix(&format!(".{DATA_EXT}")) {
            // Data without a lock file: its owner is gone.
            let lock = dir.join(format!("{id}.{LOCK_EXT}"));
            if !lock.exists() && old(path) {
                removed += usize::from(fs::remove_file(path).is_ok());
            }
        }
    }
    removed
}

/// `true` if no process holds the lock on `path`.
fn lock_is_free(path: &Path) -> bool {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .is_ok_and(|f| f.try_lock().is_ok())
    // The file (and our lock) is closed here, before the caller removes it.
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rowray-temp-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn copy_files_are_removed_on_drop() {
        let dir = test_dir("drop");
        let copy = TempCopy::create(&dir).unwrap();
        let data = copy.path().to_path_buf();
        assert!(data.exists());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        drop(copy);
        assert!(!data.exists());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cleanup_keeps_live_copies_and_removes_stale_ones() {
        let dir = test_dir("stale");
        let live = TempCopy::create(&dir).unwrap();
        // A crashed run: lock file not held, plus an orphan data file.
        fs::write(dir.join("1-2-3.lock"), b"").unwrap();
        fs::write(dir.join("1-2-3.utf8.csv"), b"a\n").unwrap();
        fs::write(dir.join("4-5-6.utf8.csv"), b"a\n").unwrap();
        fs::write(dir.join("unrelated.txt"), b"keep").unwrap();
        // Young files are kept.
        assert_eq!(cleanup_stale_in(&dir, Duration::from_secs(3600)), 0);
        assert_eq!(cleanup_stale_in(&dir, Duration::ZERO), 3);
        assert!(live.path().exists());
        assert!(dir.join("unrelated.txt").exists());
        drop(live);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn shared_or_linked_folders_are_refused() {
        use std::os::unix::fs::PermissionsExt;
        let dir = test_dir("shared");
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o777)).unwrap();
        assert!(matches!(
            TempCopy::create(&dir),
            Err(Error::TempFile { .. })
        ));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "probe file removed");
        fs::write(dir.join("1-2-3.utf8.csv"), b"a").unwrap();
        assert_eq!(cleanup_stale_in(&dir, Duration::ZERO), 0);

        let real = test_dir("real");
        fs::create_dir_all(&real).unwrap();
        let link = test_dir("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(matches!(
            TempCopy::create(&link),
            Err(Error::TempFile { .. })
        ));
        assert_eq!(fs::read_dir(&real).unwrap().count(), 0);
        for d in [&dir, &real] {
            fs::remove_dir_all(d).unwrap();
        }
        fs::remove_file(&link).unwrap();
    }

    #[test]
    fn missing_folder_is_fine() {
        assert_eq!(cleanup_stale_in(&test_dir("none"), Duration::ZERO), 0);
    }
}
