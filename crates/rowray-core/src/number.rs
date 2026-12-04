//! Reading numbers from cells (overview.md → Rules for numbers). The one number parser of
//! Rowray: totals, and later sort, filter and compare, all use it. Values are exact
//! [`Decimal`]s, never floats.
//!
//! | Cell | Reading |
//! |---|---|
//! | `1234.56`, `-5`, `+5`, `1e3` | number |
//! | `1,234.56` | number in a dot-decimal column (the default) |
//! | `1.234,56` | number in a comma-decimal column |
//! | `$100`, `€100`, `100 USD`, `AMD 100` | number with a currency |
//! | `(50)` | -50 |
//! | `12%` | 0.12, marked as a percent |
//! | `007` | text (a leading-zero integer is likely an ID) |
//! | empty | empty |
//! | anything else, or past [`Decimal`] precision | text |
//!
//! Spaces and tabs around the value are ignored; a cell of only spaces is text.

use rust_decimal::Decimal;

/// Longest cell read as a number; longer cells are text without a look.
pub const MAX_NUMBER_BYTES: usize = 128;
/// Most digits after the point a [`Decimal`] holds.
const MAX_SCALE: i64 = 28;
/// Largest [`Decimal`] mantissa (96 bits).
const MAX_MANTISSA: u128 = (1 << 96) - 1;
/// Largest exponent read (`1e60`); anything past it can't be a [`Decimal`] anyway.
const MAX_EXPONENT: i64 = 60;

/// How a column writes decimals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NumberFormat {
    /// `1,234.56`: dot decimal, comma thousands (the default).
    #[default]
    Dot,
    /// `1.234,56`: comma decimal, dot thousands.
    Comma,
}

impl NumberFormat {
    /// (thousands separator, decimal separator).
    fn separators(self) -> (u8, u8) {
        match self {
            NumberFormat::Dot => (b',', b'.'),
            NumberFormat::Comma => (b'.', b','),
        }
    }

    /// Name for the UI, with an example.
    pub fn describe(self) -> &'static str {
        match self {
            NumberFormat::Dot => "dot decimal (1,234.56)",
            NumberFormat::Comma => "comma decimal (1.234,56)",
        }
    }
}

/// A currency, by its ISO 4217 code. Symbols are read as the code they most often mean
/// (`$` as USD).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Currency([u8; 3]);

impl Currency {
    /// The three-letter code.
    pub fn code(&self) -> &str {
        // The bytes always come from CODES or SYMBOLS: ASCII uppercase.
        std::str::from_utf8(&self.0).unwrap_or("???")
    }
}

impl std::fmt::Display for Currency {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

/// Currency codes read before or after a number (`AMD 100`, `100 USD`). Other three-letter
/// words (`100 PCS`) leave the cell as text.
const CODES: &[&[u8; 3]] = &[
    b"USD", b"EUR", b"GBP", b"JPY", b"CHF", b"CNY", b"AMD", b"RUB", b"AUD", b"CAD", b"NZD", b"SEK",
    b"NOK", b"DKK", b"ISK", b"PLN", b"CZK", b"HUF", b"RON", b"BGN", b"TRY", b"UAH", b"GEL", b"AZN",
    b"KZT", b"BYN", b"MDL", b"RSD", b"ALL", b"MKD", b"BAM", b"UZS", b"KGS", b"TJS", b"TMT", b"INR",
    b"PKR", b"BDT", b"LKR", b"NPR", b"IDR", b"MYR", b"SGD", b"HKD", b"TWD", b"KRW", b"THB", b"VND",
    b"PHP", b"AED", b"SAR", b"QAR", b"KWD", b"BHD", b"OMR", b"ILS", b"JOD", b"LBP", b"IQD", b"IRR",
    b"EGP", b"MAD", b"TND", b"DZD", b"ZAR", b"NGN", b"KES", b"GHS", b"MXN", b"BRL", b"ARS", b"CLP",
    b"COP", b"PEN", b"UYU", b"BTC", b"ETH",
];

/// Currency symbols and the code each is read as.
const SYMBOLS: &[(&str, &[u8; 3])] = &[
    ("$", b"USD"),
    ("€", b"EUR"),
    ("£", b"GBP"),
    ("¥", b"JPY"),
    ("₹", b"INR"),
    ("֏", b"AMD"),
    ("₽", b"RUB"),
    ("₩", b"KRW"),
    ("₺", b"TRY"),
    ("₴", b"UAH"),
    ("₾", b"GEL"),
    ("₪", b"ILS"),
    ("₫", b"VND"),
    ("₸", b"KZT"),
    ("₦", b"NGN"),
    ("₱", b"PHP"),
    ("฿", b"THB"),
];

/// A number read from a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Number {
    /// The exact value (`12%` is 0.12, `(50)` is -50). Trailing zeros are kept (`12.30`).
    pub value: Decimal,
    /// The currency written with it, if any.
    pub currency: Option<Currency>,
    /// Written as a percent.
    pub percent: bool,
}

