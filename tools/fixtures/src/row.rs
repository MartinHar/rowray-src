//! The `transactions` row model: 20 QA-shaped columns. Row `i` is a pure function of
//! `(seed, i, style)`; fields are written into reused buffers (no allocation per row).

use crate::pools::*;
use crate::rng::Rng;
use std::fmt::Write;

/// Column names, in file order.
pub const COLUMNS: [&str; 20] = [
    "id",
    "txn_ref",
    "account",
    "trade_date",
    "settle_time",
    "symbol",
    "side",
    "quantity",
    "price",
    "amount",
    "currency",
    "fee",
    "fx_rate",
    "status",
    "country",
    "email",
    "customer_name",
    "note",
    "tags",
    "active",
];

/// Column indexes used elsewhere.
pub mod col {
    pub const ID: usize = 0;
    pub const QUANTITY: usize = 7;
    pub const PRICE: usize = 8;
    pub const AMOUNT: usize = 9;
    pub const FEE: usize = 11;
    pub const FX_RATE: usize = 12;
    pub const STATUS: usize = 13;
    pub const CUSTOMER: usize = 16;
    pub const NOTE: usize = 17;
}

/// Numeric columns and their decimal scale (digits after the point).
pub const NUMERIC: [(usize, u32); 5] = [
    (col::QUANTITY, 0),
    (col::PRICE, 4),
    (col::AMOUNT, 2),
    (col::FEE, 2),
    (col::FX_RATE, 6),
];

/// First `id` value; row `i` has id `ID_BASE + i`.
pub const ID_BASE: u64 = 100_001;

/// The rare needle, in the note of every row with `i % RARE_EVERY == RARE_AT`.
pub const NEEDLE_RARE: &str = "NEEDLE_RARE";
pub const RARE_EVERY: u64 = 100_000;
pub const RARE_AT: u64 = 7;
/// The common needle (about 1 % of notes), also written as `Needle_Common` / `NEEDLE_COMMON`.
pub const NEEDLE_COMMON: &str = "needle_common";

/// Text and number style of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    /// Names and notes from the multi-script pools.
    pub unicode: bool,
    /// `1.234,56` style numbers (comma decimal, dot thousands in `amount`).
    pub comma_decimal: bool,
}

/// Which needle a row's note holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Needle {
    None,
    Rare,
    /// Common needle, exact lowercase spelling.
    Common,
    /// Common needle in another letter case.
    CommonOtherCase,
}

/// One generated row: the field texts plus the exact numbers behind them.
#[derive(Debug, Clone)]
pub struct Row {
    pub fields: [String; 20],
    /// Value of each `NUMERIC` column in minor units (`None` = empty cell).
    pub nums: [Option<i64>; 5],
    pub needle: Needle,
}

impl Default for Row {
    fn default() -> Self {
        Row {
            fields: std::array::from_fn(|_| String::with_capacity(32)),
            nums: [None; 5],
            needle: Needle::None,
        }
    }
}

impl Row {
    /// Field texts as `&str`.
    pub fn strs(&self) -> impl Iterator<Item = &str> {
        self.fields.iter().map(String::as_str)
    }

    /// True if any field holds a line break.
    pub fn has_newline(&self) -> bool {
        self.fields.iter().any(|f| f.contains('\n'))
    }
}

/// Fills `row` with row `i`. `write!` into a `String` cannot fail, so results are ignored.
pub fn fill(row: &mut Row, seed: u64, i: u64, style: Style) {
    let mut r = Rng::new(seed, 1, i);
    for f in &mut row.fields {
        f.clear();
    }
    let f = &mut row.fields;
    let _ = write!(f[0], "{}", ID_BASE + i);
    let _ = write!(f[1], "TX-{:010}", r.below(10_000_000_000));
    let _ = write!(f[2], "{:08}", r.below(100_000_000));
    let (y, m, d) = civil_from_days(DAY_2020_01_01 + r.below(6 * 365) as i64);
    let _ = write!(f[3], "{y:04}-{m:02}-{d:02}");
    let secs = r.below(86_400);
    let _ = write!(
        f[4],
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    );
    f[5].push_str(r.pick(SYMBOLS));
    f[6].push_str(if r.chance(1, 2) { "BUY" } else { "SELL" });

    let qty = r.range(1, 5_000);
    // Spread magnitudes: prices 1.0000 to 9999.9999, amounts 0.01 to 99999.99.
    let price_digits = r.range(5, 8) as u32;
    let price = r.range(10_000, 10i64.pow(price_digits) - 1);
    let amount_digits = r.range(2, 7) as u32;
    let mut amount = r.range(1, 10i64.pow(amount_digits) - 1);
    if r.chance(15, 100) {
        amount = -amount;
    }
    let fee = (!r.chance(1, 10)).then(|| r.range(0, 5_000));
    let fx = r.range(500_000, 2_000_000);
    row.nums = [Some(qty), Some(price), Some(amount), fee, Some(fx)];
    for (k, (c, scale)) in NUMERIC.iter().enumerate() {
        if let Some(v) = row.nums[k] {
            let grouped = style.comma_decimal && *c == col::AMOUNT;
            push_decimal(&mut f[*c], v, *scale, style.comma_decimal, grouped);
        }
    }

    f[10].push_str(r.pick(CURRENCIES));
    f[13].push_str(r.pick(STATUS));
    f[14].push_str(r.pick(COUNTRIES));

    let (first, first_ascii) = *r.pick(FIRST);
    let (last, last_ascii) = *r.pick(LAST);
    let _ = write!(
        f[15],
        "{}.{}{}@{}",
        &first_ascii[..1],
        last_ascii,
        r.below(100),
        r.pick(DOMAINS)
    );
    customer_name(&mut f[16], &mut r, first, last, style);
    row.needle = note(&mut f[17], &mut r, i, style);
    let (ntags, start) = (r.below(4) as usize, r.below(TAGS.len() as u64) as usize);
    for t in 0..ntags {
        if t > 0 {
            f[18].push(';');
        }
        f[18].push_str(TAGS[(start + t * 3) % TAGS.len()]);
    }
    f[19].push_str(match r.below(10) {
        0 => "",
        1..=6 => "true",
        _ => "false",
    });
}

