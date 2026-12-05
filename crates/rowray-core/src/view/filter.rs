//! Row filters (step 09): conditions on columns, all of them (AND) or any of them (OR).
//!
//! Text conditions test each cell as stored (quotes removed), with Unicode case folding
//! unless Match case is on. Number conditions read the cell with
//! [`read_number`](crate::read_number) in the column's format and compare exact decimals.
//! A cell that isn't a number fails a number condition and is counted; a field a broken row
//! lacks fails any condition except "is empty" and is counted too. Nothing is dropped
//! silently.

use std::sync::Arc;

use regex::bytes::{Regex, RegexBuilder};
use rust_decimal::Decimal;

use crate::number::{NumberFormat, Reading, read_number};
use crate::record::Record;

/// Compiled size limit of a pattern.
const SIZE_LIMIT: usize = 32 << 20;

/// What a condition tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FilterOp {
    /// The cell contains the text.
    #[default]
    Contains,
    /// The cell doesn't contain the text.
    NotContains,
    /// The cell is exactly the text.
    Equals,
    /// The cell isn't exactly the text.
    NotEquals,
    /// The cell matches a regular expression.
    Regex,
    /// The cell is empty.
    Empty,
    /// The cell isn't empty.
    NotEmpty,
    /// The cell is a number ≥ the value.
    AtLeast,
    /// The cell is a number ≤ the value.
    AtMost,
    /// The cell is a number between the two values (both included).
    Between,
}

impl FilterOp {
    /// Every operator, in menu order.
    pub const ALL: [FilterOp; 10] = [
        FilterOp::Contains,
        FilterOp::NotContains,
        FilterOp::Equals,
        FilterOp::NotEquals,
        FilterOp::Regex,
        FilterOp::Empty,
        FilterOp::NotEmpty,
        FilterOp::AtLeast,
        FilterOp::AtMost,
        FilterOp::Between,
    ];

    /// Name in the UI.
    pub fn label(self) -> &'static str {
        match self {
            FilterOp::Contains => "contains",
            FilterOp::NotContains => "doesn't contain",
            FilterOp::Equals => "equals",
            FilterOp::NotEquals => "doesn't equal",
            FilterOp::Regex => "matches regex",
            FilterOp::Empty => "is empty",
            FilterOp::NotEmpty => "isn't empty",
            FilterOp::AtLeast => "number ≥",
            FilterOp::AtMost => "number ≤",
            FilterOp::Between => "number between",
        }
    }

    /// Values the operator needs (0, 1 or 2).
    pub fn values(self) -> usize {
        match self {
            FilterOp::Empty | FilterOp::NotEmpty => 0,
            FilterOp::Between => 2,
            _ => 1,
        }
    }

    /// Compares numbers.
    pub fn is_number(self) -> bool {
        matches!(
            self,
            FilterOp::AtLeast | FilterOp::AtMost | FilterOp::Between
        )
    }
}

/// One condition on one column.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Condition {
    /// Field (0-based).
    pub column: usize,
    /// What to test.
    pub op: FilterOp,
    /// The text, pattern or number (the lower bound of `Between`).
    pub value: String,
    /// The upper bound of `Between`.
    pub value2: String,
}

/// All conditions, or any of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Combine {
    /// Every condition holds (AND).
    #[default]
    All,
    /// At least one condition holds (OR).
    Any,
}

/// A filter as the user set it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Filter {
    /// The conditions, in the order shown.
    pub conditions: Vec<Condition>,
    /// AND or OR.
    pub combine: Combine,
    /// Upper and lower case differ in text conditions.
    pub match_case: bool,
    /// Only these rows (a finding of the file check), and then the conditions.
    pub only: Option<RowSet>,
}

impl Filter {
    /// Nothing to filter by.
    pub fn is_empty(&self) -> bool {
        self.conditions.is_empty() && self.only.is_none()
    }
}

/// A fixed list of data rows to show, such as the rows of a finding (step 14).
///
/// Two sets are equal when they have the same label and share the same list (not by
/// content: the grid compares its filter every frame, and a list can hold millions of rows).
#[derive(Clone)]
pub struct RowSet {
    /// What the rows are, for the filter chip (may hold a header name from the file).
    pub label: String,
    rows: Arc<[u32]>,
}

