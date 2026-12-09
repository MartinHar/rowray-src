//! Getting data out (step 10): copying a selection as text ([`copy_text`]) and exporting
//! the rows shown to a new CSV file ([`export_to_file`]). Neither ever changes the source.

mod copy;
mod file;

pub use copy::{COPY_LIMIT, Copied, CopyFormat, CopyOptions, copy_text};
pub use file::{
    ExportOptions, ExportStats, export_to_file, needs_formula_guard, write_csv, write_new_file,
};
pub(crate) use file::{create_part, line_end, push_field, same_file};
