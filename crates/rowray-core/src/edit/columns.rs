//! Adding, deleting, renaming and reordering columns (step 22).
//!
//! Until the first column change the columns are the file's, at no cost. Then a
//! [`ColumnLayer`] lists, for each column shown (logical column), the stored field it
//! reads: a field of the file, or a new field past the file's last. Cell changes stay
//! keyed by stored field, so they keep their column whatever is added, deleted or moved;
//! readers get records in logical order from [`Rows::read`] and [`Rows::project`].
//! A column deleted keeps its values (for undo) but is no longer read.

use std::collections::BTreeMap;

use crate::edit::{Edits, Rows, encode_fields};
use crate::record::{FieldParser, Record};

/// Most columns a file can have once its columns are changed.
pub const MAX_FIELDS: usize = 1 << 20;

/// The columns of an edited file: which stored field each shown column reads, and the
/// names given to columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnLayer {
    /// Logical column → stored field.
    order: Vec<u32>,
    /// Stored field → logical column (`u32::MAX`: not shown).
    logical: Vec<u32>,
    /// The file's own field count (fields from this one on are new columns).
    file_fields: u32,
    /// New fields made so far (stored fields `file_fields..file_fields + made`).
    made: u32,
    /// Stored field → name typed (renamed file columns and new columns).
    names: BTreeMap<u32, Box<[u8]>>,
    /// The header as one CSV record in logical order (empty for a file without one).
    header: Box<[u8]>,
}

/// A column change for undo: the column layer before and after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnsChange {
    /// Before (`None`: the file's columns).
    pub before: Option<Box<ColumnLayer>>,
    /// After.
    pub after: Option<Box<ColumnLayer>>,
}

impl ColumnsChange {
    /// Where each logical column before the change (after it, going back) is after it:
    /// `map[old] = Some(new)`, `None` for a column deleted. Also the column count after.
    pub fn map(&self, forward: bool) -> (Vec<Option<usize>>, usize) {
        let (from, to) = if forward {
            (&self.before, &self.after)
        } else {
            (&self.after, &self.before)
        };
        // Without a layer the columns are the file's: as many as the other side started
        // from.
        let width = from
            .as_deref()
            .or(to.as_deref())
            .map_or(0, |l| l.file_fields as usize);
        let from_len = from.as_deref().map_or(width, |l| l.order.len());
        let to_len = to.as_deref().map_or(width, |l| l.order.len());
        let map = (0..from_len)
            .map(|c| {
                let f = from.as_deref().map_or(Some(c), |l| l.field(c))?;
                match to.as_deref() {
                    Some(l) => l.column_of(f),
                    None => (f < width).then_some(f),
                }
            })
            .collect();
        (map, to_len)
    }

    pub(crate) fn bytes(&self) -> usize {
        let size = |l: &Option<Box<ColumnLayer>>| l.as_ref().map_or(0, |l| l.bytes());
        size(&self.before) + size(&self.after)
    }
}

/// What the column layer changed, for the status line and the save note.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ColumnCounts {
    /// New columns shown.
    pub added: usize,
    /// File columns not shown.
    pub deleted: usize,
    /// File columns shown under a new name.
    pub renamed: usize,
    /// File columns shown in another order.
    pub moved: bool,
}

impl ColumnCounts {
    /// `true` if the columns are the file's.
    pub fn is_empty(&self) -> bool {
        *self == ColumnCounts::default()
    }
}

impl ColumnLayer {
    /// The file's columns as they are: `fields` fields, names from `header` (parsed).
    fn of_file(fields: usize, header: &Record, file: &Rows<'_>) -> Self {
        let n = fields as u32;
        let mut layer = ColumnLayer {
            order: (0..n).collect(),
            logical: Vec::new(),
            file_fields: n,
            made: 0,
            names: BTreeMap::new(),
            header: Box::default(),
        };
        layer.refresh(header, file);
        layer
    }

    /// Logical column → stored field.
    pub fn order(&self) -> &[u32] {
        &self.order
    }

    /// The header line in logical order.
    pub fn header(&self) -> &[u8] {
        &self.header
    }

    /// The stored field read by logical column `column`.
    pub fn field(&self, column: usize) -> Option<usize> {
        self.order.get(column).map(|&f| f as usize)
    }

    /// The logical column of stored field `field`, if it is shown.
    pub fn column_of(&self, field: usize) -> Option<usize> {
        self.logical
            .get(field)
            .filter(|&&c| c != u32::MAX)
            .map(|&c| c as usize)
    }

    /// `true` for a column added since the file was opened.
    pub fn is_new(&self, column: usize) -> bool {
        self.order
            .get(column)
            .is_some_and(|&f| f >= self.file_fields)
    }