impl RowSet {
    /// `rows`: data rows, ascending.
    pub fn new(label: impl Into<String>, rows: Arc<[u32]>) -> Self {
        debug_assert!(rows.windows(2).all(|w| w[0] < w[1]));
        RowSet {
            label: label.into(),
            rows,
        }
    }

    /// The rows, ascending.
    pub fn rows(&self) -> &[u32] {
        &self.rows
    }
}

impl std::fmt::Debug for RowSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the label: it may hold values from the file.
        f.debug_struct("RowSet")
            .field("rows", &self.rows.len())
            .finish_non_exhaustive()
    }
}

impl PartialEq for RowSet {
    fn eq(&self, other: &Self) -> bool {
        self.label == other.label && Arc::ptr_eq(&self.rows, &other.rows)
    }
}

impl Eq for RowSet {}

impl std::hash::Hash for RowSet {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.label.hash(state);
        (Arc::as_ptr(&self.rows) as *const u32 as usize).hash(state);
    }
}

/// Why a filter can't run: which condition, and the user-facing message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterError {
    /// Position of the condition in [`Filter::conditions`].
    pub condition: usize,
    /// What is wrong (a full sentence).
    pub message: String,
}

#[derive(Debug, Clone)]
enum Test {
    /// Matches (or, with `negate`, doesn't match) the pattern.
    Pattern { re: Regex, negate: bool },
    /// Empty (or, with `negate`, not empty).
    Empty { negate: bool },
    /// A number within the bounds.
    Range {
        low: Option<Decimal>,
        high: Option<Decimal>,
        format: NumberFormat,
    },
}

#[derive(Debug, Clone)]
struct Compiled {
    column: usize,
    test: Test,
}

/// A [`Filter`] ready to test rows.
#[derive(Debug, Clone)]
pub struct RowFilter {
    conds: Vec<Compiled>,
    combine: Combine,
    only: Option<RowSet>,
}

/// Cells a filter couldn't test as asked (shown to the user).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FilterCounts {
    /// Non-empty cells in a number condition that aren't numbers (the condition failed).
    pub not_numbers: u64,
    /// Fields that broken rows lack (the condition failed, except "is empty").
    pub missing: u64,
}

impl FilterCounts {
    pub(crate) fn add(&mut self, other: FilterCounts) {
        self.not_numbers += other.not_numbers;
        self.missing += other.missing;
    }
}

