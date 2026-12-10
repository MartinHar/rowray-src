//! The recovery journal (step 22): while a file has unsaved edits, each undo step, undo
//! and redo is appended to a file in the app's data folder, so the edits can be rebuilt
//! after a crash. Records are framed with their length and an xxh3 checksum: a record cut
//! short by a crash (or damaged) ends the journal and is counted, never read.
//!
//! Layout: `RWJ1`, the app's header record, then records. A record: length (u32 LE),
//! checksum of the payload (u64 LE), payload. Numbers are little-endian.

use std::collections::HashSet;
use std::sync::Arc;

use crate::edit::{CellAt, CellChange, ColumnLayer, ColumnsChange, Edits, History, RowId, Rows};
use crate::edit::{RowsChange, Step};

/// The journal file starts with these bytes.
pub const MAGIC: &[u8; 4] = b"RWJ1";

/// One journal record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Record {
    /// A step was made: rows added since the last record (their starting lines, in order
    /// of their numbers), then the step.
    Step {
        /// Starting lines of rows added by the step.
        added: Vec<Box<[u8]>>,
        /// The step.
        step: Arc<Step>,
    },
    /// The last step was undone.
    Undo,
    /// The last undone step was done again.
    Redo,
}

/// A journal as read: the app's header and the records that are whole.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Journal {
    /// The app's header (file path, size, time, options).
    pub meta: Vec<u8>,
    /// The records, in order.
    pub records: Vec<Record>,
    /// Records left out at the end: cut short or damaged (a crash during a write).
    pub dropped: u64,
}

/// The start of a journal: the magic bytes and the app's header as a record.
pub fn encode_header(meta: &[u8]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&frame(meta));
    out
}

/// One record, framed, ready to append.
pub fn encode_record(record: &Record) -> Vec<u8> {
    let mut w = Writer(Vec::new());
    match record {
        Record::Step { added, step } => {
            w.u8(1);
            w.u32(added.len() as u32);
            for l in added {
                w.bytes(l);
            }
            encode_step(&mut w, step);
        }
        Record::Undo => w.u8(2),
        Record::Redo => w.u8(3),
    }
    frame(&w.0)
}

fn frame(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 12);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&xxhash_rust::xxh3::xxh3_64(payload).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// Reads a journal. `None` if it isn't one (no magic, or no whole header).
pub fn read_journal(bytes: &[u8]) -> Option<Journal> {
    let rest = bytes.strip_prefix(MAGIC)?;
    let mut frames = Frames(rest);
    let meta = frames.next()?.ok()?.to_vec();
    let mut journal = Journal {
        meta,
        ..Journal::default()
    };
    for f in frames {
        match f.ok().and_then(decode_record) {
            Some(r) => journal.records.push(r),
            None => {
                // Cut short or damaged: this record and anything after it are left out.
                journal.dropped = 1;
                break;
            }
        }
    }
    Some(journal)
}

/// Rebuilds the edits and their history from `records` on `file` (the file as opened,
/// without edits). Stops at a record that doesn't fit the file (counted in the second
/// value).
pub fn replay(file: &Rows<'_>, records: &[Record]) -> (Edits, History, u64) {
    let mut edits = Edits::new();
    let mut history = History::default();
    let file_fields = file.file_fields();
    let mut hidden = Hidden::default();
    for (k, r) in records.iter().enumerate() {
        match r {
            Record::Step { added, step } => {
                if !fits(file, file_fields, &edits, &hidden, added, step) {
                    return (edits, history, (records.len() - k) as u64);
                }
                edits.added.extend(added.iter().cloned());
                edits.apply(file, step, true);
                hidden.follow(step, true);
                history.push((**step).clone());
            }
            Record::Undo => {
                if let Some(s) = history.undo() {
                    edits.apply(file, s, false);
                    hidden.follow(s, false);
                }
            }
            Record::Redo => {
                if let Some(s) = history.redo() {
                    edits.apply(file, s, true);
                    hidden.follow(s, true);
                }
            }
        }
    }
    (edits, history, 0)
}

