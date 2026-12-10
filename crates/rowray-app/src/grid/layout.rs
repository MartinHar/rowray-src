//! Column order, widths, hidden columns and frozen columns of one grid (pattern from
//! Braceray's table view).

/// Narrowest column.
pub const MIN_WIDTH: f32 = 36.0;
/// Widest column a fit or a drag gives.
pub const MAX_WIDTH: f32 = 2000.0;
/// Widest column an automatic fit gives (the user can drag wider).
pub const FIT_MAX: f32 = 420.0;
/// Width of a column before it is fitted to the first rows.
pub const DEFAULT_WIDTH: f32 = 120.0;

/// Order, widths, visibility and freezing of the columns (by column id = field number).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ColumnLayout {
    order: Vec<usize>,
    widths: Vec<f32>,
    hidden: Vec<bool>,
    visible: Vec<usize>,
    frozen: usize,
    fitted: bool,
}

impl ColumnLayout {
    /// `n` columns in file order, all shown, none frozen.
    pub fn new(n: usize) -> Self {
        let mut l = ColumnLayout::default();
        l.ensure_len(n);
        l
    }

    /// Adds columns up to `n` (a full index can find rows with extra fields); existing
    /// columns keep their place and width.
    pub fn ensure_len(&mut self, n: usize) {
        for id in self.widths.len()..n {
            self.order.push(id);
            self.widths.push(DEFAULT_WIDTH);
            self.hidden.push(false);
        }
        self.refresh();
    }

    fn refresh(&mut self) {
        self.visible = self
            .order
            .iter()
            .copied()
            .filter(|&id| !self.hidden[id])
            .collect();
        self.frozen = self.frozen.min(self.visible.len().saturating_sub(1));
    }

    /// Column count, hidden ones included.
    pub fn len(&self) -> usize {
        self.widths.len()
    }

    /// No columns.
    pub fn is_empty(&self) -> bool {
        self.widths.is_empty()
    }

    /// Visible column ids, left to right.
    pub fn visible(&self) -> &[usize] {
        &self.visible
    }

    /// Width of column `id`.
    pub fn width(&self, id: usize) -> f32 {
        self.widths.get(id).copied().unwrap_or(DEFAULT_WIDTH)
    }

    /// Sets the width of column `id` (clamped).
    pub fn set_width(&mut self, id: usize, width: f32) {
        if let Some(w) = self.widths.get_mut(id) {
            *w = width.clamp(MIN_WIDTH, MAX_WIDTH);
        }
    }

    /// `false` until the widths were fitted to the first rows shown.
    pub fn is_fitted(&self) -> bool {
        self.fitted
    }

    /// Sets fitted widths (capped at [`FIT_MAX`]); marks the layout fitted.
    pub fn fit(&mut self, widths: impl IntoIterator<Item = (usize, f32)>) {
        for (id, w) in widths {
            self.set_width(id, w.min(FIT_MAX));
        }
        self.fitted = true;
    }

    /// `true` if column `id` is hidden.
    pub fn is_hidden(&self, id: usize) -> bool {
        self.hidden.get(id).copied().unwrap_or(false)
    }

    /// Hidden column ids in display order.
    pub fn hidden(&self) -> Vec<usize> {
        self.order
            .iter()
            .copied()
            .filter(|&id| self.hidden[id])
            .collect()
    }

    /// Hides or shows column `id`; the last visible column can't be hidden.
    pub fn set_hidden(&mut self, id: usize, hidden: bool) {
        if hidden && self.visible.len() <= 1 {
            return;
        }
        if let Some(h) = self.hidden.get_mut(id) {
            *h = hidden;
        }
        self.refresh();
    }

    /// Shows every column.
    pub fn show_all(&mut self) {
        self.hidden.iter_mut().for_each(|h| *h = false);
        self.refresh();
    }

    /// Moves the visible column at position `from` to position `to` (among visible ones).
    pub fn move_visible(&mut self, from: usize, to: usize) {
        let (Some(&id), Some(&target)) = (self.visible.get(from), self.visible.get(to)) else {
            return;
        };
        if id == target {
            return;
        }
        let Some(src) = self.order.iter().position(|&x| x == id) else {
            return;
        };
        self.order.remove(src);
        let dst = self.order.iter().position(|&x| x == target).unwrap_or(0);
        let dst = if to > from { dst + 1 } else { dst };
        self.order.insert(dst.min(self.order.len()), id);
        self.refresh();
    }

