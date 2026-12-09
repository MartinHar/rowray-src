//! Rowray core engine: loading, parsing, row index, search, sort, stats, compare and checks.
//!
//! No UI dependencies; everything here is unit-testable. `unsafe` is only allowed in
//! `mmap` (memory mapping).
#![deny(unsafe_code)]

pub mod check;
pub mod columns;
pub mod compare;
mod convert;
mod dialect;
pub mod edit;
mod encoding;
mod error;
pub mod export;
mod index;
pub mod job;
mod mmap;
pub mod number;
mod record;
pub mod save;
pub mod search;
mod source;
pub mod stats;
mod temp;
pub mod view;

pub use columns::{ColumnKind, column_kinds, header_hash};
pub use convert::{ConvertStats, convert_to_utf8};
pub use dialect::{DELIMITERS, Dialect, LineEnding, detect_dialect};
pub use edit::{CellAt, Edits, History, Rows};
pub use encoding::{DetectedEncoding, TextEncoding, detect_encoding};
pub use error::Error;
pub use export::{
    COPY_LIMIT, Copied, CopyFormat, CopyOptions, ExportOptions, ExportStats, copy_text,
    export_to_file, write_csv,
};
pub use index::{BrokenKind, BrokenRecord, RowIndex};
pub use job::{CancelToken, Progress};
pub use number::{Currency, Number, NumberFormat, Reading, read_number};
pub use record::{FieldParser, FieldStream, Record, STREAM_FIELD_BYTES};
pub use rust_decimal::Decimal;
pub use search::{Matcher, SearchMode, SearchQuery};
pub use source::{CsvSource, FileChange, LARGE_FILE_BYTES, OpenOptions, Warning};
pub use stats::{CellBlock, CellRef, Totals, compute_totals};
pub use temp::{cleanup_stale_in, cleanup_stale_temp_files};

/// Version of the core crate, shown in the app's About box.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    #[test]
    fn smoke_version_is_set() {
        assert!(!super::VERSION.is_empty());
    }
}
