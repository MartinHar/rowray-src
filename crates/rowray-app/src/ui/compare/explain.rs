//! Why a row is added or removed, for the table's tooltip: which file it is in, its row,
//! and why no row of the other file was paired with it (its key is not there, or the key
//! has fewer rows there; with row numbers, the other file is shorter).

use std::sync::Arc;

use rowray_core::compare::{CompareKey, DiffRow, Status};
use rowray_core::{CsvSource, Record, RowIndex};

use super::{read_row, status_label};
use crate::compare::Done;
use crate::grid::cell::grid_text;
use crate::ui::format_count;

/// Characters of a key value shown.
const KEY_CHARS: usize = 60;

/// One compared file.
type File = (Arc<CsvSource>, Arc<RowIndex>);

/// The explanation for an added or removed row (`None` for the others).
pub(super) fn unmatched(done: &Done, row: &DiffRow) -> Option<String> {
    let c = &done.comparison;
    let (here, other, at, side_b) = match (row.status(), row.a(), row.b()) {
        (Status::Removed, Some(r), _) => (&done.a, &done.b, r, false),
        (Status::Added, _, Some(r)) => (&done.b, &done.a, r, true),
        _ => return None,
    };
    let (name, other_name) = (file_name(here), file_name(other));
    let side = if side_b { "B" } else { "A" };
    let mut lines = Vec::new();
    let CompareKey::Columns(keys) = &done.options.key else {
        lines.push(format!("{}: only in {side}", status_label(row.status())));
        lines.push(format!("Row {} of {name}", format_count(at + 1)));
        lines.push(format!(
            "{other_name} has {} rows.",
            format_count(other.1.row_count())
        ));
        return Some(lines.join("\n"));
    };
    let extras = if side_b { &c.extra_b } else { &c.extra_a };
    let left_over = u32::try_from(at).is_ok_and(|r| extras.binary_search(&r).is_ok());
    let how = if left_over { "left over in" } else { "only in" };
    lines.push(format!("{}: {how} {side}", status_label(row.status())));
    lines.push(format!("Row {} of {name}", format_count(at + 1)));
    let key = key_shown(done, here, at, keys, side_b);
    if left_over {
        lines.push(format!(
            "{key} is on more rows of {name} than of {other_name}."
        ));
        lines.push("Rows with one key are paired in order; this one has no partner left.".into());
    } else {
        lines.push(format!("No row of {other_name} has {key}."));
    }
    Some(lines.join("\n"))
}

/// `id = 3`, or `id = 3, date = 2024-01-31` for a key of several columns.
fn key_shown(done: &Done, file: &File, row: u64, keys: &[usize], side_b: bool) -> String {
    let mut rec = Record::default();
    read_row(&file.0, &file.1, row, &mut rec);
    let pairs = &done.options.columns.pairs;
    let names = if side_b {
        &done.setup.names_b
    } else {
        &done.setup.names_a
    };
    keys.iter()
        .filter_map(|&k| pairs.get(k))
        .map(|p| {
            let field = if side_b { p.b } else { p.a };
            let name = names.get(field).map_or("?", String::as_str);
            let value = grid_text(rec.get(field).unwrap_or_default(), KEY_CHARS).text;
            format!("{name} = {value}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn file_name(file: &File) -> String {
    file.0.path().file_name().map_or_else(
        || "the file".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    )
}