/// What a cell holds, for totals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// Nothing at all (not counted).
    Empty,
    /// A number.
    Number(Number),
    /// Anything else (counted, and skipped by totals).
    Text,
}

/// Reads `cell` (bytes as stored) with the rules of `format`.
///
/// # Example
/// ```
/// use rowray_core::{NumberFormat, Reading, read_number};
/// use rust_decimal::Decimal;
///
/// let Reading::Number(n) = read_number(b"(1,234.50)", NumberFormat::Dot) else { panic!() };
/// assert_eq!(n.value, Decimal::new(-123450, 2));
/// assert_eq!(read_number(b"007", NumberFormat::Dot), Reading::Text);
/// assert_eq!(read_number(b"", NumberFormat::Dot), Reading::Empty);
/// ```
pub fn read_number(cell: &[u8], format: NumberFormat) -> Reading {
    if cell.is_empty() {
        return Reading::Empty;
    }
    if cell.len() > MAX_NUMBER_BYTES {
        return Reading::Text;
    }
    parse(cell, format).map_or(Reading::Text, Reading::Number)
}

fn parse(cell: &[u8], format: NumberFormat) -> Option<Number> {
    let mut s = cell.trim_ascii();
    let mut negative = false;
    let mut paren = false;
    let mut signed = false;
    let mut currency = None;
    if let Some(inner) = strip_parens(s) {
        (negative, paren, s) = (true, true, inner.trim_ascii());
    }
    // Before the digits: a sign and a currency, in either order (`-$5`, `$-5`).
    loop {
        if !signed
            && !paren
            && let Some((neg, rest)) = strip_sign(s)
        {
            (negative, signed, s) = (neg, true, rest);
            continue;
        }
        if currency.is_none()
            && let Some((c, rest)) = currency_prefix(s)
        {
            (currency, s) = (Some(c), rest.trim_ascii_start());
            continue;
        }
        break;
    }
    // After the digits: a percent sign or a currency.
    let mut percent = false;
    if let Some(rest) = s.strip_suffix(b"%") {
        (percent, s) = (true, rest.trim_ascii_end());
    } else if currency.is_none()
        && let Some((c, rest)) = currency_suffix(s)
    {
        (currency, s) = (Some(c), rest.trim_ascii_end());
    }
    if percent && currency.is_some() {
        return None;
    }
    // Brackets inside a currency: `$(50)`, `(50) USD`.
    if !paren
        && !signed
        && let Some(inner) = strip_parens(s)
    {
        (negative, s) = (true, inner.trim_ascii());
    }
    let value = decimal(s, format, negative, if percent { 2 } else { 0 })?;
    Some(Number {
        value,
        currency,
        percent,
    })
}

fn strip_parens(s: &[u8]) -> Option<&[u8]> {
    s.strip_prefix(b"(")?.strip_suffix(b")")
}

/// A leading `-`, `+` or `−` (U+2212): (negative, rest).
fn strip_sign(s: &[u8]) -> Option<(bool, &[u8])> {
    match s {
        [b'-', rest @ ..] => Some((true, rest)),
        [b'+', rest @ ..] => Some((false, rest)),
        [0xE2, 0x88, 0x92, rest @ ..] => Some((true, rest)),
        _ => None,
    }
}

fn currency_prefix(s: &[u8]) -> Option<(Currency, &[u8])> {
    for (sym, code) in SYMBOLS {
        if let Some(rest) = s.strip_prefix(sym.as_bytes()) {
            return Some((Currency(**code), rest));
        }
    }
    let (code, rest) = s.split_first_chunk::<3>()?;
    // A code must be followed by a space, a sign, a bracket or a digit (`USD100`).
    let next_ok = rest
        .first()
        .is_some_and(|b| matches!(b, b' ' | b'\t' | b'-' | b'+' | b'(' | b'0'..=b'9'));
    (next_ok && CODES.contains(&code)).then_some((Currency(*code), rest))
}

fn currency_suffix(s: &[u8]) -> Option<(Currency, &[u8])> {
    for (sym, code) in SYMBOLS {
        if let Some(rest) = s.strip_suffix(sym.as_bytes()) {
            return Some((Currency(**code), rest));
        }
    }
    let (rest, code) = s.split_last_chunk::<3>()?;
    let before_ok = rest
        .last()
        .is_some_and(|b| matches!(b, b' ' | b'\t' | b')' | b'0'..=b'9'));
    (before_ok && CODES.contains(&code)).then_some((Currency(*code), rest))
}

