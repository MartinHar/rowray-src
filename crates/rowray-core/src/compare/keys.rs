//! Normalised keys and the sorted `(hash, row)` table of each file (architecture.md §6,
//! step 2).

use rayon::prelude::*;

use super::Text;
use crate::error::Error;
use crate::job::{CancelToken, Progress};
use crate::record::{FieldParser, Record};

/// Rows per unit of work (cancel and progress between units).
pub(super) const CHUNK_ROWS: u32 = 32_768;

/// How keys are built and hashed.
#[derive(Clone)]
pub(super) struct KeySpec {
    /// Key fields of A and of B (same length, same order).
    pub fields_a: Vec<usize>,
    pub fields_b: Vec<usize>,
    pub trim: bool,
    pub fold: bool,
    /// xxh3 normally; tests force collisions with a weaker one.
    pub hash: fn(&[u8]) -> u64,
}

/// `cell` with surrounding ASCII spaces removed (`trim`) and in lower case (`fold`).
/// Borrows `cell` when nothing changes, else writes into `buf`.
pub(super) fn normalised<'s>(
    cell: &'s [u8],
    trim: bool,
    fold: bool,
    buf: &'s mut Vec<u8>,
) -> &'s [u8] {
    let cell = if trim { cell.trim_ascii() } else { cell };
    if !fold || !cell.iter().any(|&c| c.is_ascii_uppercase() || c >= 0x80) {
        return cell;
    }
    buf.clear();
    match std::str::from_utf8(cell) {
        Ok(s) if !s.is_ascii() => buf.extend_from_slice(s.to_lowercase().as_bytes()),
        _ => buf.extend(cell.iter().map(u8::to_ascii_lowercase)),
    }
    buf
}

/// Reads keys of single rows (for checking a hash hit on the real key bytes).
pub(super) struct KeyReader {
    parser_a: FieldParser,
    parser_b: FieldParser,
    record: Record,
    buf: Vec<u8>,
}

impl KeyReader {
    pub fn new(a: &Text, b: &Text) -> Self {
        KeyReader {
            parser_a: FieldParser::new(a.delimiter),
            parser_b: FieldParser::new(b.delimiter),
            record: Record::default(),
            buf: Vec::new(),
        }
    }

    /// The normalised key of `row` of A (`side_b == false`) or B, into `out`.
    pub fn key(&mut self, text: &Text, spec: &KeySpec, side_b: bool, row: u32, out: &mut Vec<u8>) {
        let (parser, fields) = if side_b {
            (&mut self.parser_b, &spec.fields_b)
        } else {
            (&mut self.parser_a, &spec.fields_a)
        };
        text.parse(row, parser, &mut self.record);
        build_key(&self.record, fields, spec, &mut self.buf, out);
    }
}

/// Writes the key of `record` into `out`: each key cell normalised, after its length (so
/// `a|bc` and `ab|c` differ). Returns `false` when every key cell is empty (or missing).
pub(super) fn build_key(
    record: &Record,
    fields: &[usize],
    spec: &KeySpec,
    buf: &mut Vec<u8>,
    out: &mut Vec<u8>,
) -> bool {
    out.clear();
    let mut filled = false;
    for &f in fields {
        let cell = normalised(record.get(f).unwrap_or(&[]), spec.trim, spec.fold, buf);
        filled |= !cell.is_empty();
        out.extend_from_slice(&(cell.len() as u64).to_le_bytes());
        out.extend_from_slice(cell);
    }
    filled
}

/// Keys of one file: `(hash, row)` sorted by hash then row, and the rows whose key is
/// empty (in file order).
pub(super) struct KeyTable {
    pub entries: Vec<(u64, u32)>,
    pub empty: Vec<u32>,
}

/// Builds the key table of `text` (`side_b` picks B's key fields), on all cores.
pub(super) fn key_table(
    text: &Text,
    spec: &KeySpec,
    side_b: bool,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<KeyTable, Error> {
    let fields = if side_b {
        &spec.fields_b
    } else {
        &spec.fields_a
    };
    let starts: Vec<u32> = (0..text.rows).step_by(CHUNK_ROWS as usize).collect();
    let parts: Vec<Result<KeyTable, Error>> = starts
        .par_iter()
        .map_init(
            || {
                let parser = FieldParser::new(text.delimiter);
                (parser, Record::default(), Vec::new(), Vec::new())
            },
            |(parser, record, buf, key), &start| {
                cancel.check()?;
                let end = start.saturating_add(CHUNK_ROWS).min(text.rows);
                let mut part = KeyTable {
                    entries: Vec::with_capacity((end - start) as usize),
                    empty: Vec::new(),
                };
                for row in start..end {
                    text.parse(row, parser, record);
                    if build_key(record, fields, spec, buf, key) {
                        part.entries.push(((spec.hash)(key), row));
                    } else {
                        part.empty.push(row);
                    }
                }
                progress.add(u64::from(end - start));
                Ok(part)
            },
        )
        .collect();
    let mut table = KeyTable {
        entries: Vec::with_capacity(text.rows as usize),
        empty: Vec::new(),
    };
    for part in parts {
        let part = part?;
        table.entries.extend_from_slice(&part.entries);
        table.empty.extend_from_slice(&part.empty);
    }
    table.entries.par_sort_unstable();
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn norm(cell: &str, trim: bool, fold: bool) -> String {
        let mut buf = Vec::new();
        String::from_utf8(normalised(cell.as_bytes(), trim, fold, &mut buf).to_vec()).unwrap()
    }

    #[test]
    fn normalises_spaces_and_case() {
        assert_eq!(norm("  Ab C\t", true, false), "Ab C");
        assert_eq!(norm("  Ab C\t", false, true), "  ab c\t");
        assert_eq!(norm(" ÉCOLE ", true, true), "école");
        assert_eq!(norm("x", true, true), "x");
    }

    #[test]
    fn key_cells_keep_their_boundaries() {
        let spec = KeySpec {
            fields_a: vec![0, 1],
            fields_b: vec![0, 1],
            trim: false,
            fold: false,
            hash: xxhash_rust::xxh3::xxh3_64,
        };
        let mut p = FieldParser::new(b',');
        let (mut r1, mut r2) = (Record::default(), Record::default());
        p.parse(b"a,bc\n", &mut r1);
        p.parse(b"ab,c\n", &mut r2);
        let (mut buf, mut k1, mut k2) = (Vec::new(), Vec::new(), Vec::new());
        assert!(build_key(&r1, &spec.fields_a, &spec, &mut buf, &mut k1));
        assert!(build_key(&r2, &spec.fields_a, &spec, &mut buf, &mut k2));
        assert_ne!(k1, k2);
        p.parse(b",\n", &mut r1);
        assert!(!build_key(&r1, &spec.fields_a, &spec, &mut buf, &mut k1));
    }
}
