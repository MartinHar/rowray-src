//! Selected cells: rectangles of rows × visible column positions, which may overlap (each
//! cell still counts once in the totals: see `rowray_core::stats`). Positions are among
//! the visible columns, so the selection is cleared when columns move, hide or show.

use rowray_core::CellBlock;

/// The rows of a range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rows {
    /// Every row, however many the file has.
    All,
    /// Data rows `first..=last`.
    Span(u64, u64),
}

/// One rectangle of the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellRange {
    /// Its rows.
    pub rows: Rows,
    /// Visible column positions `first..=last` (`last` may be `usize::MAX`: to the end).
    pub cols: (usize, usize),
}

impl CellRange {
    fn contains(&self, row: u64, pos: usize) -> bool {
        let in_rows = match self.rows {
            Rows::All => true,
            Rows::Span(a, b) => (a..=b).contains(&row),
        };
        in_rows && (self.cols.0..=self.cols.1).contains(&pos)
    }

    /// Whole rows (every column).
    fn whole_rows(&self) -> bool {
        self.cols == (0, usize::MAX)
    }
}

/// What a click selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A cell (a rectangle when extended).
    Cell,
    /// A whole row (by its number).
    Row,
    /// A whole column (by its header).
    Column,
}

/// How a click changes the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Start a new selection.
    Replace,
    /// Add a range (Cmd/Ctrl).
    Add,
    /// Stretch the last range from where it started (Shift, or a drag).
    Extend,
}

impl Mode {
    /// The mode for a click with `modifiers`.
    pub fn from_modifiers(shift: bool, command: bool) -> Mode {
        if shift {
            Mode::Extend
        } else if command {
            Mode::Add
        } else {
            Mode::Replace
        }
    }
}

/// Where the last range started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Anchor {
    kind: Kind,
    row: u64,
    pos: usize,
}

/// The selected cells of one grid.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    ranges: Vec<CellRange>,
    anchor: Option<Anchor>,
}

impl Selection {
    /// The ranges, oldest first.
    pub fn ranges(&self) -> &[CellRange] {
        &self.ranges
    }

    /// Nothing selected.
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// Selects nothing.
    pub fn clear(&mut self) {
        *self = Selection::default();
    }

    /// A click (or a key) on a cell, a row number or a column header.
    pub fn click(&mut self, kind: Kind, row: u64, pos: usize, mode: Mode) {
        let anchor = match (mode, self.anchor) {
            (Mode::Extend, Some(a)) if !self.ranges.is_empty() => a,
            _ => Anchor { kind, row, pos },
        };
        let range = span(anchor, row, pos);
        match mode {
            Mode::Extend if self.anchor.is_some() && !self.ranges.is_empty() => {
                if let Some(last) = self.ranges.last_mut() {
                    *last = range;
                }
            }
            Mode::Add => self.ranges.push(range),
            _ => self.ranges = vec![range],
        }
        self.anchor = Some(anchor);
    }

    /// Stretches the last range to `row`, `pos` (a drag).
    pub fn drag_to(&mut self, row: u64, pos: usize) {
        if let Some(a) = self.anchor {
            self.click(a.kind, row, pos, Mode::Extend);
        }
    }

    /// Every cell.
    pub fn select_all(&mut self) {
        self.ranges = vec![CellRange {
            rows: Rows::All,
            cols: (0, usize::MAX),
        }];
        self.anchor = None;
    }

    /// `true` if the cell is selected.
    pub fn contains(&self, row: u64, pos: usize) -> bool {
        self.ranges.iter().any(|r| r.contains(row, pos))
    }

    /// `true` if every row of column `pos` is selected.
    pub fn column_selected(&self, pos: usize) -> bool {
        self.ranges
            .iter()
            .any(|r| r.rows == Rows::All && (r.cols.0..=r.cols.1).contains(&pos))
    }

    /// `true` if every column of `row` is selected.
    pub fn row_selected(&self, row: u64) -> bool {
        self.ranges
            .iter()
            .any(|r| r.whole_rows() && r.contains(row, 0))
    }

    /// More than one cell selected (totals are shown from two cells on, as in a
    /// spreadsheet). `rows`, `cols`: size of the grid.
    pub fn has_several_cells(&self, rows: u64, cols: usize) -> bool {
        match self.ranges.as_slice() {
            [] => false,
            [one] => {
                let n_rows = match one.rows {
                    Rows::All => rows,
                    Rows::Span(a, b) => b.min(rows.saturating_sub(1)).saturating_sub(a) + 1,
                };
                let last = one.cols.1.min(cols.saturating_sub(1));
                let n_cols = last.saturating_sub(one.cols.0) + 1;
                n_rows.saturating_mul(n_cols as u64) > 1
            }
            _ => true,
        }
    }

