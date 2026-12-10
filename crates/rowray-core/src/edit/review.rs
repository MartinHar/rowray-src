//! Review changes (step 22): every unsaved change of a file as a list — column changes,
//! rows deleted, rows added, changed cells by row and column. Entries are small (values
//! are read when a line is shown), so millions of changes fit.

use crate::edit::{RowId, Rows};
use crate::error::Error;
use crate::job::CancelToken;
use crate::record::{FieldParser, Record};

/// One change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ReviewItem {
    /// A new column, now at this logical column.
    ColumnAdded(usize),
    /// A file column renamed, now at this logical column.
    ColumnRenamed(usize),
    /// The file's column (field number in the file) deleted.
    ColumnDeleted(usize),
    /// The file's columns are in another order.
    ColumnOrder,
    /// The file's data row deleted.
    RowDeleted(u64),
    /// A row added, now at this logical row.
    RowAdded(u64),
    /// A changed cell: logical row, logical column.
    Cell(u64, usize),
}

impl ReviewItem {
    /// Where it is shown: (logical row, logical column), either may be missing.
    pub fn place(self) -> (Option<u64>, Option<usize>) {
        match self {
            ReviewItem::ColumnAdded(c) | ReviewItem::ColumnRenamed(c) => (None, Some(c)),
            ReviewItem::RowAdded(r) => (Some(r), None),
            ReviewItem::Cell(r, c) => (Some(r), Some(c)),
            ReviewItem::ColumnDeleted(_) | ReviewItem::ColumnOrder | ReviewItem::RowDeleted(_) => {
                (None, None)
            }
        }
    }
}

/// Every change of `rows`' edit layer: columns first, then deleted rows (file order),
/// added rows and changed cells (row order, cells by column).
///
/// # Errors
/// [`Error::Cancelled`] when `cancel` is set.
pub fn review(rows: &Rows<'_>, cancel: &CancelToken) -> Result<Vec<ReviewItem>, Error> {
    let edits = rows.edits();
    let mut out = Vec::new();
    if let Some(l) = edits.columns() {
        for c in 0..l.order().len() {
            if l.is_new(c) {
                out.push(ReviewItem::ColumnAdded(c));
            } else if l.name(c).is_some() {
                out.push(ReviewItem::ColumnRenamed(c));
            }
        }
        for f in 0..rows.file_fields() {
            if l.column_of(f).is_none() {
                out.push(ReviewItem::ColumnDeleted(f));
            }
        }
        if l.counts().moved {
            out.push(ReviewItem::ColumnOrder);
        }
    }
    let file_rows = rows.index().row_count();
    // Logical position of each row: by the order list once rows moved.
    let mut placed: Vec<(u64, RowId)> = Vec::new();
    match edits.order() {
        Some(order) => {
            let mut shown = vec![false; usize::try_from(file_rows).unwrap_or(0)];
            for (pos, &id) in order.iter().enumerate() {
                if pos % (1 << 16) == 0 {
                    cancel.check()?;
                }
                match id.file_row() {
                    Some(r) => {
                        if let Some(s) = shown.get_mut(r as usize) {
                            *s = true;
                        }
                        if edits.patch(id).is_some() {
                            placed.push((pos as u64, id));
                        }
                    }
                    None => placed.push((pos as u64, id)),
                }
            }
            out.extend(
                shown
                    .iter()
                    .enumerate()
                    .filter(|&(_, &s)| !s)
                    .map(|(r, _)| ReviewItem::RowDeleted(r as u64)),
            );
        }
        None => placed.extend(
            edits
                .patches()
                .filter_map(|(id, _)| id.file_row().map(|r| (u64::from(r), id))),
        ),
    }
    let layer = edits.columns();
    for (k, &(pos, id)) in placed.iter().enumerate() {
        if k % 4096 == 0 {
            cancel.check()?;
        }
        if id.is_added() {
            out.push(ReviewItem::RowAdded(pos));
        }
        let Some(p) = edits.patch(id) else {
            continue;
        };
        let start = out.len();
        for (f, _) in p.cells() {
            let column = match layer {
                Some(l) => match l.column_of(f) {
                    Some(c) => c,
                    None => continue, // A deleted column: not saved, not listed.
                },
                None => f,
            };
            out.push(ReviewItem::Cell(pos, column));
        }
        out[start..].sort_unstable();
    }
    Ok(out)
}

/// The value before and after of a changed cell (logical row and column): the file's
/// (or an added row's starting value, or empty in a new column) and the one typed.
pub fn cell_values(
    rows: &Rows<'_>,
    row: u64,
    column: usize,
    parser: &mut FieldParser,
    record: &mut Record,
) -> (Vec<u8>, Vec<u8>) {
    let after = rows.changed(row, column).unwrap_or_default().to_vec();
    parser.parse(rows.original(row), record);
    let field = rows.edits().field_of(column);
    let before = record.get(field).unwrap_or_default().to_vec();
    (before, after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::{Dialect, LineEnding};
    use crate::edit::{CellAt, Edits, empty_line};
    use crate::index::RowIndex;
    use crate::job::Progress;

    #[test]
    fn lists_columns_rows_and_cells_in_order() {
        let text = b"id,name,amount\n1,a,10\n2,b,20\n3,c,30\n";
        let d = Dialect {
            delimiter: b',',
            has_header: true,
            line_ending: Some(LineEnding::Lf),
        };
        let idx = RowIndex::build(text, &d, &CancelToken::new(), &Progress::default()).unwrap();
        let file = Rows::new(text, &idx, b',');
        let mut e = Edits::new();
        let set = |e: &mut Edits, row: RowId, field: usize, v: &[u8]| {
            e.set(&file, CellAt { row, field }, v);
        };
        set(&mut e, RowId::file(2), 1, b"z");
        set(&mut e, RowId::file(0), 2, b"99");
        e.delete_rows(3, &[1]);
        e.insert_rows(3, 0, vec![empty_line(3, b',')]);
        e.rename_column(&file, 1, b"who");
        e.delete_columns(&file, &[2]);
        let rows = file.with_edits(&e);
        let items = review(&rows, &CancelToken::new()).unwrap();
        assert_eq!(
            items,
            [
                ReviewItem::ColumnRenamed(1),
                ReviewItem::ColumnDeleted(2),
                ReviewItem::RowDeleted(1),
                ReviewItem::RowAdded(0),
                // Row 0 (file row 0) only changed `amount`, which is deleted.
                ReviewItem::Cell(2, 1),
            ]
        );
        let (mut p, mut r) = (FieldParser::new(b','), Record::default());
        assert_eq!(
            cell_values(&rows, 2, 1, &mut p, &mut r),
            (b"c".to_vec(), b"z".to_vec())
        );
    }
}
