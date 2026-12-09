//! Setting many cells at once (a paste, a fill, a replace), on a worker: cancel and
//! progress between batches.

use crate::edit::{CellAt, CellChange, Edits, Rows};
use crate::error::Error;
use crate::job::{CancelToken, Progress};
use crate::record::{FieldParser, Record};

/// Cells between checks for cancel.
const BATCH: usize = 4096;

/// One cell to set: logical row, field, value.
pub type CellSet = (u64, usize, Box<[u8]>);

impl Edits {
    /// Sets `cells` (logical rows as they are now) and returns the changes, for one undo
    /// step. Cells past the last row are skipped. Progress counts cells.
    ///
    /// # Errors
    /// [`Error::Cancelled`]: the layer then holds some of the changes, so callers work on
    /// a copy and keep it only when this returns `Ok`.
    pub fn set_cells(
        &mut self,
        file: &Rows<'_>,
        cells: &[CellSet],
        cancel: &CancelToken,
        progress: &Progress,
    ) -> Result<Vec<CellChange>, Error> {
        progress.reset(cells.len() as u64);
        let mut changes = Vec::new();
        let mut parser = FieldParser::new(file.delimiter());
        let mut record = Record::default();
        for batch in cells.chunks(BATCH) {
            cancel.check()?;
            for (row, field, value) in batch {
                let Some(id) = file.with_edits(self).id(*row) else {
                    continue;
                };
                let at = CellAt {
                    row: id,
                    field: *field,
                };
                let before = self.set_with(file, at, value, &mut parser, &mut record);
                if before != *value {
                    changes.push(CellChange {
                        at,
                        before,
                        after: value.clone(),
                    });
                }
            }
            progress.add(batch.len() as u64);
        }
        Ok(changes)
    }
}