impl RowFilter {
    /// Compiles `filter`; `formats` gives each field's number format (missing: dot decimal).
    ///
    /// # Errors
    /// The first condition that can't run: an empty value, a bad regex, a value that isn't
    /// a number.
    pub fn new(filter: &Filter, formats: &[NumberFormat]) -> Result<Self, FilterError> {
        let conds = filter
            .conditions
            .iter()
            .enumerate()
            .map(|(k, c)| {
                let format = formats.get(c.column).copied().unwrap_or_default();
                compile(c, filter.match_case, format).map_err(|message| FilterError {
                    condition: k,
                    message,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(RowFilter {
            conds,
            combine: filter.combine,
            only: filter.only.clone(),
        })
    }

    /// No conditions and no row set: every row passes.
    pub fn is_empty(&self) -> bool {
        self.conds.is_empty() && self.only.is_none()
    }

    /// No conditions (a row set may still narrow the rows).
    pub fn has_conditions(&self) -> bool {
        !self.conds.is_empty()
    }

    /// The rows the filter starts from, if not every row.
    pub fn only(&self) -> Option<&RowSet> {
        self.only.as_ref()
    }

    /// The last field any condition looks at.
    pub fn last_column(&self) -> Option<usize> {
        self.conds.iter().map(|c| c.column).max()
    }

    /// `true` if `record` passes. Every condition is tested (no short cut), so the counts
    /// don't depend on the order of the conditions.
    pub fn test(&self, record: &Record, counts: &mut FilterCounts) -> bool {
        let mut all = true;
        let mut any = false;
        for c in &self.conds {
            let ok = match record.get(c.column) {
                None => {
                    counts.missing += 1;
                    matches!(c.test, Test::Empty { negate: false })
                }
                Some(cell) => match &c.test {
                    Test::Pattern { re, negate } => re.is_match(cell) != *negate,
                    Test::Empty { negate } => cell.is_empty() != *negate,
                    Test::Range { low, high, format } => match read_number(cell, *format) {
                        Reading::Number(n) => {
                            low.is_none_or(|l| n.value >= l) && high.is_none_or(|h| n.value <= h)
                        }
                        Reading::Empty => false,
                        Reading::Text => {
                            counts.not_numbers += 1;
                            false
                        }
                    },
                },
            };
            all &= ok;
            any |= ok;
        }
        match self.combine {
            Combine::All => all,
            Combine::Any => any || self.conds.is_empty(),
        }
    }
}

fn compile(c: &Condition, match_case: bool, format: NumberFormat) -> Result<Compiled, String> {
    let pattern = |p: String, negate: bool| -> Result<Test, String> {
        let re = RegexBuilder::new(&p)
            .case_insensitive(!match_case)
            .unicode(true)
            .size_limit(SIZE_LIMIT)
            .build()
            .map_err(regex_message)?;
        Ok(Test::Pattern { re, negate })
    };
    let need_text = || {
        if c.value.is_empty() {
            Err(format!("Type the text for \"{}\".", c.op.label()))
        } else {
            Ok(())
        }
    };
    let number = |v: &str| -> Result<Decimal, String> {
        match read_number(v.as_bytes(), format) {
            Reading::Number(n) => Ok(n.value),
            _ => Err(format!(
                "Type a number for \"{}\" ({} in this column).",
                c.op.label(),
                format.describe()
            )),
        }
    };
    let test = match c.op {
        FilterOp::Contains | FilterOp::NotContains => {
            need_text()?;
            pattern(regex::escape(&c.value), c.op == FilterOp::NotContains)?
        }
        // Equality of the whole cell; an empty value means an empty cell.
        FilterOp::Equals | FilterOp::NotEquals => pattern(
            format!(r"\A(?:{})\z", regex::escape(&c.value)),
            c.op == FilterOp::NotEquals,
        )?,
        FilterOp::Regex => {
            need_text()?;
            pattern(c.value.clone(), false)?
        }
        FilterOp::Empty => Test::Empty { negate: false },
        FilterOp::NotEmpty => Test::Empty { negate: true },
        FilterOp::AtLeast => Test::Range {
            low: Some(number(&c.value)?),
            high: None,
            format,
        },
        FilterOp::AtMost => Test::Range {
            low: None,
            high: Some(number(&c.value)?),
            format,
        },
        FilterOp::Between => {
            let (a, b) = (number(&c.value)?, number(&c.value2)?);
            Test::Range {
                low: Some(a.min(b)),
                high: Some(a.max(b)),
                format,
            }
        }
    };
    Ok(Compiled {
        column: c.column,
        test,
    })
}

fn regex_message(e: regex::Error) -> String {
    match e {
        regex::Error::Syntax(text) => {
            let reason = text
                .lines()
                .find_map(|l| l.trim().strip_prefix("error: "))
                .unwrap_or("it can't be read");
            format!("This regular expression isn't valid: {reason}.")
        }
        regex::Error::CompiledTooBig(_) => {
            "This regular expression is too large to run. Make it simpler.".to_owned()
        }
        _ => "This regular expression isn't valid: it can't be read.".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::FieldParser;

    fn rec(line: &str) -> Record {
        let mut r = Record::default();
        FieldParser::new(b',').parse(line.as_bytes(), &mut r);
        r
    }

    fn cond(column: usize, op: FilterOp, value: &str) -> Condition {
        Condition {
            column,
            op,
            value: value.to_owned(),
            value2: String::new(),
        }
    }

    fn passes(f: &Filter, line: &str) -> bool {
        RowFilter::new(f, &[])
            .unwrap()
            .test(&rec(line), &mut FilterCounts::default())
    }

    fn one(c: Condition) -> Filter {
        Filter {
            conditions: vec![c],
            ..Filter::default()
        }
    }

    #[test]
    fn text_operators() {
        let f = one(cond(1, FilterOp::Contains, "ÉCO"));
        assert!(passes(&f, "1,une école"));
        assert!(!passes(&f, "1,ecole"));
        let mut cased = f.clone();
        cased.match_case = true;
        assert!(!passes(&cased, "1,une école"));
        assert!(passes(&one(cond(1, FilterOp::NotContains, "x")), "1,abc"));
        assert!(!passes(&one(cond(1, FilterOp::NotContains, "b")), "1,abc"));
        let eq = one(cond(0, FilterOp::Equals, "a.b"));
        assert!(passes(&eq, "A.B,z"));
        assert!(!passes(&eq, "a.bc,z"));
        assert!(!passes(&eq, "axb,z"));
        assert!(passes(&one(cond(0, FilterOp::Equals, "")), ",z"));
        assert!(passes(&one(cond(0, FilterOp::NotEquals, "a")), "b,z"));
        let re = one(cond(0, FilterOp::Regex, r"^\d{3}$"));
        assert!(passes(&re, "007,z"));
        assert!(!passes(&re, "0071,z"));
        assert!(passes(&one(cond(1, FilterOp::Empty, "")), "1,"));
        assert!(passes(&one(cond(1, FilterOp::NotEmpty, "")), "1, "));
        // A quoted cell is tested as it reads.
        assert!(passes(&one(cond(1, FilterOp::Equals, "a,b")), "1,\"a,b\""));
    }

    #[test]
    fn number_operators_and_counts() {
        let f = Filter {
            conditions: vec![Condition {
                column: 1,
                op: FilterOp::Between,
                value: "100".into(),
                value2: "-5".into(),
            }],
            ..Filter::default()
        };
        let rf = RowFilter::new(&f, &[]).unwrap();
        let mut n = FilterCounts::default();
        assert!(!rf.test(&rec("a,\"$1,000.00\""), &mut n));
        assert!(rf.test(&rec("a,100.000"), &mut n));
        assert!(rf.test(&rec("a,(5)"), &mut n));
        assert!(!rf.test(&rec("a,-5.01"), &mut n));
        assert!(!rf.test(&rec("a,n/a"), &mut n));
        assert!(!rf.test(&rec("a,007"), &mut n));
        assert!(!rf.test(&rec("a,"), &mut n));
        assert!(!rf.test(&rec("a"), &mut n));
        assert_eq!(
            n,
            FilterCounts {
                not_numbers: 2,
                missing: 1
            }
        );
        // The column's format applies to cells and to the value typed.
        let ge = one(cond(0, FilterOp::AtLeast, "1.000,5"));
        let rf = RowFilter::new(&ge, &[NumberFormat::Comma]).unwrap();
        assert!(rf.test(&rec("\"1.000,50\""), &mut FilterCounts::default()));
        assert!(!rf.test(&rec("\"1.000,49\""), &mut FilterCounts::default()));
        let le = one(cond(0, FilterOp::AtMost, "0.1"));
        assert!(passes(&le, "0.10"));
        assert!(!passes(&le, "0.1000000000000000000000000001"));
    }

    #[test]
    fn all_or_any() {
        let mut f = Filter {
            conditions: vec![
                cond(0, FilterOp::Equals, "AAPL"),
                cond(1, FilterOp::AtLeast, "10"),
            ],
            ..Filter::default()
        };
        assert!(passes(&f, "AAPL,12"));
        assert!(!passes(&f, "AAPL,9"));
        assert!(!passes(&f, "MSFT,12"));
        f.combine = Combine::Any;
        assert!(passes(&f, "AAPL,9"));
        assert!(passes(&f, "MSFT,12"));
        assert!(!passes(&f, "MSFT,9"));
        // Missing fields fail, except "is empty".
        assert!(passes(&one(cond(3, FilterOp::Empty, "")), "a"));
        assert!(!passes(&one(cond(3, FilterOp::NotContains, "x")), "a"));
        // No conditions: everything passes.
        assert!(passes(&Filter::default(), "a"));
        assert!(passes(
            &Filter {
                combine: Combine::Any,
                ..Filter::default()
            },
            "a"
        ));
    }

    #[test]
    fn errors_name_the_condition() {
        let f = Filter {
            conditions: vec![
                cond(0, FilterOp::Contains, "x"),
                cond(0, FilterOp::Regex, "(abc"),
            ],
            ..Filter::default()
        };
        let e = RowFilter::new(&f, &[]).unwrap_err();
        assert_eq!(e.condition, 1);
        assert_eq!(
            e.message,
            "This regular expression isn't valid: unclosed group."
        );
        let e = RowFilter::new(&one(cond(0, FilterOp::AtLeast, "abc")), &[]).unwrap_err();
        assert_eq!(
            e.message,
            "Type a number for \"number ≥\" (dot decimal (1,234.56) in this column)."
        );
        let e = RowFilter::new(&one(cond(0, FilterOp::Contains, "")), &[]).unwrap_err();
        assert_eq!(e.message, "Type the text for \"contains\".");
    }
}
