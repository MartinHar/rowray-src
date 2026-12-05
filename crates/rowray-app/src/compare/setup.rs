//! What the setup screen holds: how rows and columns are matched and the options. Key and
//! ignored columns are kept as fields of file A, so they survive a change of the mapping.

use rowray_core::Decimal;
use rowray_core::compare::{ColumnPlan, CompareKey, CompareOptions, Rename, Tolerance};

/// The choices of a comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    /// Column names of A and B.
    pub names_a: Vec<String>,
    pub names_b: Vec<String>,
    /// Pair columns by name in any order (on) or by position.
    pub ignore_order: bool,
    /// Renamed columns.
    pub renames: Vec<Rename>,
    /// Match rows by row number instead of key columns.
    pub by_row: bool,
    /// Key columns (fields of A), in order.
    pub keys: Vec<usize>,
    /// Columns not compared (fields of A).
    pub ignored: Vec<usize>,
    pub trim: bool,
    pub ignore_case: bool,
    pub numbers: bool,
    pub tolerance_on: bool,
    /// The tolerance as typed.
    pub tolerance: String,
    pub tolerance_percent: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            names_a: Vec::new(),
            names_b: Vec::new(),
            ignore_order: true,
            renames: Vec::new(),
            by_row: false,
            keys: Vec::new(),
            ignored: Vec::new(),
            trim: false,
            ignore_case: false,
            numbers: false,
            tolerance_on: false,
            tolerance: "0.01".to_owned(),
            tolerance_percent: false,
        }
    }
}

impl Setup {
    /// The column pairs for the current names, order choice and renames.
    pub fn plan(&self) -> ColumnPlan {
        if self.ignore_order {
            ColumnPlan::by_name(&self.names_a, &self.names_b, &self.renames)
        } else {
            ColumnPlan::by_position(self.names_a.len(), self.names_b.len())
        }
    }

    /// The tolerance, if on: `Err` with a message when it isn't a number.
    pub fn tolerance(&self) -> Result<Option<Tolerance>, String> {
        if !self.tolerance_on {
            return Ok(None);
        }
        let text = self.tolerance.trim().trim_end_matches('%').trim();
        let value: Decimal = text
            .parse()
            .map_err(|_| "Type the tolerance as a number, such as 0.01.".to_owned())?;
        let value = value.abs();
        Ok(Some(if self.tolerance_percent {
            Tolerance::Percent(value)
        } else {
            Tolerance::Absolute(value)
        }))
    }

    /// Key column pairs (indexes into `plan.pairs`); keys without a partner in B are left
    /// out.
    pub fn key_pairs(&self, plan: &ColumnPlan) -> Vec<usize> {
        self.keys
            .iter()
            .filter_map(|&f| plan.pairs.iter().position(|p| p.a == f))
            .collect()
    }

    /// The options for the core, or the reason the comparison can't run yet.
    pub fn options(&self) -> Result<CompareOptions, String> {
        let plan = self.plan();
        if plan.pairs.is_empty() {
            return Err("The files have no column in common. Map the renamed columns.".to_owned());
        }
        let key = if self.by_row {
            CompareKey::RowNumber
        } else {
            let keys = self.key_pairs(&plan);
            if keys.is_empty() {
                return Err("Choose a key column, or match rows by row number.".to_owned());
            }
            CompareKey::Columns(keys)
        };
        let ignored = plan
            .pairs
            .iter()
            .enumerate()
            .filter(|(_, p)| self.ignored.contains(&p.a))
            .map(|(k, _)| k)
            .collect();
        let tolerance = self.tolerance()?;
        Ok(CompareOptions {
            columns: plan,
            key,
            ignored,
            trim: self.trim,
            ignore_case: self.ignore_case,
            numbers: self.numbers,
            tolerance,
        })
    }

    /// The part of the options the key check depends on (keys, mapping, trim, case).
    pub fn key_signature(&self) -> Option<CompareOptions> {
        let mut o = self.options().ok()?;
        if o.key == CompareKey::RowNumber {
            return None;
        }
        o.ignored.clear();
        o.numbers = false;
        o.tolerance = None;
        Some(o)
    }

    /// Maps A's field `a` to B's column `b_name` (or removes its rename with `None`).
    pub fn set_rename(&mut self, a: usize, b_name: Option<&str>) {
        let Some(a_name) = self.names_a.get(a).cloned() else {
            return;
        };
        self.renames.retain(|r| r.a != a_name);
        if let Some(b) = b_name.filter(|b| *b != a_name) {
            self.renames.push(Rename {
                a: a_name,
                b: b.to_owned(),
            });
        }
    }

    /// A short line of the options in use, for the results headline.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.by_row {
            parts.push("by row number".to_owned());
        } else {
            let names: Vec<&str> = self
                .keys
                .iter()
                .filter_map(|&f| self.names_a.get(f).map(String::as_str))
                .collect();
            parts.push(format!("key {}", names.join(", ")));
        }
        if let Ok(Some(t)) = self.tolerance() {
            parts.push(match t {
                Tolerance::Absolute(v) => format!("tolerance {v}"),
                Tolerance::Percent(v) => format!("tolerance {v} %"),
            });
        } else if self.numbers {
            parts.push("numbers by value".to_owned());
        }
        let mut ignore = Vec::new();
        if self.trim {
            ignore.push("spaces");
        }
        if self.ignore_case {
            ignore.push("case");
        }
        if !self.ignored.is_empty() {
            ignore.push("columns");
        }
        if !ignore.is_empty() {
            parts.push(format!("ignoring {}", ignore.join(", ")));
        }
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Setup {
        Setup {
            names_a: ["id", "amount", "note"].map(String::from).to_vec(),
            names_b: ["note", "id", "total"].map(String::from).to_vec(),
            keys: vec![0],
            ..Setup::default()
        }
    }

    #[test]
    fn options_follow_the_choices() {
        let mut s = setup();
        let o = s.options().unwrap();
        assert_eq!(o.columns.pairs.len(), 2);
        assert_eq!(o.key, CompareKey::Columns(vec![0]));
        s.set_rename(1, Some("total"));
        s.ignored = vec![2];
        let o = s.options().unwrap();
        assert_eq!(o.columns.pairs.len(), 3);
        assert_eq!(o.ignored, [2]);
        s.keys.clear();
        assert!(s.options().is_err());
        s.by_row = true;
        assert_eq!(s.options().unwrap().key, CompareKey::RowNumber);
        assert!(s.key_signature().is_none());
    }

    #[test]
    fn tolerance_is_read_and_checked() {
        let mut s = setup();
        s.tolerance_on = true;
        assert_eq!(
            s.tolerance(),
            Ok(Some(Tolerance::Absolute(Decimal::new(1, 2))))
        );
        s.tolerance = "2 %".into();
        s.tolerance_percent = true;
        assert_eq!(s.tolerance(), Ok(Some(Tolerance::Percent(Decimal::TWO))));
        s.tolerance = "abc".into();
        assert!(s.options().is_err());
        assert!(s.summary().contains("key id"));
    }
}