/// Digits with an optional thousands grouping, decimal part and exponent, as an exact
/// decimal. `extra_scale` divides by a power of ten (2 for a percent).
fn decimal(s: &[u8], format: NumberFormat, negative: bool, extra_scale: i64) -> Option<Decimal> {
    let (group, point) = format.separators();
    let (mantissa, exponent) = match s.iter().position(|b| matches!(b, b'e' | b'E')) {
        Some(i) => (&s[..i], Some(exponent(&s[i + 1..])?)),
        None => (s, None),
    };
    let (int, frac) = match mantissa.iter().position(|&b| b == point) {
        Some(i) => (&mantissa[..i], Some(&mantissa[i + 1..])),
        None => (mantissa, None),
    };
    let frac = frac.unwrap_or(&[]);
    if !frac.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let grouped = int.contains(&group);
    if grouped && (exponent.is_some() || !valid_grouping(int, group)) {
        return None;
    }
    let digits = || int.iter().copied().filter(|&b| b != group);
    if !digits().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let int_len = digits().count();
    if int_len + frac.len() == 0 {
        return None;
    }
    // `007`, `00.5`: a leading-zero integer is text (likely an ID).
    if int_len > 1 && int.first() == Some(&b'0') {
        return None;
    }
    let mut m: u128 = 0;
    for b in digits().chain(frac.iter().copied()) {
        m = m.checked_mul(10)?.checked_add(u128::from(b - b'0'))?;
        if m > MAX_MANTISSA {
            return None;
        }
    }
    let mut scale = frac.len() as i64 - exponent.unwrap_or(0) + extra_scale;
    while scale < 0 {
        m = m.checked_mul(10).filter(|&v| v <= MAX_MANTISSA)?;
        scale += 1;
    }
    if m == 0 {
        scale = scale.min(MAX_SCALE);
    }
    while scale > MAX_SCALE && m.is_multiple_of(10) {
        m /= 10;
        scale -= 1;
    }
    if scale > MAX_SCALE {
        return None;
    }
    let signed = if negative && m != 0 {
        -(m as i128)
    } else {
        m as i128
    };
    Decimal::try_from_i128_with_scale(signed, scale as u32).ok()
}

/// `3`, `+3`, `-12`: at most 4 digits, at most [`MAX_EXPONENT`].
fn exponent(s: &[u8]) -> Option<i64> {
    let (neg, digits) = match s {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        _ => (false, s),
    };
    if digits.is_empty() || digits.len() > 4 || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let v = digits
        .iter()
        .fold(0i64, |acc, b| acc * 10 + i64::from(b - b'0'));
    (v <= MAX_EXPONENT).then_some(if neg { -v } else { v })
}

/// `1,234,567`: a first group of 1 to 3 digits, then groups of exactly 3.
fn valid_grouping(int: &[u8], group: u8) -> bool {
    let mut parts = int.split(|&b| b == group);
    let first_ok = parts.next().is_some_and(|p| (1..=3).contains(&p.len()));
    first_ok && parts.all(|p| p.len() == 3)
}

/// Votes for the format a column most likely uses, cell by cell: comma decimal wins when
/// more cells read as numbers only that way than only the other way. Cells that read the
/// same both ways (`1234`) or both ways differently (`1,234`) don't vote.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FormatVote {
    dot: u32,
    comma: u32,
}

impl FormatVote {
    /// Counts one cell.
    pub fn add(&mut self, cell: &[u8]) {
        let d = matches!(read_number(cell, NumberFormat::Dot), Reading::Number(_));
        let c = matches!(read_number(cell, NumberFormat::Comma), Reading::Number(_));
        match (d, c) {
            (true, false) => self.dot += 1,
            (false, true) => self.comma += 1,
            _ => {}
        }
    }

    /// The winner (dot decimal on a tie).
    pub fn result(&self) -> NumberFormat {
        if self.comma > self.dot {
            NumberFormat::Comma
        } else {
            NumberFormat::Dot
        }
    }
}

