//! The number rules from `docs/specs/overview.md` as test cases (dot-decimal column format).

use crate::manifest::NumberCase;

/// Every rule in the overview table, plus edge cases.
pub fn number_cases() -> Vec<NumberCase> {
    let n = |raw: &str, v: &str, note: &str| NumberCase {
        raw: raw.to_owned(),
        value: Some(v.to_owned()),
        kind: "number".to_owned(),
        note: note.to_owned(),
    };
    let t = |raw: &str, kind: &str, note: &str| NumberCase {
        raw: raw.to_owned(),
        value: None,
        kind: kind.to_owned(),
        note: note.to_owned(),
    };
    vec![
        n("1234.56", "1234.56", "plain decimal"),
        n("-5", "-5", "negative integer"),
        n("+5", "5", "explicit plus"),
        n("1e3", "1000", "exponent"),
        n(
            "1,234.56",
            "1234.56",
            "thousands separator (dot decimal format)",
        ),
        n("$100", "100", "currency symbol prefix"),
        n("€100", "100", "euro symbol prefix"),
        n("100 USD", "100", "currency code suffix"),
        n("AMD 100", "100", "currency code prefix"),
        n("(50)", "-50", "accounting negative"),
        n("12%", "0.12", "percent"),
        n("0", "0", "zero alone is a number"),
        n("0.5", "0.5", "leading zero before the point is a number"),
        n("12.30", "12.30", "trailing zero kept as stored"),
        n("-0.01", "-0.01", "small negative"),
        t("007", "text", "leading-zero integer: likely an ID"),
        t("", "empty", "empty cell: not counted"),
        t("abc", "text", "not a number: skipped"),
        t("12abc", "text", "number followed by text: skipped"),
        t(
            "123456789012345678901234567890123",
            "text",
            "beyond decimal precision: skipped",
        ),
    ]
}