    /// Moves column `id` just before column `before` (`None`: to the end), hidden columns
    /// included (the columns panel lists them all).
    pub fn move_before(&mut self, id: usize, before: Option<usize>) {
        if Some(id) == before || id >= self.len() {
            return;
        }
        let Some(src) = self.order.iter().position(|&x| x == id) else {
            return;
        };
        self.order.remove(src);
        let dst = before
            .and_then(|b| self.order.iter().position(|&x| x == b))
            .unwrap_or(self.order.len());
        self.order.insert(dst, id);
        self.refresh();
    }

    /// Visible position of column `id`, if shown.
    pub fn position(&self, id: usize) -> Option<usize> {
        self.visible.iter().position(|&x| x == id)
    }

    /// Visible columns kept in place at the left while the others scroll sideways.
    pub fn frozen(&self) -> usize {
        self.frozen
    }

    /// Freezes the first `n` visible columns (at least one column keeps scrolling).
    pub fn set_frozen(&mut self, n: usize) {
        self.frozen = n.min(self.visible.len().saturating_sub(1));
    }

    /// Column ids left to right, hidden ones included.
    pub fn order(&self) -> &[usize] {
        &self.order
    }

    /// Width per column id.
    pub fn widths(&self) -> &[f32] {
        &self.widths
    }

    /// A layout from saved parts (see [`crate::settings::SavedLayout`]): `order` must hold
    /// each id `0..order.len()` once and `widths` one width per id, else `None`. Widths are
    /// clamped; the layout counts as fitted.
    pub fn from_parts(
        order: &[usize],
        hidden: &[usize],
        frozen: usize,
        widths: &[f32],
    ) -> Option<ColumnLayout> {
        let n = order.len();
        let mut seen = vec![false; n];
        for &id in order {
            if id >= n || std::mem::replace(&mut seen[id], true) {
                return None;
            }
        }
        if widths.len() != n || hidden.iter().any(|&id| id >= n) {
            return None;
        }
        let mut l = ColumnLayout {
            order: order.to_vec(),
            widths: widths.to_vec(),
            hidden: vec![false; n],
            visible: Vec::new(),
            frozen: 0,
            fitted: true,
        };
        for &id in hidden {
            l.hidden[id] = true;
        }
        // At least one column stays visible.
        if l.hidden.iter().all(|&h| h) {
            l.hidden.iter_mut().for_each(|h| *h = false);
        }
        for id in 0..n {
            let w = l.widths[id];
            l.set_width(id, w);
        }
        l.refresh();
        l.set_frozen(frozen);
        Some(l)
    }

    /// Follows a column change: `map[old id]` is the column's new id (`None`: deleted),
    /// `n` the column count after. Columns keep their place, width and hidden state; a new
    /// column goes right after the column left of it in the file order (first if none).
    pub fn remap(&mut self, map: &[Option<usize>], n: usize) {
        let mut widths = vec![DEFAULT_WIDTH; n];
        let mut hidden = vec![false; n];
        let mut known = vec![false; n];
        for (old, new) in map.iter().enumerate() {
            if let Some(new) = new.filter(|&c| c < n) {
                widths[new] = self.widths.get(old).copied().unwrap_or(DEFAULT_WIDTH);
                hidden[new] = self.hidden.get(old).copied().unwrap_or(false);
                known[new] = true;
            }
        }
        let frozen_ids: Vec<usize> = self.visible[..self.frozen.min(self.visible.len())]
            .iter()
            .filter_map(|&id| map.get(id).copied().flatten())
            .collect();
        let mut order: Vec<usize> = self
            .order
            .iter()
            .filter_map(|&id| map.get(id).copied().flatten())
            .filter(|&c| c < n)
            .collect();
        for id in (0..n).filter(|&id| !known[id]) {
            let at = id
                .checked_sub(1)
                .and_then(|left| order.iter().position(|&x| x == left))
                .map_or(0, |p| p + 1);
            order.insert(at, id);
        }
        self.order = order;
        self.widths = widths;
        self.hidden = hidden;
        if self.hidden.iter().all(|&h| h) {
            self.hidden.iter_mut().for_each(|h| *h = false);
        }
        self.refresh();
        let frozen = self
            .visible
            .iter()
            .take_while(|id| frozen_ids.contains(id))
            .count();
        self.set_frozen(frozen);
    }

