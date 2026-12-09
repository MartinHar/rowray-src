//! Error type of `rowray-core`.
//!
//! Every variant's `Display` text is a complete, user-facing sentence that the app can show
//! as is. The underlying OS error (if any) is available through [`std::error::Error::source`].
//! Messages never contain cell values (files may hold sensitive data).

use std::io;
use std::path::PathBuf;

/// Errors returned by `rowray-core`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The path does not exist.
    #[error("{} was not found. It may have been moved or deleted.", path.display())]
    NotFound {
        /// The path that was opened.
        path: PathBuf,
    },

    /// The OS refused access to the file.
    #[error("Rowray doesn't have permission to read {}.", path.display())]
    PermissionDenied {
        /// The path that was opened.
        path: PathBuf,
    },

    /// Any other error while opening or reading the file.
    #[error("Can't open {}: {source}", path.display())]
    Io {
        /// The path that was opened.
        path: PathBuf,
        /// The OS error.
        #[source]
        source: io::Error,
    },

    /// The path is a folder.
    #[error("{} is a folder, not a file.", path.display())]
    IsFolder {
        /// The path that was opened.
        path: PathBuf,
    },

    /// The path is neither a regular file nor a folder (device, socket, pipe).
    #[error("{} is not a regular file.", path.display())]
    NotAFile {
        /// The path that was opened.
        path: PathBuf,
    },

    /// The file has zero bytes, or only a byte order mark.
    #[error("This file is empty.")]
    EmptyFile,

    /// The content is not text.
    #[error("This file looks like binary data, not CSV text.")]
    Binary,

    /// The file uses an encoding Rowray can't read.
    #[error(
        "This file is {name}. Rowray reads UTF-8, UTF-16 and Windows-1252. \
         Save it as UTF-8 and open it again."
    )]
    UnsupportedEncoding {
        /// Short encoding name, such as `"UTF-32 LE"`.
        name: &'static str,
    },

    /// The OS refused to memory-map the file.
    #[error("Can't map this file (network drive?). Copy it to a local folder. ({source})")]
    Mmap {
        /// The OS error.
        #[source]
        source: io::Error,
    },

    /// Writing the converted UTF-8 copy to the temporary folder failed (disk full?).
    #[error("Can't write a temporary UTF-8 copy in {}: {source}", dir.display())]
    TempFile {
        /// The temporary folder.
        dir: PathBuf,
        /// The OS error.
        #[source]
        source: io::Error,
    },

    /// The file changed while it was being read.
    #[error("The file changed on disk while it was being opened. Open it again.")]
    ChangedWhileReading,

    /// The chosen delimiter can't separate fields.
    #[error("A quote or line break can't be used as the delimiter. Choose another one.")]
    BadDelimiter {
        /// The refused byte.
        delimiter: u8,
    },

    /// A search with no text.
    #[error("Type something to search for.")]
    EmptySearch,

    /// A search pattern that isn't a valid regular expression.
    #[error("This regular expression isn't valid: {reason}.")]
    BadRegex {
        /// What is wrong, in a few words.
        reason: String,
    },

    /// A search pattern too large to run.
    #[error("This search is too large to run. Make the pattern shorter or simpler.")]
    SearchTooBig,

    /// Sort and filter keep row numbers in 32 bits.
    #[error(
        "This file has more than 4 294 967 295 rows, too many to sort or filter. \
         Split it into smaller files."
    )]
    TooManyRows,

    /// A copy would put more than the clipboard limit on the clipboard.
    #[error(
        "This selection is too large to copy (over {limit_mb} MB). \
         Export the rows to a file instead."
    )]
    CopyTooLarge {
        /// The limit, in MB.
        limit_mb: u64,
    },

    /// The export target is a file Rowray has open (it never changes those).
    #[error(
        "{} is open in Rowray. Rowray never changes the files it opens: choose another name.",
        path.display()
    )]
    ExportOverSource {
        /// The chosen target.
        path: PathBuf,
    },

    /// Writing an export failed (disk full, no permission…).
    #[error("Can't write {place}: {source}")]
    Write {
        /// The target's path, or "the export".
        place: String,
        /// The OS error.
        #[source]
        source: io::Error,
    },

    /// A comparison by key with no key column.
    #[error("Choose at least one key column, or match rows by row number.")]
    NoKeyColumns,

    /// A key column of a comparison isn't among the columns found in both files.
    #[error("A key column must be in both files. Choose the key columns again.")]
    KeyColumnMissing,

    /// Edited cells hold characters the file's encoding can't store.
    #[error(
        "{cells} cell{} {} characters {encoding} can't store. \
         Change them, or Save As UTF-8.",
        if *cells == 1 { "" } else { "s" },
        if *cells == 1 { "has" } else { "have" }
    )]
    Unencodable {
        /// Cells with such characters.
        cells: u64,
        /// The encoding's name.
        encoding: &'static str,
        /// The first such cell: data row (0-based) and field.
        first: (u64, usize),
    },

    /// The file was read with invalid sequences replaced, so writing it back in its own
    /// encoding would not give back its bytes.
    #[error(
        "This file had {count} invalid character sequence{} when it was opened (shown as �). \
         Saving it as {encoding} would change {}. Save As UTF-8 instead.",
        if *count == 1 { "" } else { "s" },
        if *count == 1 { "it" } else { "them" }
    )]
    LossyOpen {
        /// Sequences replaced when the file was read.
        count: u64,
        /// The file's encoding.
        encoding: &'static str,
    },

    /// The file can't be replaced: open in another program (Excel on Windows), or read-only.
    #[error(
        "Can't save over {}: it is open in another program or read-only. \
         Close it there, or Save As another name.",
        path.display()
    )]
    SaveLocked {
        /// The file.
        path: PathBuf,
    },

    /// A replace would keep more changed text in memory than the edit limit.
    #[error(
        "This replace would change more than {limit_mb} MB of rows. Rowray keeps changes in \
         memory until you save; for a rewrite this large, use a command-line tool (such as \
         sed or Miller) on a copy of the file."
    )]
    ReplaceTooBig {
        /// The limit, in MB.
        limit_mb: u64,
    },

    /// Pasted text over the clipboard limit.
    #[error("The pasted text is too large (over {limit_mb} MB). Paste less at a time.")]
    PasteTooLarge {
        /// The limit, in MB.
        limit_mb: u64,
    },

    /// The job was cancelled through its [`CancelToken`](crate::CancelToken).
    #[error("Cancelled.")]
    Cancelled,
}

