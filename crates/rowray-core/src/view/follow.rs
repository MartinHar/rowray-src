//! Keeping a view in step with rows added or deleted (step 21), without running it again:
//! deleted rows leave it, the others get their new numbers, and added rows are shown next
//! to the row before them (or the row after them, or at the end). They stay shown until
//! the view is run again, as the user expects after "insert row below".

use std::collections::HashMap;

use crate::edit::RowsChange;
use crate::view::RowView;

/// Where a run of added rows goes in the view.
enum Anchor {
    After(u64),
    Before(u64),
}

impl RowView {
    /// Applies `change` (as the edit layer applied it: `forward`, or undone).
    pub fn follow(&mut self, change: &RowsChange, forward: bool) {
        let inverse;
        let change = if forward {
            change
        } else {
            inverse = change.inverse();
            &inverse
        };
        // The rows kept, renumbered; old position → new position (u32::MAX: gone).
        let mut moved = Vec::with_capacity(self.rows.len());
        let mut new_pos = vec![u32::MAX; self.rows.len()];
        for (old, &r) in self.rows.iter().enumerate() {
            if let Some(n) = change.map_row(u64::from(r)) {
                new_pos[old] = moved.len() as u32;
                // Logical rows stay below `MAX_ROWS` (2^31).
                moved.push(n as u32);
            }
        }
        // Runs of added rows (consecutive logical positions), each with its anchor.
        let mut runs: Vec<(Anchor, Vec<u32>)> = Vec::new();
        let added = &change.added;
        let mut i = 0;
        while i < added.len() {
            let start = added[i].0;
            let mut j = i + 1;
            while j < added.len() && added[j].0 == start + (j - i) as u64 {
                j += 1;
            }
            let rows: Vec<u32> = (start..start + (j - i) as u64).map(|r| r as u32).collect();
            let anchor = match start.checked_sub(1) {
                Some(before) => Anchor::After(before),
                None => Anchor::Before(start + (j - i) as u64),
            };
            runs.push((anchor, rows));
            i = j;
        }
        if runs.is_empty() {
            self.finish(moved, &new_pos, change);
            return;
        }
        // One pass to find where each anchor is shown; a missing "after" anchor falls back
        // to the row after the run.
        let mut wanted: HashMap<u32, usize> = HashMap::new();
        for (anchor, rows) in &runs {
            let next = rows.last().map_or(0, |&r| u64::from(r) + 1);
            for r in [anchor_row(anchor), next] {
                wanted.entry(r as u32).or_insert(usize::MAX);
            }
        }
        for (p, &r) in moved.iter().enumerate() {
            if let Some(slot) = wanted.get_mut(&r)
                && *slot == usize::MAX
            {
                *slot = p;
            }
        }
        // Insert point (a position in `moved`: rows go before it) for each run.
        let mut inserts: Vec<(usize, usize)> = runs
            .iter()
            .enumerate()
            .map(|(k, (anchor, rows))| {
                let next = rows.last().map_or(0, |&r| r + 1);
                let found = |r: u64| {
                    wanted
                        .get(&(r as u32))
                        .copied()
                        .filter(|&p| p != usize::MAX)
                };
                // In file order: where the run's numbers go, so the rows stay ascending.
                let at = if self.file_order {
                    moved.partition_point(|&m| m < rows[0])
                } else {
                    match anchor {
                        Anchor::After(r) => found(*r).map(|p| p + 1),
                        Anchor::Before(r) => found(*r),
                    }
                    .or_else(|| found(u64::from(next)))
                    .unwrap_or(moved.len())
                };
                (at, k)
            })
            .collect();
        inserts.sort_unstable();
        let mut out = Vec::with_capacity(moved.len() + added.len());
        // Position in `moved` → position in `out`.
        let mut shift = vec![0u32; moved.len()];
        let mut next = inserts.iter().peekable();
        for (p, &r) in moved.iter().enumerate() {
            while let Some(&&(at, k)) = next.peek() {
                if at != p {
                    break;
                }
                out.extend_from_slice(&runs[k].1);
                next.next();
            }
            shift[p] = out.len() as u32;
            out.push(r);
        }
        for &(_, k) in next {
            out.extend_from_slice(&runs[k].1);
        }
        let new_pos: Vec<u32> = new_pos
            .iter()
            .map(|&p| if p == u32::MAX { p } else { shift[p as usize] })
            .collect();
        self.finish(out, &new_pos, change);
    }

    fn finish(&mut self, rows: Vec<u32>, new_pos: &[u32], change: &RowsChange) {
        self.broken = self
            .broken
            .iter()
            .filter_map(|&b| new_pos.get(b as usize).copied().filter(|&p| p != u32::MAX))
            .collect();
        self.broken.sort_unstable();
        self.file_order = self.file_order && rows.windows(2).all(|w| w[0] < w[1]);
        self.total =
            (self.total + change.added.len() as u64).saturating_sub(change.removed.len() as u64);
        self.rows = rows;
    }
}

fn anchor_row(anchor: &Anchor) -> u64 {
    match anchor {
        Anchor::After(r) | Anchor::Before(r) => *r,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Edits;

    fn view(rows: &[u32], sorted: bool) -> RowView {
        RowView {
            rows: rows.to_vec(),
            file_order: !sorted,
            total: 6,
            ..RowView::default()
        }
    }

    #[test]
    fn deleted_rows_leave_and_the_rest_renumber() {
        let mut e = Edits::new();
        let ch = e.delete_rows(6, &[1, 4]);
        let mut v = view(&[5, 4, 2, 1, 0], true);
        v.follow(&ch, true);
        assert_eq!(v.rows(), [3, 1, 0]);
        assert_eq!(v.total_rows(), 4);
        v.follow(&ch, false);
        // Undo: row 4 comes back before its successor 5, row 1 after its predecessor 0.
        assert_eq!(v.rows(), [4, 5, 2, 0, 1]);
    }

    #[test]
    fn added_rows_show_next_to_their_neighbour() {
        let mut e = Edits::new();
        // Insert two rows below logical row 2 (at 3 and 4).
        let lines = vec![
            b"a".to_vec().into_boxed_slice(),
            b"b".to_vec().into_boxed_slice(),
        ];
        let ch = e.insert_rows(6, 3, lines);
        assert_eq!(ch.added[0].1, e.order().unwrap()[3]);
        let mut v = view(&[5, 2, 0], true);
        v.follow(&ch, true);
        assert_eq!(v.rows(), [7, 2, 3, 4, 0]);
        // Filtered (ascending) with row 2 hidden: shown before row 3's successor.
        let mut v = view(&[0, 5], false);
        v.follow(&ch, true);
        assert_eq!(v.rows(), [0, 3, 4, 7]);
        assert!(
            v.position_of(3).is_some(),
            "still ascending: binary search finds it"
        );
        // At the top: before the row that follows.
        let ch = e.insert_rows(8, 0, vec![b"c".to_vec().into_boxed_slice()]);
        let mut v = view(&[2, 0, 1], true);
        v.follow(&ch, true);
        assert_eq!(v.rows(), [3, 0, 1, 2]);
    }
}