    /// Total width of the visible columns at positions `range`.
    pub fn span_width(&self, range: std::ops::Range<usize>) -> f32 {
        self.visible
            .get(range)
            .unwrap_or(&[])
            .iter()
            .map(|&id| self.width(id))
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_hide_freeze_and_grow() {
        let mut l = ColumnLayout::new(4);
        assert_eq!(l.visible(), [0, 1, 2, 3]);
        l.move_visible(3, 0);
        assert_eq!(l.visible(), [3, 0, 1, 2]);
        l.move_visible(0, 2);
        assert_eq!(l.visible(), [0, 1, 3, 2]);
        l.set_hidden(1, true);
        assert_eq!(l.visible(), [0, 3, 2]);
        assert_eq!(l.hidden(), [1]);
        l.set_width(2, 5.0);
        assert_eq!(l.width(2), MIN_WIDTH);
        l.fit([(0, 10_000.0)]);
        assert_eq!(l.width(0), FIT_MAX);
        assert!(l.is_fitted());
        // Freezing keeps one scrolling column, and shrinks when columns are hidden.
        l.set_frozen(9);
        assert_eq!(l.frozen(), 2);
        l.set_hidden(2, true);
        assert_eq!(l.frozen(), 1);
        l.show_all();
        assert_eq!(l.visible(), [0, 1, 3, 2]);
        assert_eq!(l.span_width(0..2), l.width(0) + l.width(1));
        // Extra columns found later go at the end; the rest stays.
        l.ensure_len(6);
        assert_eq!(l.visible(), [0, 1, 3, 2, 4, 5]);
        assert_eq!(l.width(0), FIT_MAX);
        // Moving by id, hidden columns included.
        let mut m = ColumnLayout::new(4);
        m.set_hidden(1, true);
        m.move_before(3, Some(1));
        assert_eq!(m.order(), [0, 3, 1, 2]);
        assert_eq!(m.visible(), [0, 3, 2]);
        m.move_before(0, None);
        assert_eq!(m.order(), [3, 1, 2, 0]);
        m.move_before(2, Some(2));
        m.move_before(9, Some(0));
        assert_eq!(m.order(), [3, 1, 2, 0]);
        assert_eq!(m.position(2), Some(1));
        assert_eq!(m.position(1), None);
        // Saved parts round-trip; bad parts give nothing.
        let back = ColumnLayout::from_parts(l.order(), &l.hidden(), 1, l.widths()).unwrap();
        assert_eq!(back.visible(), l.visible());
        assert_eq!(back.frozen(), 1);
        assert_eq!(back.widths(), l.widths());
        assert!(back.is_fitted());
        assert!(ColumnLayout::from_parts(&[0, 0], &[], 0, &[50.0, 50.0]).is_none());
        assert!(ColumnLayout::from_parts(&[0, 2], &[], 0, &[50.0, 50.0]).is_none());
        assert!(ColumnLayout::from_parts(&[1, 0], &[], 0, &[50.0]).is_none());
        assert!(ColumnLayout::from_parts(&[1, 0], &[7], 0, &[50.0, 50.0]).is_none());
        let all_hidden = ColumnLayout::from_parts(&[1, 0], &[0, 1], 5, &[1.0, 9e9]).unwrap();
        assert_eq!(all_hidden.visible(), [1, 0]);
        assert_eq!(all_hidden.frozen(), 1);
        assert_eq!(all_hidden.widths(), [MIN_WIDTH, MAX_WIDTH]);
        // A column added after id 1 (shown after 3 here), then id 0 deleted.
        let mut r = ColumnLayout::new(4);
        r.move_before(3, Some(2)); // 0 1 3 2
        r.set_width(1, 77.0);
        r.remap(&[Some(0), Some(1), Some(3), Some(4)], 5);
        assert_eq!(r.order(), [0, 1, 2, 4, 3]);
        assert_eq!(r.width(1), 77.0);
        assert_eq!(r.width(2), DEFAULT_WIDTH);
        r.remap(&[None, Some(0), Some(1), Some(2), Some(3)], 4);
        assert_eq!(r.order(), [0, 1, 3, 2]);
        assert_eq!(r.width(0), 77.0);
        // The last visible column stays.
        let mut one = ColumnLayout::new(1);
        one.set_hidden(0, true);
        assert_eq!(one.visible(), [0]);
    }
}