fn customer_name(out: &mut String, r: &mut Rng, first: &str, last: &str, style: Style) {
    if style.unicode {
        out.push_str(r.pick(UNI_NAMES));
        return;
    }
    let _ = match r.below(100) {
        0..=69 => write!(out, "{first} {last}"),
        70..=84 => write!(out, "{last}, {first}"),
        85..=96 => write!(out, "{} {}", r.pick(COMPANY), r.pick(COMPANY_SUFFIX)),
        _ => write!(
            out,
            "{} \"Prime\" {}",
            r.pick(COMPANY),
            r.pick(COMPANY_SUFFIX)
        ),
    };
}

fn note(out: &mut String, r: &mut Rng, i: u64, style: Style) -> Needle {
    let words = if style.unicode { UNI_WORDS } else { WORDS };
    if r.chance(5, 100) {
        // Empty note, unless it must carry the rare needle.
        if i % RARE_EVERY == RARE_AT {
            out.push_str(NEEDLE_RARE);
            return Needle::Rare;
        }
        return Needle::None;
    }
    let n = r.range(3, 8);
    let comma_at = r.chance(3, 100).then(|| r.range(1, n - 1));
    let newline_at = r.chance(1, 200).then(|| r.range(1, n - 1));
    let quote_at = r.chance(1, 100).then(|| r.range(0, n - 1));
    for w in 0..n {
        if w > 0 {
            if Some(w) == newline_at {
                out.push('\n');
            } else if Some(w) == comma_at {
                out.push_str(", ");
            } else {
                out.push(' ');
            }
        }
        let word = r.pick(words);
        if Some(w) == quote_at {
            let _ = write!(out, "\"{word}\"");
        } else {
            out.push_str(word);
        }
    }
    if i % RARE_EVERY == RARE_AT {
        out.push_str(" NEEDLE_RARE");
        Needle::Rare
    } else if r.chance(1, 100) {
        match r.below(10) {
            0..=6 => {
                out.push_str(" needle_common");
                Needle::Common
            }
            7 | 8 => {
                out.push_str(" Needle_Common");
                Needle::CommonOtherCase
            }
            _ => {
                out.push_str(" NEEDLE_COMMON");
                Needle::CommonOtherCase
            }
        }
    } else {
        Needle::None
    }
}

/// Writes `v / 10^scale` exactly. `comma` swaps the decimal point for a comma; `grouped` adds
/// `.` thousands separators (only used with `comma`).
pub fn push_decimal(out: &mut String, v: i64, scale: u32, comma: bool, grouped: bool) {
    if v < 0 {
        out.push('-');
    }
    let a = v.unsigned_abs();
    let p = 10u64.pow(scale);
    let (int, frac) = (a / p, a % p);
    let digits = int.to_string();
    if grouped {
        for (k, ch) in digits.chars().enumerate() {
            if k > 0 && (digits.len() - k).is_multiple_of(3) {
                out.push('.');
            }
            out.push(ch);
        }
    } else {
        out.push_str(&digits);
    }
    if scale > 0 {
        out.push(if comma { ',' } else { '.' });
        let _ = write!(out, "{frac:0width$}", width = scale as usize);
    }
}

/// Exact decimal text of `v / 10^scale` (for manifest sums).
pub fn decimal_string(v: i128, scale: u32) -> String {
    let p = 10u128.pow(scale);
    let a = v.unsigned_abs();
    let sign = if v < 0 { "-" } else { "" };
    if scale == 0 {
        format!("{sign}{a}")
    } else {
        format!("{sign}{}.{:0w$}", a / p, a % p, w = scale as usize)
    }
}

/// Days from 1970-01-01 to 2020-01-01.
const DAY_2020_01_01: i64 = 18_262;

/// Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimals() {
        let s = |v, sc, c, g| {
            let mut o = String::new();
            push_decimal(&mut o, v, sc, c, g);
            o
        };
        assert_eq!(s(123_456, 2, false, false), "1234.56");
        assert_eq!(s(-5, 2, false, false), "-0.05");
        assert_eq!(s(123_456_789, 2, true, true), "1.234.567,89");
        assert_eq!(s(7, 0, false, false), "7");
        assert_eq!(decimal_string(-1_005, 2), "-10.05");
        assert_eq!(decimal_string(12, 0), "12");
    }

    #[test]
    fn dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(DAY_2020_01_01), (2020, 1, 1));
        assert_eq!(civil_from_days(DAY_2020_01_01 + 59), (2020, 2, 29));
    }

    #[test]
    fn rows_are_reproducible() {
        let (mut a, mut b) = (Row::default(), Row::default());
        fill(&mut a, 42, 1234, Style::default());
        fill(&mut b, 9, 0, Style::default());
        fill(&mut b, 42, 1234, Style::default());
        assert_eq!(a.fields, b.fields);
        assert_eq!(a.fields[0], "101235");
    }
}