/// The format a column most likely uses, from some of its cells (see [`FormatVote`]).
pub fn detect_format<'a>(cells: impl IntoIterator<Item = &'a [u8]>) -> NumberFormat {
    let mut vote = FormatVote::default();
    for cell in cells {
        vote.add(cell);
    }
    vote.result()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn num(cell: &str, format: NumberFormat) -> Option<Number> {
        match read_number(cell.as_bytes(), format) {
            Reading::Number(n) => Some(n),
            _ => None,
        }
    }

    fn value(cell: &str, format: NumberFormat) -> Option<String> {
        num(cell, format).map(|n| n.value.to_string())
    }

    #[test]
    fn every_rule_of_the_manifest_table() {
        for case in gen_fixtures::numbers::number_cases() {
            let got = read_number(case.raw.as_bytes(), NumberFormat::Dot);
            match case.kind.as_str() {
                "number" => {
                    let Reading::Number(n) = got else {
                        panic!("{:?} ({}) read as {got:?}", case.raw, case.note)
                    };
                    let want = Decimal::from_str(case.value.as_deref().unwrap()).unwrap();
                    assert_eq!(n.value, want, "{:?} ({})", case.raw, case.note);
                }
                "text" => assert_eq!(got, Reading::Text, "{:?} ({})", case.raw, case.note),
                "empty" => assert_eq!(got, Reading::Empty, "{:?}", case.raw),
                other => panic!("unknown kind {other}"),
            }
        }
    }

    #[test]
    fn table() {
        use NumberFormat::{Comma, Dot};
        let cases: &[(&str, NumberFormat, Option<&str>)] = &[
            // Plain and signed.
            ("1234.56", Dot, Some("1234.56")),
            ("  42  ", Dot, Some("42")),
            ("\t-3\t", Dot, Some("-3")),
            ("−7", Dot, Some("-7")),
            ("-0", Dot, Some("0")),
            ("0.000", Dot, Some("0.000")),
            (".5", Dot, Some("0.5")),
            ("5.", Dot, Some("5")),
            ("12.30", Dot, Some("12.30")),
            // Exponent.
            ("1E3", Dot, Some("1000")),
            ("1.5e-2", Dot, Some("0.015")),
            ("2e+2", Dot, Some("200")),
            ("1e", Dot, None),
            ("1e99", Dot, None),
            ("e5", Dot, None),
            // Grouping.
            ("1,234,567.89", Dot, Some("1234567.89")),
            ("12,345", Dot, Some("12345")),
            ("1,23", Dot, None),
            ("1,2345", Dot, None),
            (",123", Dot, None),
            ("1,234e3", Dot, None),
            ("1.234,56", Dot, None),
            ("1.234,56", Comma, Some("1234.56")),
            ("1234,5", Comma, Some("1234.5")),
            ("0,5", Comma, Some("0.5")),
            ("1.234.567", Comma, Some("1234567")),
            ("1,234.56", Comma, None),
            ("0.5", Comma, None),
            ("-1.000,00 €", Comma, Some("-1000.00")),
            // Currency.
            ("-$5", Dot, Some("-5")),
            ("$-5", Dot, Some("-5")),
            ("$ 1,000.50", Dot, Some("1000.50")),
            ("USD100", Dot, Some("100")),
            ("100USD", Dot, Some("100")),
            ("100 €", Dot, Some("100")),
            ("$(50)", Dot, Some("-50")),
            ("(50) USD", Dot, Some("-50")),
            ("($50)", Dot, Some("-50")),
            ("100 PCS", Dot, None),
            ("$$5", Dot, None),
            ("USD", Dot, None),
            ("$", Dot, None),
            ("5 USD EUR", Dot, None),
            // Brackets and percent.
            ("(1,234.50)", Dot, Some("-1234.50")),
            ("(-5)", Dot, None),
            ("()", Dot, None),
            ("50%", Dot, Some("0.50")),
            ("-12.5 %", Dot, Some("-0.125")),
            ("(10%)", Dot, Some("-0.10")),
            ("10%%", Dot, None),
            ("$10%", Dot, None),
            // Leading zeros.
            ("007", Dot, None),
            ("-007", Dot, None),
            ("00.5", Dot, None),
            ("0", Dot, Some("0")),
            ("0e5", Dot, Some("0")),
            // Not numbers.
            ("", Dot, None),
            ("   ", Dot, None),
            ("-", Dot, None),
            ("+", Dot, None),
            (".", Dot, None),
            ("1.2.3", Dot, None),
            ("1 000", Dot, None),
            ("NaN", Dot, None),
            ("inf", Dot, None),
            ("0x10", Dot, None),
            ("2024-01-31", Dot, None),
            ("12:30", Dot, None),
            ("--5", Dot, None),
            // Precision limits: 28 decimals and 96-bit mantissas.
            (
                "79228162514264337593543950335",
                Dot,
                Some("79228162514264337593543950335"),
            ),
            ("79228162514264337593543950336", Dot, None),
            (
                "0.0000000000000000000000000001",
                Dot,
                Some("0.0000000000000000000000000001"),
            ),
            ("0.00000000000000000000000000001", Dot, None),
            ("1e-28", Dot, Some("0.0000000000000000000000000001")),
            ("1e-29", Dot, None),
            ("1e28", Dot, Some("10000000000000000000000000000")),
            ("1e29", Dot, None),
        ];
        for (cell, format, want) in cases {
            assert_eq!(
                value(cell, *format).as_deref(),
                *want,
                "{cell:?} as {format:?}"
            );
        }
    }

    #[test]
    fn currencies_and_percent_are_reported() {
        let code = |s: &str| num(s, NumberFormat::Dot).and_then(|n| n.currency);
        assert_eq!(code("$1").map(|c| c.to_string()).as_deref(), Some("USD"));
        assert_eq!(code("1 USD").map(|c| c.to_string()).as_deref(), Some("USD"));
        assert_eq!(code("€1").map(|c| c.to_string()).as_deref(), Some("EUR"));
        assert_eq!(code("AMD 1").map(|c| c.to_string()).as_deref(), Some("AMD"));
        assert_eq!(code("1"), None);
        assert!(num("12%", NumberFormat::Dot).unwrap().percent);
        assert!(!num("12", NumberFormat::Dot).unwrap().percent);
    }

    #[test]
    fn long_and_invalid_cells_are_text() {
        let long = "1".repeat(MAX_NUMBER_BYTES + 1);
        assert_eq!(
            read_number(long.as_bytes(), NumberFormat::Dot),
            Reading::Text
        );
        assert_eq!(read_number(b"\xff12", NumberFormat::Dot), Reading::Text);
        assert_eq!(read_number(b"1\x002", NumberFormat::Dot), Reading::Text);
    }

    #[test]
    fn format_detection() {
        let cells = |v: &[&'static str]| v.iter().map(|s| s.as_bytes()).collect::<Vec<_>>();
        assert_eq!(
            detect_format(cells(&["1.5", "2", "1,234"])),
            NumberFormat::Dot
        );
        assert_eq!(
            detect_format(cells(&["1,5", "2", "1.234,50", "x"])),
            NumberFormat::Comma
        );
        assert_eq!(detect_format(cells(&["1,234", "10"])), NumberFormat::Dot);
        assert_eq!(detect_format(cells(&[])), NumberFormat::Dot);
    }

    proptest::proptest! {
        /// Any decimal written plainly, grouped, with a currency or in brackets reads back
        /// as itself.
        #[test]
        fn written_decimals_read_back(m in -(1i64 << 62)..(1i64 << 62), scale in 0u32..10) {
            let d = Decimal::new(m, scale);
            let plain = d.to_string();
            proptest::prop_assert_eq!(num(&plain, NumberFormat::Dot).map(|n| n.value), Some(d));
            let comma = plain.replace('.', ",");
            proptest::prop_assert_eq!(num(&comma, NumberFormat::Comma).map(|n| n.value), Some(d));
            let grouped = group(&plain);
            proptest::prop_assert_eq!(num(&grouped, NumberFormat::Dot).map(|n| n.value), Some(d));
            let abs = d.abs().to_string();
            let bracket = format!("(${abs})");
            proptest::prop_assert_eq!(num(&bracket, NumberFormat::Dot).map(|n| n.value), Some(-d.abs()));
        }

        /// Nothing panics, and a number always prints and reads back as the same value.
        #[test]
        fn any_text_is_safe(s in "[-+()$€%.,eE0-9 USDA]{0,24}") {
            for format in [NumberFormat::Dot, NumberFormat::Comma] {
                if let Reading::Number(n) = read_number(s.as_bytes(), format) {
                    let again = num(&n.value.to_string(), NumberFormat::Dot).map(|n| n.value);
                    // `-0.5` prints as `-0.5`; leading-zero rule doesn't apply to `0.x`.
                    proptest::prop_assert_eq!(again, Some(n.value));
                }
            }
        }
    }

    /// `-1234567.5` → `-1,234,567.5`.
    fn group(plain: &str) -> String {
        let (sign, rest) = plain.strip_prefix('-').map_or(("", plain), |r| ("-", r));
        let (int, frac) = rest
            .split_once('.')
            .map_or((rest, None), |(i, f)| (i, Some(f)));
        let mut out = String::new();
        for (i, c) in int.chars().enumerate() {
            if i > 0 && (int.len() - i) % 3 == 0 {
                out.push(',');
            }
            out.push(c);
        }
        match frac {
            Some(f) => format!("{sign}{out}.{f}"),
            None => format!("{sign}{out}"),
        }
    }
}
