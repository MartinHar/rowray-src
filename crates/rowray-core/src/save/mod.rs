//! Saving a file with its edits (step 20, architecture.md §9).
//!
//! A save never writes the target until a complete copy exists:
//! 1. [`write_temp`] writes a hidden temporary file next to the target (`create_new`),
//!    syncs it and gives it the target's permissions;
//! 2. [`TempSave::backup`] copies the target to `name.bak` (through a temporary name, so an
//!    older `.bak` is replaced only by a complete one);
//! 3. the caller releases its mapping of the target (needed on Windows);
//! 4. [`TempSave::commit`] renames the temporary file over the target.
//!
//! A [`TempSave`] dropped before `commit` removes its file, so a stopped or failed save
//! leaves the target as it was and nothing behind.

mod write;

use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};

use crate::edit::Rows;
use crate::error::Error;
use crate::export::{create_part, same_file};
use crate::job::{CancelToken, Progress};
use crate::source::{CsvSource, Warning};

pub use write::{SaveFormat, SaveStats, check_encodable, write_rows};

impl SaveFormat {
    /// The source's own encoding and byte order mark.
    pub fn like(source: &CsvSource) -> Self {
        SaveFormat {
            encoding: source.encoding(),
            bom: source.has_bom(),
        }
    }
}

/// Checks that `rows` of `source` can be written in `format` without changing anything
/// the user didn't edit, and that every edited value fits the encoding.
///
/// # Errors
/// [`Error::LossyOpen`] for a converted file that had invalid sequences replaced (its own
/// encoding can't give them back; UTF-8 can be chosen), [`Error::Unencodable`].
pub fn check_save(source: &CsvSource, rows: &Rows<'_>, format: SaveFormat) -> Result<(), Error> {
    if source.is_converted() && format.encoding != crate::TextEncoding::Utf8 {
        let replaced = source.warnings().iter().find_map(|w| match w {
            Warning::ReplacedCharacters { count } => Some(*count),
            Warning::LargeFile { .. } => None,
        });
        if let Some(count) = replaced {
            return Err(Error::LossyOpen {
                count,
                encoding: source.encoding().name(),
            });
        }
    }
    check_encodable(rows, format)
}

/// `true` if `target` is one of `open` (after links, `..` and case on case-blind disks):
/// Save As never writes over another file Rowray has open.
pub fn is_open_file(target: &Path, open: &[&Path]) -> bool {
    open.iter().any(|p| same_file(p, target))
}

/// `name.bak` next to `target`.
pub fn backup_path(target: &Path) -> PathBuf {
    let name = target
        .file_name()
        .map_or_else(Default::default, |n| n.to_string_lossy());
    target.with_file_name(format!("{name}.bak"))
}

/// A complete, synced copy of the new file next to its target, not yet in place.
#[derive(Debug)]
pub struct TempSave {
    part: PathBuf,
    target: PathBuf,
    done: bool,
}

/// Writes `rows` in `format` to a temporary file next to `target` (see the module docs).
///
/// # Errors
/// [`Error::Write`] naming `target`, [`Error::Cancelled`], [`Error::Unencodable`]. The
/// temporary file is removed on any error.
pub fn write_temp(
    target: &Path,
    rows: Rows<'_>,
    format: SaveFormat,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<(TempSave, SaveStats), Error> {
    write_temp_with(target, |w| write_rows(rows, format, w, cancel, progress))
}

/// [`write_temp`] with any writer function (tests simulate a full disk with it).
pub(crate) fn write_temp_with<T>(
    target: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> Result<T, Error>,
) -> Result<(TempSave, T), Error> {
    let io = |source: io::Error| Error::Write {
        place: target.display().to_string(),
        source,
    };
    let name = target
        .file_name()
        .ok_or_else(|| io(io::Error::new(io::ErrorKind::InvalidInput, "no file name")))?;
    let (part, file) = create_part(target, name).map_err(io)?;
    // From here on, dropping `temp` removes the file.
    let temp = TempSave {
        part,
        target: target.to_path_buf(),
        done: false,
    };
    // The target's permissions before any data is written, so a private file's content is
    // never readable by others, not even while it is being written.
    if let Ok(meta) = fs::metadata(target) {
        file.set_permissions(meta.permissions()).map_err(io)?;
    }
    let mut w = BufWriter::with_capacity(1 << 20, file);
    let out = write(&mut w).map_err(|e| match e {
        Error::Write { source, .. } => io(source),
        e => e,
    })?;
    let file = w.into_inner().map_err(|e| io(e.into_error()))?;
    file.sync_all().map_err(io)?;
    drop(file);
    Ok((temp, out))
}

impl TempSave {
    /// The temporary file.
    pub fn path(&self) -> &Path {
        &self.part
    }

    /// Copies the target as it is now to `name.bak` (a clone on APFS), replacing an older
    /// one only once the copy is complete. Returns the `.bak` path.
    ///
    /// # Errors
    /// [`Error::Write`] naming the `.bak` file.
    pub fn backup(&self) -> Result<PathBuf, Error> {
        let bak = backup_path(&self.target);
        let io = |source: io::Error| Error::Write {
            place: bak.display().to_string(),
            source,
        };
        let name = bak.file_name().unwrap_or_default().to_os_string();
        let (part, file) = create_part(&bak, &name).map_err(io)?;
        drop(file);
        let copied = fs::copy(&self.target, &part).and_then(|_| fs::rename(&part, &bak));
        if let Err(e) = copied {
            let _ = fs::remove_file(&part);
            return Err(io(e));
        }
        Ok(bak)
    }

    /// Puts the new file in place: renames it over the target. Release any mapping of the
    /// target first.
    ///
    /// # Errors
    /// [`Error::SaveLocked`] if the target is open elsewhere or read-only, else
    /// [`Error::Write`]. The temporary file is removed and the target left as it was.
    pub fn commit(mut self) -> Result<(), Error> {
        match fs::rename(&self.part, &self.target) {
            Ok(()) => {
                self.done = true;
                Ok(())
            }
            Err(e) if is_locked(&e) => Err(Error::SaveLocked {
                path: self.target.clone(),
            }),
            Err(source) => Err(Error::Write {
                place: self.target.display().to_string(),
                source,
            }),
        }
    }
}

impl Drop for TempSave {
    fn drop(&mut self) {
        if !self.done {
            let _ = fs::remove_file(&self.part);
        }
    }
}

/// Permission refused, or (Windows) the file is in use by another program.
fn is_locked(e: &io::Error) -> bool {
    // ERROR_ACCESS_DENIED 5, ERROR_SHARING_VIOLATION 32, ERROR_LOCK_VIOLATION 33.
    e.kind() == io::ErrorKind::PermissionDenied
        || (cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33)))
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_rows;
