//! Which column of file A is compared with which column of file B (architecture.md §6,
//! step 1).

use std::collections::{HashMap, VecDeque};

use crate::edit::Rows;
use crate::index::RowIndex;
use crate::record::{FieldParser, Record};

/// A column of A compared with a column of B (field numbers, 0-based).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnPair {
    /// Field in file A.
    pub a: usize,
    /// Field in file B.
    pub b: usize,
}

/// A column renamed between the files: `a` in file A is called `b` in file B.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rename {
    /// Header name in file A.
    pub a: String,
    /// Header name in file B.
    pub b: String,
}

/// The columns compared, and those left out because they are in one file only.
///
/// # Example
/// ```
/// use rowray_core::compare::{ColumnPlan, Rename};
///
/// let a = ["id", "amount", "note"].map(String::from);
/// let b = ["note", "id", "total"].map(String::from);
/// let rename = Rename { a: "amount".into(), b: "total".into() };
/// let plan = ColumnPlan::by_name(&a, &b, &[rename]);
/// assert_eq!(plan.pairs.len(), 3);
/// assert!(plan.order_differs && plan.only_a.is_empty() && plan.only_b.is_empty());
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnPlan {
    /// Compared columns, in file A's order.
    pub pairs: Vec<ColumnPair>,
    /// Fields of A with no partner in B (not compared).
    pub only_a: Vec<usize>,
    /// Fields of B with no partner in A (not compared).
    pub only_b: Vec<usize>,
    /// Renames (by their place in the list given) whose A or B name was not found.
    pub unmatched_renames: Vec<usize>,
    /// The paired columns are in another order in B.
    pub order_differs: bool,
}

impl ColumnPlan {
    /// Pairs columns by header name, whatever their order. A name used twice pairs with
    /// the same name in the other file in order of appearance. Renamed columns are paired
    /// first.
    pub fn by_name(names_a: &[String], names_b: &[String], renames: &[Rename]) -> Self {
        let mut free_b: HashMap<&str, VecDeque<usize>> = HashMap::new();
        for (f, name) in names_b.iter().enumerate() {
            free_b.entry(name.as_str()).or_default().push_back(f);
        }
        let mut partner_of_a: Vec<Option<usize>> = vec![None; names_a.len()];
        let mut plan = ColumnPlan::default();
        for (k, r) in renames.iter().enumerate() {
            let a = (0..names_a.len()).find(|&f| partner_of_a[f].is_none() && names_a[f] == r.a);
            let b = a.and_then(|_| free_b.get_mut(r.b.as_str())?.pop_front());
            match (a, b) {
                (Some(a), Some(b)) => partner_of_a[a] = Some(b),
                _ => plan.unmatched_renames.push(k),
            }
        }
        for (f, name) in names_a.iter().enumerate() {
            if partner_of_a[f].is_none() {
                partner_of_a[f] = free_b.get_mut(name.as_str()).and_then(VecDeque::pop_front);
            }
        }
        let mut used_b = vec![false; names_b.len()];
        for (a, partner) in partner_of_a.iter().enumerate() {
            match *partner {
                Some(b) => {
                    used_b[b] = true;
                    plan.pairs.push(ColumnPair { a, b });
                }
                None => plan.only_a.push(a),
            }
        }
        plan.only_b = (0..names_b.len()).filter(|&b| !used_b[b]).collect();
        plan.order_differs = plan.pairs.windows(2).any(|w| w[0].b > w[1].b);
        plan
    }

    /// Pairs columns by place: field 1 of A with field 1 of B, and so on.
    pub fn by_position(width_a: usize, width_b: usize) -> Self {
        let n = width_a.min(width_b);
        ColumnPlan {
            pairs: (0..n).map(|f| ColumnPair { a: f, b: f }).collect(),
            only_a: (n..width_a).collect(),
            only_b: (n..width_b).collect(),
            unmatched_renames: Vec::new(),
            order_differs: false,
        }
    }
}

/// The column names of a file: its header row (bytes that aren't UTF-8 shown as `�`), or
/// `Column 1`, `Column 2`… without a header. As many names as the header or the usual
/// field count has, whichever is more.
pub fn column_names(bytes: &[u8], index: &RowIndex, delimiter: u8) -> Vec<String> {
    column_names_of(&Rows::new(bytes, index, delimiter))
}

/// [`column_names`] of `rows`, with its column changes (added, deleted, renamed).
pub fn column_names_of(rows: &Rows<'_>) -> Vec<String> {
    let mut names = Vec::new();
    let mut record = Record::default();
    if rows.has_header() {
        rows.read_header(&mut FieldParser::new(rows.delimiter()), &mut record);
        names.extend(
            record
                .iter()
                .map(|f| String::from_utf8_lossy(f).into_owned()),
        );
    }
    let width = match rows.edits().columns() {
        Some(l) => l.order().len(),
        None => usize::try_from(rows.index().expected_fields()).unwrap_or(usize::MAX),
    };
    while names.len() < width {
        names.push(format!("Column {}", names.len() + 1));
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn pairs_by_name_in_any_order() {
        let plan = ColumnPlan::by_name(&names(&["a", "b", "c"]), &names(&["c", "x", "a"]), &[]);
        assert_eq!(
            plan.pairs,
            [ColumnPair { a: 0, b: 2 }, ColumnPair { a: 2, b: 0 }]
        );
        assert_eq!(plan.only_a, [1]);
        assert_eq!(plan.only_b, [1]);
        assert!(plan.order_differs);
    }

    #[test]
    fn repeated_names_pair_in_order() {
        let plan = ColumnPlan::by_name(&names(&["v", "v", "v"]), &names(&["v", "v"]), &[]);
        assert_eq!(
            plan.pairs,
            [ColumnPair { a: 0, b: 0 }, ColumnPair { a: 1, b: 1 }]
        );
        assert_eq!(plan.only_a, [2]);
        assert!(!plan.order_differs);
    }

    #[test]
    fn renames_win_and_unknown_ones_are_listed() {
        let renames = [
            Rename {
                a: "amt".into(),
                b: "total".into(),
            },
            Rename {
                a: "gone".into(),
                b: "x".into(),
            },
        ];
        // B also has a column named like A's renamed column: it stays unpaired.
        let plan = ColumnPlan::by_name(
            &names(&["id", "amt"]),
            &names(&["amt", "id", "total"]),
            &renames,
        );
        assert_eq!(
            plan.pairs,
            [ColumnPair { a: 0, b: 1 }, ColumnPair { a: 1, b: 2 }]
        );
        assert_eq!(plan.only_b, [0]);
        assert_eq!(plan.unmatched_renames, [1]);
    }

    #[test]
    fn pairs_by_position() {
        let plan = ColumnPlan::by_position(3, 5);
        assert_eq!(plan.pairs.len(), 3);
        assert_eq!(plan.only_b, [3, 4]);
        assert!(plan.only_a.is_empty());
    }
}