    /// The file column that logical column `column` shows, if it is one.
    pub fn file_column(&self, column: usize) -> Option<usize> {
        self.order
            .get(column)
            .filter(|&&f| f < self.file_fields)
            .map(|&f| f as usize)
    }

    /// The name given to logical column `column`, if renamed or new.
    pub fn name(&self, column: usize) -> Option<&[u8]> {
        let f = *self.order.get(column)?;
        self.names.get(&f).map(|n| &n[..])
    }

    /// What changed.
    pub fn counts(&self) -> ColumnCounts {
        let added = self
            .order
            .iter()
            .filter(|&&f| f >= self.file_fields)
            .count();
        let shown = self.order.len() - added;
        let renamed = self
            .names
            .keys()
            .filter(|&&f| f < self.file_fields && self.column_of(f as usize).is_some())
            .count();
        let file: Vec<u32> = self
            .order
            .iter()
            .copied()
            .filter(|&f| f < self.file_fields)
            .collect();
        ColumnCounts {
            added,
            deleted: self.file_fields as usize - shown,
            renamed,
            moved: file.windows(2).any(|w| w[0] > w[1]),
        }
    }

    /// Rebuilds the field → column map and the header line.
    fn refresh(&mut self, file_header: &Record, file: &Rows<'_>) {
        let width = (self.file_fields + self.made) as usize;
        self.logical = vec![u32::MAX; width];
        for (c, &f) in self.order.iter().enumerate() {
            if let Some(l) = self.logical.get_mut(f as usize) {
                *l = c as u32;
            }
        }
        self.header = if file.has_header() {
            let names: Vec<&[u8]> = self
                .order
                .iter()
                .map(|f| match self.names.get(f) {
                    Some(n) => &n[..],
                    None => file_header.get(*f as usize).unwrap_or(&[]),
                })
                .collect();
            encode_fields(names.into_iter(), file.delimiter())
        } else {
            Box::default()
        };
    }

    /// Writes the layer for the recovery journal.
    pub(crate) fn encode(&self, out: &mut super::journal::Writer) {
        out.u32s(&self.order);
        out.u32(self.file_fields);
        out.u32(self.made);
        out.u32(self.names.len() as u32);
        for (f, n) in &self.names {
            out.u32(*f);
            out.bytes(n);
        }
        out.bytes(&self.header);
    }

    /// Stored fields it knows: the file's and the new ones.
    pub(crate) fn width(&self) -> usize {
        (self.file_fields as usize).saturating_add(self.made as usize)
    }

    /// Reads a layer written by [`Self::encode`]; `None` if it doesn't hold together.
    pub(crate) fn decode(r: &mut super::journal::Reader<'_>) -> Option<Self> {
        let order = r.u32s()?;
        let (file_fields, made) = (r.u32()?, r.u32()?);
        let width = file_fields.checked_add(made)?;
        if width as usize > MAX_FIELDS || order.iter().any(|&f| f >= width) {
            return None;
        }
        let mut names = BTreeMap::new();
        for _ in 0..r.u32()? {
            let f = r.u32()?;
            names.insert(f, r.bytes()?.into());
        }
        let header = r.bytes()?.into();
        let mut layer = ColumnLayer {
            order,
            logical: Vec::new(),
            file_fields,
            made,
            names,
            header,
        };
        layer.logical = vec![u32::MAX; width as usize];
        for (c, &f) in layer.order.iter().enumerate() {
            layer.logical[f as usize] = c as u32;
        }
        Some(layer)
    }

    fn bytes(&self) -> usize {
        self.order.len() * 8
            + self.header.len()
            + self.names.values().map(|n| n.len() + 16).sum::<usize>()
    }
}

impl Edits {
    /// The column layer, once columns were changed.
    pub fn columns(&self) -> Option<&ColumnLayer> {
        self.columns.as_deref()
    }

    /// What the column changes are.
    pub fn column_counts(&self) -> ColumnCounts {
        self.columns().map(ColumnLayer::counts).unwrap_or_default()
    }

    /// The stored field read by logical column `column`.
    #[inline]
    pub(crate) fn field_of(&self, column: usize) -> usize {
        match &self.columns {
            Some(l) => l.field(column).unwrap_or(usize::MAX),
            None => column,
        }
    }

    /// Adds `count` empty columns named `names` (missing names: empty) before logical
    /// column `at` (past the end: at the end). `file` gives the file (edits not read).
    pub fn insert_columns(&mut self, file: &Rows<'_>, at: usize, names: &[&[u8]]) -> ColumnsChange {
        self.change_columns(file, |layer| {
            let at = at.min(layer.order.len());
            let new: Vec<u32> = (0..names.len() as u32)
                .map(|k| layer.file_fields + layer.made + k)
                .collect();
            layer.made += names.len() as u32;
            for (&f, name) in new.iter().zip(names) {
                if !name.is_empty() {
                    layer.names.insert(f, (*name).into());
                }
            }
            layer.order.splice(at..at, new);
        })
    }