/// Rows not shown while replaying: file rows deleted, added rows taken out again.
#[derive(Default)]
struct Hidden(HashSet<RowId>);

impl Hidden {
    fn follow(&mut self, step: &Step, forward: bool) {
        let Some(ch) = &step.rows else { return };
        let (out, into) = if forward {
            (&ch.removed, &ch.added)
        } else {
            (&ch.added, &ch.removed)
        };
        for &(_, id) in out {
            self.0.insert(id);
        }
        for &(_, id) in into {
            self.0.remove(&id);
        }
    }
}

/// `true` if `step` could have been made on `file` (`file_fields` wide) with `edits`:
/// its rows are where it says, and its cells are in columns the file or a column layer has
/// (a damaged field number could otherwise make every row millions of fields wide), and
/// the rows it brings in aren't shown already. A journal of another file, or a damaged
/// one, would otherwise panic on an index or a count.
fn fits(
    file: &Rows<'_>,
    file_fields: usize,
    edits: &Edits,
    hidden: &Hidden,
    added: &[Box<[u8]>],
    step: &Step,
) -> bool {
    let layer_width = |l: Option<&ColumnLayer>| l.map_or(0, ColumnLayer::width);
    let mut width = file_fields.max(layer_width(edits.columns()));
    if let Some(ch) = &step.columns {
        width = width
            .max(layer_width(ch.before.as_deref()))
            .max(layer_width(ch.after.as_deref()));
    }
    let file_rows = file.index().row_count();
    let added_total = edits.added_count() + added.len();
    let id_ok = |id: RowId| match id.file_row() {
        Some(r) => u64::from(r) < file_rows,
        None => id.added_index().is_some_and(|i| i < added_total),
    };
    let mut n = edits.logical_rows(file_rows);
    if let Some(ch) = &step.rows {
        let removed_ok = ch.removed.windows(2).all(|w| w[0].0 < w[1].0)
            && ch
                .removed
                .iter()
                .all(|&(p, id)| p < n && edits.id_at(file_rows, p) == id);
        if !removed_ok {
            return false;
        }
        n -= ch.removed.len() as u64;
        let after = n + ch.added.len() as u64;
        // A row comes in only if it isn't shown: taken out by this step, hidden, or added
        // by this record; and only once.
        let mut seen = HashSet::new();
        let out: HashSet<RowId> = ch.removed.iter().map(|&(_, id)| id).collect();
        let free = |id: RowId| {
            hidden.0.contains(&id)
                || out.contains(&id)
                || id.added_index().is_some_and(|i| i >= edits.added_count())
        };
        let added_ok = ch.added.windows(2).all(|w| w[0].0 < w[1].0)
            && ch
                .added
                .iter()
                .all(|&(p, id)| p < after && id_ok(id) && free(id) && seen.insert(id));
        if !added_ok {
            return false;
        }
    }
    step.cells
        .iter()
        .all(|c| id_ok(c.at.row) && c.at.field < width)
}

fn encode_step(w: &mut Writer, step: &Step) {
    match &step.rows {
        None => w.u8(0),
        Some(ch) => {
            w.u8(1);
            for list in [&ch.removed, &ch.added] {
                w.u32(list.len() as u32);
                for &(p, id) in list {
                    w.u64(p);
                    w.u32(id.0);
                }
            }
        }
    }
    match &step.columns {
        None => w.u8(0),
        Some(c) => {
            w.u8(1);
            for side in [&c.before, &c.after] {
                match side {
                    None => w.u8(0),
                    Some(l) => {
                        w.u8(1);
                        l.encode(w);
                    }
                }
            }
        }
    }
    w.u32(step.cells.len() as u32);
    for c in &step.cells {
        w.u32(c.at.row.0);
        w.u32(c.at.field as u32);
        w.bytes(&c.before);
        w.bytes(&c.after);
    }
}

