//! Opening a CSV file: map, detect, convert if needed (architecture.md §2).

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::convert::{self, ConvertError};
use crate::dialect::{Dialect, detect_dialect};
use crate::encoding::{TextEncoding, detect_encoding};
use crate::error::Error;
use crate::job::{CancelToken, Progress};
use crate::mmap::MappedFile;
use crate::temp::{self, TempCopy};

/// Files larger than this open with a [`Warning::LargeFile`]. Slightly above 1 GiB so the
/// 1 GB reference file (1 073 741 917 bytes) opens without one.
pub const LARGE_FILE_BYTES: u64 = 1_100_000_000;

/// Choices that replace detection. `None` = detect.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenOptions {
    /// Read the file in this encoding (skips the binary check).
    pub encoding: Option<TextEncoding>,
    /// Use this field delimiter.
    pub delimiter: Option<u8>,
    /// Treat the first record as a header row, or not.
    pub has_header: Option<bool>,
    /// Folder for converted copies; `None` = the system temp folder. Tests set it.
    pub temp_dir: Option<PathBuf>,
}

/// Something the user should know about an opened file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    /// The file is larger than [`LARGE_FILE_BYTES`].
    LargeFile {
        /// File size.
        bytes: u64,
    },
    /// Invalid byte sequences were shown as `�`.
    ReplacedCharacters {
        /// How many.
        count: u64,
    },
}

impl std::fmt::Display for Warning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Warning::LargeFile { bytes } => write!(
                f,
                "This file is {:.1} GB. Rowray is tested with files up to 1 GB; \
                 larger files may be slow and use a lot of memory.",
                *bytes as f64 / 1e9
            ),
            Warning::ReplacedCharacters { count } => write!(
                f,
                "{count} invalid character sequence{} shown as �. \
                 Try another encoding if the text looks wrong.",
                if *count == 1 { " is" } else { "s are" }
            ),
        }
    }
}

/// How the file on disk compares with what was opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileChange {
    /// Same size and modified time.
    Unchanged,
    /// Different modified time, or larger.
    Modified,
    /// Smaller than when it was opened.
    Truncated,
    /// Deleted, moved, or no longer readable.
    Missing,
}

/// Size and modified time at open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    fn of(meta: &std::fs::Metadata) -> Self {
        Stamp {
            len: meta.len(),
            modified: meta.modified().ok(),
        }
    }
}

/// An opened CSV file: UTF-8 bytes ready to parse, plus what was detected.
///
/// The source file is only ever read. Non-UTF-8 files are read through a private UTF-8
/// copy in the temp folder, removed when the `CsvSource` is dropped.
#[derive(Debug)]
pub struct CsvSource {
    /// Declared before `temp`: the mapping must go before its file is removed.
    map: MappedFile,
    /// The converted copy, if any.
    temp: Option<TempCopy>,
    /// Where the UTF-8 content starts in `map` (after a UTF-8 BOM).
    start: usize,
    path: PathBuf,
    stamp: Stamp,
    encoding: TextEncoding,
    bom: bool,
    dialect: Dialect,
    warnings: Vec<Warning>,
}