    /// Deletes logical columns `columns` (repeats and columns past the end ignored). At
    /// least one column stays.
    pub fn delete_columns(&mut self, file: &Rows<'_>, columns: &[usize]) -> ColumnsChange {
        self.change_columns(file, |layer| {
            let mut gone = vec![false; layer.order.len()];
            for &c in columns {
                if let Some(g) = gone.get_mut(c) {
                    *g = true;
                }
            }
            if gone.iter().all(|&g| g) {
                return;
            }
            let mut k = 0;
            layer.order.retain(|_| {
                k += 1;
                !gone[k - 1]
            });
        })
    }

    /// Names logical column `column` `name` (the file's own name back: no longer renamed).
    pub fn rename_column(&mut self, file: &Rows<'_>, column: usize, name: &[u8]) -> ColumnsChange {
        let own = file_header(file);
        self.change_columns(file, |layer| {
            let Some(f) = layer.field(column) else {
                return;
            };
            let f = f as u32;
            let file_name = (f < layer.file_fields).then(|| own.get(f as usize).unwrap_or(&[]));
            if file_name == Some(name) || (file_name.is_none() && name.is_empty()) {
                layer.names.remove(&f);
            } else {
                layer.names.insert(f, name.into());
            }
        })
    }

    /// Puts the logical columns in `order` (a permutation of them; anything else is
    /// ignored), as the column order to save.
    pub fn reorder_columns(&mut self, file: &Rows<'_>, order: &[usize]) -> ColumnsChange {
        self.change_columns(file, |layer| {
            let n = layer.order.len();
            let mut seen = vec![false; n];
            if order.len() != n
                || order
                    .iter()
                    .any(|&c| c >= n || std::mem::replace(&mut seen[c], true))
            {
                return;
            }
            layer.order = order.iter().map(|&c| layer.order[c]).collect();
        })
    }

    /// Runs `change` on the layer (made from the file's columns on the first change), and
    /// returns the change for undo. A change that changes nothing returns before = after.
    fn change_columns(
        &mut self,
        file: &Rows<'_>,
        change: impl FnOnce(&mut ColumnLayer),
    ) -> ColumnsChange {
        let header = file_header(file);
        let before = self.columns.clone();
        let width = self.stored_width(file);
        let mut layer = match before.as_deref() {
            Some(l) => l.clone(),
            None => ColumnLayer::of_file(width, &header, file),
        };
        if layer.order.len() >= MAX_FIELDS {
            return ColumnsChange {
                before: before.clone(),
                after: before,
            };
        }
        change(&mut layer);
        layer.refresh(&header, file);
        let after = if before.is_none() && layer == ColumnLayer::of_file(width, &header, file) {
            None
        } else {
            Some(Box::new(layer))
        };
        let change = ColumnsChange { before, after };
        self.set_columns(change.after.clone());
        change
    }

    /// The column layer, if it changes what a save writes: a column added, deleted,
    /// renamed or moved, or a changed row holding a value in a column no longer shown.
    pub fn columns_to_write(&self) -> Option<&ColumnLayer> {
        let l = self.columns()?;
        let hidden = || {
            self.patches()
                .any(|(_, p)| p.cells.keys().any(|&f| l.column_of(f).is_none()))
        };
        (!l.counts().is_empty() || hidden()).then_some(l)
    }

    /// Fields a row can have before the first column change: the file's, or more where a
    /// change or an added row made a row longer.
    fn stored_width(&self, file: &Rows<'_>) -> usize {
        let typed = self
            .patches
            .values()
            .filter_map(|p| p.cells.keys().next_back().map(|&f| f + 1))
            .max()
            .unwrap_or(0);
        let mut parser = FieldParser::new(file.delimiter());
        let mut record = Record::default();
        let added = self
            .added
            .iter()
            .map(|line| {
                parser.parse(line, &mut record);
                record.len()
            })
            .max()
            .unwrap_or(0);
        file.file_fields().max(typed).max(added)
    }

    /// Puts a column layer in place and recounts the changed cells shown.
    pub(crate) fn set_columns(&mut self, layer: Option<Box<ColumnLayer>>) {
        self.columns = layer;
        self.recount();
    }
}

/// The file's own header record (empty without one).
fn file_header(file: &Rows<'_>) -> Record {
    let mut record = Record::default();
    FieldParser::new(file.delimiter()).parse(file.file_header(), &mut record);
    record
}