fn decode_record(payload: &[u8]) -> Option<Record> {
    let mut r = Reader(payload);
    let record = match r.u8()? {
        1 => {
            let n = r.u32()?;
            let mut added = Vec::new();
            for _ in 0..n {
                added.push(r.bytes()?.into());
            }
            Record::Step {
                added,
                step: Arc::new(decode_step(&mut r)?),
            }
        }
        2 => Record::Undo,
        3 => Record::Redo,
        _ => return None,
    };
    r.0.is_empty().then_some(record)
}

fn decode_step(r: &mut Reader<'_>) -> Option<Step> {
    let rows = match r.u8()? {
        0 => None,
        1 => {
            let mut lists = [Vec::new(), Vec::new()];
            for list in &mut lists {
                for _ in 0..r.u32()? {
                    list.push((r.u64()?, RowId(r.u32()?)));
                }
            }
            let [removed, added] = lists;
            Some(RowsChange { removed, added })
        }
        _ => return None,
    };
    let columns = match r.u8()? {
        0 => None,
        1 => {
            let mut side = || -> Option<Option<Box<ColumnLayer>>> {
                Some(match r.u8()? {
                    0 => None,
                    1 => Some(Box::new(ColumnLayer::decode(r)?)),
                    _ => return None,
                })
            };
            let before = side()?;
            let after = side()?;
            Some(ColumnsChange { before, after })
        }
        _ => return None,
    };
    let mut cells = Vec::new();
    for _ in 0..r.u32()? {
        let at = CellAt {
            row: RowId(r.u32()?),
            field: r.u32()? as usize,
        };
        cells.push(CellChange {
            at,
            before: r.bytes()?.into(),
            after: r.bytes()?.into(),
        });
    }
    Some(Step {
        rows,
        columns,
        cells,
    })
}

/// Frames of a journal after its magic: `Err` for one cut short or damaged.
struct Frames<'a>(&'a [u8]);

impl<'a> Iterator for Frames<'a> {
    type Item = Result<&'a [u8], ()>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.0.is_empty() {
            return None;
        }
        let mut r = Reader(self.0);
        let item = (|| {
            let len = r.u32()? as usize;
            let sum = r.u64()?;
            let payload = r.take(len)?;
            (xxhash_rust::xxh3::xxh3_64(payload) == sum).then_some(payload)
        })();
        match item {
            Some(p) => {
                self.0 = r.0;
                Some(Ok(p))
            }
            None => {
                self.0 = &[];
                Some(Err(()))
            }
        }
    }
}

/// Writes little-endian numbers and length-prefixed bytes.
pub(crate) struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }

    pub(crate) fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }

    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }

    pub(crate) fn u32s(&mut self, v: &[u32]) {
        self.u32(v.len() as u32);
        v.iter().for_each(|&x| self.u32(x));
    }

    pub(crate) fn bytes(&mut self, v: &[u8]) {
        self.u32(v.len() as u32);
        self.0.extend_from_slice(v);
    }
}

/// Reads what [`Writer`] wrote; `None` past the end (never allocates more than is there).
pub(crate) struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if n > self.0.len() {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    pub(crate) fn u32(&mut self) -> Option<u32> {
        self.take(4)?.try_into().ok().map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Option<u64> {
        self.take(8)?.try_into().ok().map(u64::from_le_bytes)
    }

    pub(crate) fn u32s(&mut self) -> Option<Vec<u32>> {
        let n = self.u32()? as usize;
        let raw = self.take(n.checked_mul(4)?)?;
        Some(
            raw.as_chunks::<4>()
                .0
                .iter()
                .map(|c| u32::from_le_bytes(*c))
                .collect(),
        )
    }

    pub(crate) fn bytes(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()? as usize;
        self.take(n)
    }
}

#[cfg(test)]
mod tests;