impl Error {
    /// Maps an error from opening `path` to the most helpful variant.
    pub(crate) fn open(path: &std::path::Path, source: io::Error) -> Self {
        let path = path.to_path_buf();
        match source.kind() {
            io::ErrorKind::NotFound => Error::NotFound { path },
            io::ErrorKind::PermissionDenied => Error::PermissionDenied { path },
            io::ErrorKind::IsADirectory => Error::IsFolder { path },
            _ => Error::Io { path, source },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn open_errors_map_to_clear_variants() {
        let p = Path::new("/x/data.csv");
        let e = Error::open(p, io::Error::from(io::ErrorKind::NotFound));
        assert!(matches!(e, Error::NotFound { .. }));
        assert_eq!(
            e.to_string(),
            "/x/data.csv was not found. It may have been moved or deleted."
        );
        let e = Error::open(p, io::Error::from(io::ErrorKind::PermissionDenied));
        assert!(e.to_string().contains("permission to read /x/data.csv"));
        let e = Error::open(p, io::Error::other("boom"));
        assert!(matches!(e, Error::Io { .. }));
    }

    #[test]
    fn encoding_message_says_what_to_do() {
        let e = Error::UnsupportedEncoding { name: "UTF-32 LE" };
        assert!(e.to_string().starts_with("This file is UTF-32 LE."));
        assert!(e.to_string().contains("Save it as UTF-8"));
    }
}