impl CsvSource {
    /// Opens `path` read-only and detects how to read it. Conversion of non-UTF-8 files
    /// reports progress in source bytes and stops when `cancel` is set. Run it on a worker.
    ///
    /// # Errors
    /// A clear, user-facing [`Error`]: missing, folder, permission, empty, binary,
    /// unsupported encoding, cancelled, temp folder not writable.
    pub fn open(
        path: &Path,
        options: &OpenOptions,
        cancel: &CancelToken,
        progress: &Progress,
    ) -> Result<Self, Error> {
        let meta = std::fs::metadata(path).map_err(|e| Error::open(path, e))?;
        if meta.is_dir() {
            return Err(Error::IsFolder {
                path: path.to_path_buf(),
            });
        }
        if !meta.is_file() {
            return Err(Error::NotAFile {
                path: path.to_path_buf(),
            });
        }
        let file = File::open(path).map_err(|e| Error::open(path, e))?;
        let meta = file.metadata().map_err(|e| Error::open(path, e))?;
        let stamp = Stamp::of(&meta);
        progress.reset(stamp.len);
        if stamp.len == 0 {
            return Err(Error::EmptyFile);
        }
        let map = MappedFile::map(&file).map_err(|source| Error::Mmap { source })?;
        drop(file);
        let bytes = map.bytes();
        if bytes.len() as u64 != stamp.len {
            return Err(Error::ChangedWhileReading);
        }

        let (encoding, bom_len) = match options.encoding {
            Some(e) => (
                e,
                if bytes.starts_with(e.bom()) {
                    e.bom().len()
                } else {
                    0
                },
            ),
            None => {
                let d = detect_encoding(bytes)?;
                (d.encoding, d.bom_len)
            }
        };
        if bytes.len() == bom_len {
            return Err(Error::EmptyFile);
        }

        let mut warnings = Vec::new();
        if stamp.len > LARGE_FILE_BYTES {
            warnings.push(Warning::LargeFile { bytes: stamp.len });
        }
        let (map, temp, start) = if encoding == TextEncoding::Utf8 {
            progress.add(stamp.len);
            (map, None, bom_len)
        } else {
            map.advise_sequential();
            progress.add(bom_len as u64);
            let dir = options.temp_dir.clone().unwrap_or_else(temp::default_dir);
            let copy = TempCopy::create(&dir)?;
            let stats = write_copy(&map.bytes()[bom_len..], encoding, &copy, cancel, progress)
                .map_err(|e| match e {
                    ConvertError::Cancelled => Error::Cancelled,
                    ConvertError::Io(source) => Error::TempFile { dir, source },
                })?;
            if stats.replaced > 0 {
                warnings.push(Warning::ReplacedCharacters {
                    count: stats.replaced,
                });
            }
            drop(map);
            let converted =
                MappedFile::map(copy.file()).map_err(|source| Error::Mmap { source })?;
            if converted.bytes().is_empty() {
                return Err(Error::EmptyFile);
            }
            (converted, Some(copy), 0)
        };

        let detected = detect_dialect(&map.bytes()[start..]);
        let dialect = Dialect {
            delimiter: options.delimiter.unwrap_or(detected.delimiter),
            has_header: options.has_header.unwrap_or(detected.has_header),
            line_ending: detected.line_ending,
        };
        let source = CsvSource {
            map,
            temp,
            start,
            path: path.to_path_buf(),
            stamp,
            encoding,
            bom: bom_len > 0,
            dialect,
            warnings,
        };
        if source.check_changed() != FileChange::Unchanged {
            return Err(Error::ChangedWhileReading);
        }
        Ok(source)
    }

    /// The UTF-8 content (BOM removed).
    pub fn bytes(&self) -> &[u8] {
        &self.map.bytes()[self.start..]
    }

    /// The path that was opened.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Size of the source file in bytes.
    pub fn file_len(&self) -> u64 {
        self.stamp.len
    }

    /// The source file's modified time when it was opened (`None` if the OS has none).
    pub fn file_modified(&self) -> Option<SystemTime> {
        self.stamp.modified
    }

    /// The source file's encoding.
    pub fn encoding(&self) -> TextEncoding {
        self.encoding
    }

    /// The source file starts with a byte order mark.
    pub fn has_bom(&self) -> bool {
        self.bom
    }

    /// `true` if the content is read from a converted UTF-8 copy.
    pub fn is_converted(&self) -> bool {
        self.temp.is_some()
    }

    /// Delimiter, header and line ending (detected or chosen).
    pub fn dialect(&self) -> Dialect {
        self.dialect
    }

    /// Warnings to show after opening.
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// Compares the file on disk with what was opened. Cheap (one `stat`); the app calls it
    /// on focus and every few seconds. `Truncated` also once a read past a truncated end
    /// saw zeros instead of crashing (SIGBUS guard, Unix), even if the file has grown back.
    pub fn check_changed(&self) -> FileChange {
        if self.map.faulted() {
            return FileChange::Truncated;
        }
        let Ok(meta) = std::fs::metadata(&self.path) else {
            return FileChange::Missing;
        };
        if !meta.is_file() {
            return FileChange::Missing;
        }
        let now = Stamp::of(&meta);
        if now.len < self.stamp.len {
            FileChange::Truncated
        } else if now != self.stamp {
            FileChange::Modified
        } else {
            FileChange::Unchanged
        }
    }
}

fn write_copy(
    input: &[u8],
    encoding: TextEncoding,
    copy: &TempCopy,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<convert::ConvertStats, ConvertError> {
    let mut out = BufWriter::with_capacity(1 << 20, copy.file());
    let stats = convert::to_utf8(input, encoding, &mut out, cancel, progress)?;
    out.flush()?;
    Ok(stats)
}