    /// The selection as blocks of data rows × field numbers, for the totals. `visible`:
    /// column ids by position; `rows`: data rows in the file.
    pub fn blocks(&self, visible: &[usize], rows: u64) -> Vec<CellBlock> {
        self.ranges
            .iter()
            .filter_map(|r| {
                let rows = match r.rows {
                    Rows::All => 0..rows,
                    Rows::Span(a, b) => a.min(rows)..b.saturating_add(1).min(rows),
                };
                let last = r.cols.1.min(visible.len().checked_sub(1)?);
                let fields = visible.get(r.cols.0..=last)?.to_vec();
                (!rows.is_empty() && !fields.is_empty()).then_some(CellBlock { rows, fields })
            })
            .collect()
    }
}

/// The range from `a` to (`row`, `pos`), shaped by what `a` selected.
fn span(a: Anchor, row: u64, pos: usize) -> CellRange {
    let rows = Rows::Span(a.row.min(row), a.row.max(row));
    let cols = (a.pos.min(pos), a.pos.max(pos));
    match a.kind {
        Kind::Cell => CellRange { rows, cols },
        Kind::Row => CellRange {
            rows,
            cols: (0, usize::MAX),
        },
        Kind::Column => CellRange {
            rows: Rows::All,
            cols,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_extend_add_and_drag() {
        let mut s = Selection::default();
        s.click(Kind::Cell, 5, 1, Mode::Replace);
        assert!(s.contains(5, 1) && !s.contains(5, 2));
        assert!(!s.has_several_cells(100, 10));
        s.click(Kind::Cell, 2, 3, Mode::Extend);
        assert_eq!(s.ranges().len(), 1);
        assert!(s.contains(2, 1) && s.contains(5, 3) && s.contains(3, 2));
        assert!(!s.contains(6, 1));
        assert!(s.has_several_cells(100, 10));
        s.click(Kind::Cell, 9, 0, Mode::Add);
        assert_eq!(s.ranges().len(), 2);
        s.drag_to(10, 0);
        assert!(s.contains(10, 0) && s.contains(3, 2));
        s.click(Kind::Cell, 0, 0, Mode::Replace);
        assert_eq!(s.ranges().len(), 1);
        // Extend with nothing selected starts a selection.
        let mut e = Selection::default();
        e.click(Kind::Cell, 1, 1, Mode::Extend);
        assert!(e.contains(1, 1));
    }

    #[test]
    fn rows_columns_and_all() {
        let mut s = Selection::default();
        s.click(Kind::Column, 7, 2, Mode::Replace);
        assert!(s.column_selected(2) && !s.column_selected(1));
        assert!(s.contains(1_000_000, 2));
        s.click(Kind::Cell, 0, 4, Mode::Extend);
        // The anchor was a column: extending selects columns 2..=4.
        assert!(s.column_selected(4) && s.column_selected(3));
        s.click(Kind::Row, 3, 0, Mode::Replace);
        assert!(s.row_selected(3) && !s.row_selected(4));
        s.drag_to(6, 9);
        assert!(s.row_selected(6) && s.contains(5, 10_000));
        s.select_all();
        assert!(s.row_selected(42) && s.column_selected(42));
        assert!(Selection::default().is_empty());
        // One cell of a one-cell grid is not "several".
        s.select_all();
        assert!(!s.has_several_cells(1, 1));
        assert!(s.has_several_cells(2, 1));
    }

    #[test]
    fn blocks_map_positions_to_fields() {
        let visible = [3, 0, 2]; // column 1 hidden, 3 moved first
        let mut s = Selection::default();
        s.click(Kind::Cell, 1, 0, Mode::Replace);
        s.click(Kind::Cell, 2, 1, Mode::Extend);
        s.click(Kind::Column, 0, 2, Mode::Add);
        s.click(Kind::Row, 50, 0, Mode::Add); // past the end
        let b = s.blocks(&visible, 10);
        assert_eq!(
            b,
            vec![
                CellBlock {
                    rows: 1..3,
                    fields: vec![3, 0]
                },
                CellBlock {
                    rows: 0..10,
                    fields: vec![2]
                },
            ]
        );
        let mut all = Selection::default();
        all.select_all();
        assert_eq!(all.blocks(&visible, 4)[0].fields, visible);
        assert!(all.blocks(&[], 4).is_empty());
    }
}
