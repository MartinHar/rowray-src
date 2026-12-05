//! Which result rows the table shows (by status and changed column), the cursor, the
//! next / previous difference and the difference ruler.
//!
//! The list of differences is made once, on the worker, with the comparison. Every filter
//! then works from that list: "All" shows every row as is and "Same" is every row not in
//! it (found by binary search), so a filter change stays fast with millions of rows.

use std::sync::Arc;

use rayon::prelude::*;
use rowray_core::compare::{Comparison, DiffRow, Status};

/// Rows shown, by status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// Changed, added and removed rows.
    Differences,
    /// Every row.
    All,
    /// One status.
    Only(Status),
}

/// What the ruler marks in one band: the strongest status there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mark {
    Changed = 1,
    Added = 2,
    Removed = 3,
}

/// Result rows that are differences (indexes into `Comparison::rows`); run on the worker.
pub fn differences(c: &Comparison) -> Arc<[u32]> {
    let rows = c.rows();
    (0..rows.len() as u32)
        .into_par_iter()
        .filter(|&i| rows[i as usize].status() != Status::Unchanged)
        .collect::<Vec<_>>()
        .into()
}

/// Row number `pos` among `0..total` without the rows in `d` (sorted, distinct, `< total`).
fn nth_not_in(d: &[u32], total: u64, pos: u64) -> Option<u32> {
    if pos >= total.saturating_sub(d.len() as u64) {
        return None;
    }
    // Row `pos + k`, where `k` rows of `d` come before it: those with `d[j] - j <= pos`
    // (that value never falls as `j` grows).
    let (mut lo, mut hi) = (0, d.len());
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if u64::from(d[mid]) - mid as u64 <= pos {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    u32::try_from(pos + lo as u64).ok()
}

/// Result rows shown.
#[derive(Debug, Clone)]
enum Rows {
    /// Every row, in order.
    Every,
    List(Arc<[u32]>),
    /// Every row not in this sorted list, in order.
    Except(Arc<[u32]>),
}

/// Which shown rows are differences.
#[derive(Debug, Clone)]
enum Diffs {
    /// Every shown row.
    Every,
    /// These positions.
    At(Arc<[u32]>),
}

/// The table's state over one result.
#[derive(Debug, Clone)]
pub struct DiffView {
    pub show: Show,
    /// Only rows changed in one of these column pairs (empty: any).
    pub columns: Vec<usize>,
    all_diffs: Arc<[u32]>,
    rows: Rows,
    diffs: Diffs,
    total: u64,
    /// Top row (in rows shown, fractional) and sideways scroll in points.
    pub scroll: f64,
    pub scroll_x: f32,
    /// Position (in rows shown) of the cursor row.
    pub cursor: Option<u64>,
    /// Bring the cursor into view on the next frame.
    pub reveal: bool,
    ruler: Option<(usize, Vec<Option<Mark>>)>,
}

impl DiffView {
    /// Differences only, any column. `all_diffs` comes from [`differences`].
    pub fn new(c: &Comparison, all_diffs: Arc<[u32]>) -> Self {
        DiffView {
            show: Show::Differences,
            columns: Vec::new(),
            rows: Rows::List(Arc::clone(&all_diffs)),
            diffs: Diffs::Every,
            all_diffs,
            total: c.rows().len() as u64,
            scroll: 0.0,
            scroll_x: 0.0,
            cursor: None,
            reveal: false,
            ruler: None,
        }
    }

    /// Shows `show` rows changed in `columns`; keeps the cursor's row if it is still shown.
    pub fn set_filter(&mut self, c: &Comparison, show: Show, columns: Vec<usize>) {
        let at = self.cursor.and_then(|p| self.index(p));
        self.show = show;
        self.columns = columns;
        self.rebuild(c);
        self.cursor = at.and_then(|r| self.position_of(r));
        self.scroll = 0.0;
        if self.cursor.is_some() {
            self.reveal = true;
        }
    }

    fn rebuild(&mut self, c: &Comparison) {
        let rows = c.rows();
        let columns = &self.columns;
        let in_columns = |r: &DiffRow| {
            columns.is_empty()
                || (r.status() == Status::Changed && columns.iter().any(|&k| c.is_changed(r, k)))
        };
        (self.rows, self.diffs) = match self.show {
            Show::All if columns.is_empty() => {
                (Rows::Every, Diffs::At(Arc::clone(&self.all_diffs)))
            }
            Show::Only(Status::Unchanged) => {
                // A same row is never changed in a column.
                let rows = if columns.is_empty() {
                    Rows::Except(Arc::clone(&self.all_diffs))
                } else {
                    Rows::List(Arc::from(Vec::new()))
                };
                (rows, Diffs::At(Arc::from(Vec::new())))
            }
            show => {
                let list: Vec<u32> = self
                    .all_diffs
                    .iter()
                    .copied()
                    .filter(|&i| {
                        let r = &rows[i as usize];
                        let by_status = match show {
                            Show::Only(s) => r.status() == s,
                            _ => true,
                        };
                        by_status && in_columns(r)
                    })
                    .collect();
                (Rows::List(list.into()), Diffs::Every)
            }
        };
        self.ruler = None;
    }

    /// The result row index at `pos`.
    fn index(&self, pos: u64) -> Option<u32> {
        match &self.rows {
            Rows::Every => (pos < self.total).then_some(pos as u32),
            Rows::List(l) => l.get(usize::try_from(pos).ok()?).copied(),
            Rows::Except(d) => nth_not_in(d, self.total, pos),
        }
    }

    fn position_of(&self, index: u32) -> Option<u64> {
        match &self.rows {
            Rows::Every => Some(u64::from(index)),
            Rows::List(l) => l.binary_search(&index).ok().map(|p| p as u64),
            Rows::Except(d) => match d.binary_search(&index) {
                Ok(_) => None,
                Err(k) => Some(u64::from(index) - k as u64),
            },
        }
    }

    /// Rows shown.
    pub fn len(&self) -> u64 {
        match &self.rows {
            Rows::Every => self.total,
            Rows::List(l) => l.len() as u64,
            Rows::Except(d) => self.total - d.len() as u64,
        }
    }

    /// `true` when nothing is shown.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The result row at `pos`.
    pub fn row<'c>(&self, c: &'c Comparison, pos: u64) -> Option<&'c DiffRow> {
        c.rows().get(self.index(pos)? as usize)
    }

    /// Differences among the rows shown.
    pub fn difference_count(&self) -> u64 {
        match &self.diffs {
            Diffs::Every => self.len(),
            Diffs::At(d) => d.len() as u64,
        }
    }

    /// Position (in rows shown) of difference number `k`.
    fn diff_at(&self, k: u64) -> Option<u64> {
        match &self.diffs {
            Diffs::Every => (k < self.len()).then_some(k),
            Diffs::At(d) => d.get(usize::try_from(k).ok()?).map(|&p| u64::from(p)),
        }
    }

    /// Differences at positions `< pos`.
    fn diffs_before(&self, pos: u64) -> u64 {
        match &self.diffs {
            Diffs::Every => pos.min(self.len()),
            Diffs::At(d) => d.partition_point(|&p| u64::from(p) < pos) as u64,
        }
    }

    /// The next (or previous) difference after (before) the cursor; wraps around.
    pub fn next_difference(&self, forward: bool) -> Option<u64> {
        let n = self.difference_count();
        if n == 0 {
            return None;
        }
        let k = match (self.cursor, forward) {
            (None, true) => 0,
            (None, false) => n - 1,
            (Some(cur), true) => {
                let k = self.diffs_before(cur + 1);
                if k >= n { 0 } else { k }
            }
            (Some(cur), false) => self.diffs_before(cur).checked_sub(1).unwrap_or(n - 1),
        };
        self.diff_at(k)
    }

    /// Moves the cursor to `pos` and scrolls it into view.
    pub fn go_to(&mut self, pos: u64) {
        if pos < self.len() {
            self.cursor = Some(pos);
            self.reveal = true;
        }
    }

    /// The ruler in `bands` bands: the strongest difference in each.
    pub fn ruler(&mut self, c: &Comparison, bands: usize) -> &[Option<Mark>] {
        if self.ruler.as_ref().is_none_or(|(n, _)| *n != bands) {
            let mut marks = vec![None; bands];
            let len = self.len().max(1);
            for k in 0..self.difference_count() {
                let Some(p) = self.diff_at(k) else { break };
                let mark = match self.row(c, p).map(DiffRow::status) {
                    Some(Status::Changed) => Mark::Changed,
                    Some(Status::Added) => Mark::Added,
                    Some(Status::Removed) => Mark::Removed,
                    _ => continue,
                };
                let band = (p * bands as u64 / len) as usize;
                if let Some(m) = marks.get_mut(band) {
                    *m = (*m).max(Some(mark));
                }
            }
            self.ruler = Some((bands, marks));
        }
        self.ruler.as_ref().map_or(&[], |(_, m)| m.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rowray_core::compare::{
        ColumnPlan, CompareKey, CompareOptions, Side, column_names, compare,
    };
    use rowray_core::{CancelToken, CsvSource, OpenOptions, Progress, RowIndex};

    fn comparison(a: &str, b: &str) -> Comparison {
        let dir = std::env::temp_dir().join(format!("rowray-view-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let open = |name: &str, text: &str| {
            let p = dir.join(name);
            std::fs::write(&p, text).unwrap();
            let (c, g) = (CancelToken::new(), Progress::default());
            let s = CsvSource::open(&p, &OpenOptions::default(), &c, &g).unwrap();
            let i = RowIndex::build(s.bytes(), &s.dialect(), &c, &g).unwrap();
            (s, i)
        };
        let (sa, ia) = open("a.csv", a);
        let (sb, ib) = open("b.csv", b);
        let na = column_names(sa.bytes(), &ia, b',');
        let nb = column_names(sb.bytes(), &ib, b',');
        let plan = ColumnPlan::by_name(&na, &nb, &[]);
        let o = CompareOptions::new(plan, CompareKey::Columns(vec![0]));
        let a = Side {
            source: &sa,
            index: &ia,
        };
        let b = Side {
            source: &sb,
            index: &ib,
        };
        let c = compare(a, b, &o, &CancelToken::new(), &Progress::default()).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        c
    }

    #[test]
    fn rows_not_in_a_list() {
        let total = 12u64;
        // Every subset of 0..12 picked by a bit pattern.
        for bits in 0u32..(1 << total) {
            let d: Vec<u32> = (0..total as u32).filter(|i| bits >> i & 1 == 1).collect();
            let want: Vec<u32> = (0..total as u32).filter(|i| bits >> i & 1 == 0).collect();
            let got: Vec<u32> = (0..=total)
                .filter_map(|p| nth_not_in(&d, total, p))
                .collect();
            assert_eq!(got, want, "{bits:b}");
        }
    }

    #[test]
    fn filters_and_difference_navigation() {
        // Result order: 1 same, 2 changed (v), 3 removed, 4 same, 9 added, 5 changed (w).
        let c = comparison(
            "id,v,w\n1,a,x\n2,b,x\n3,c,x\n4,d,x\n5,e,x\n",
            "id,v,w\n1,a,x\n2,B,x\n4,d,x\n9,z,z\n5,e,y\n",
        );
        let mut v = DiffView::new(&c, differences(&c));
        assert_eq!(v.len(), 4);
        assert_eq!(v.next_difference(true), Some(0));
        v.set_filter(&c, Show::All, vec![]);
        assert_eq!((v.len(), v.difference_count()), (6, 4));
        v.go_to(0);
        assert_eq!(v.next_difference(true), Some(1));
        v.go_to(3);
        assert_eq!(v.next_difference(true), Some(4));
        assert_eq!(v.next_difference(false), Some(2));
        v.go_to(5);
        assert_eq!(v.next_difference(true), Some(1), "wraps around");
        // The cursor's row stays selected through a filter change.
        v.set_filter(&c, Show::Only(Status::Changed), vec![]);
        assert_eq!((v.len(), v.cursor), (2, Some(1)));
        v.set_filter(&c, Show::Differences, vec![2]);
        assert_eq!(v.len(), 1);
        v.set_filter(&c, Show::Only(Status::Unchanged), vec![]);
        assert_eq!((v.len(), v.difference_count()), (2, 0));
        let ids: Vec<u32> = (0..3).filter_map(|p| v.index(p)).collect();
        assert_eq!(ids, [0, 3], "the same rows, and nothing past them");
        assert_eq!((v.position_of(3), v.position_of(1)), (Some(1), None));
        assert_eq!(v.next_difference(true), None);
        v.set_filter(&c, Show::All, vec![]);
        let marks = v.ruler(&c, 6).to_vec();
        let (ch, rm, ad) = (Some(Mark::Changed), Some(Mark::Removed), Some(Mark::Added));
        assert_eq!(marks, [None, ch, rm, None, ad, ch]);
    }
}
