//! ISO 8601 dates and times in cells, for sorting: `2024-03-01`, `2024-03-01T09:30`,
//! `2024-03-01 09:30:15.250`, `2024-03-01T09:30:15Z`, `2024-03-01T13:30:15+04:00`.
//!
//! A time with an offset is moved to UTC, so `10:00+04:00` sorts with `06:00Z`. A time
//! without an offset is taken as it is written (as UTC), and a date alone is its midnight.
//! Spaces and tabs around the value are ignored. Anything else is not a date.

/// A point in time: seconds since 1970-01-01T00:00:00 UTC, then nanoseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Instant {
    /// Whole seconds (negative before 1970).
    pub secs: i64,
    /// Nanoseconds, `0..1_000_000_000`.
    pub nanos: u32,
}

/// Reads `cell` as an ISO 8601 date or date and time.
///
/// # Example
/// ```
/// use rowray_core::view::read_iso_date;
///
/// let a = read_iso_date(b"2024-03-01T10:00:00+04:00").unwrap();
/// let b = read_iso_date(b"2024-03-01T06:00:00Z").unwrap();
/// assert_eq!(a, b);
/// assert!(read_iso_date(b"2024-02-30").is_none());
/// assert!(read_iso_date(b"01/03/2024").is_none());
/// ```
pub fn read_iso_date(cell: &[u8]) -> Option<Instant> {
    let s = trim(cell);
    if s.len() < 10 || s.len() > 40 {
        return None;
    }
    let mut p = Parser { s, i: 0 };
    let year = p.digits(4)?;
    p.byte(b'-')?;
    let month = p.digits(2)?;
    p.byte(b'-')?;
    let day = p.digits(2)?;
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    let mut secs = days_from_civil(year, month, day) * 86_400;
    let mut nanos = 0;
    if p.done() {
        return Some(Instant { secs, nanos });
    }
    match p.next()? {
        b'T' | b't' | b' ' => {}
        _ => return None,
    }
    let hour = p.digits(2)?;
    p.byte(b':')?;
    let minute = p.digits(2)?;
    let mut second = 0;
    if p.peek() == Some(b':') {
        p.i += 1;
        second = p.digits(2)?;
        if matches!(p.peek(), Some(b'.' | b',')) {
            p.i += 1;
            nanos = p.fraction()?;
        }
    }
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    secs += hour * 3600 + minute * 60 + second;
    match p.next() {
        None => {}
        Some(b'Z' | b'z') => {}
        Some(sign @ (b'+' | b'-')) => {
            let oh = p.digits(2)?;
            if p.peek() == Some(b':') {
                p.i += 1;
            }
            let om = if p.done() { 0 } else { p.digits(2)? };
            if oh > 23 || om > 59 {
                return None;
            }
            let offset = oh * 3600 + om * 60;
            secs += if sign == b'+' { -offset } else { offset };
        }
        Some(_) => return None,
    }
    p.done().then_some(Instant { secs, nanos })
}

fn trim(cell: &[u8]) -> &[u8] {
    let is_space = |b: &u8| *b == b' ' || *b == b'\t';
    let start = cell.iter().position(|b| !is_space(b)).unwrap_or(cell.len());
    let end = cell
        .iter()
        .rposition(|b| !is_space(b))
        .map_or(start, |e| e + 1);
    &cell[start..end]
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn done(&self) -> bool {
        self.i >= self.s.len()
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.i += 1;
        Some(b)
    }

    fn byte(&mut self, want: u8) -> Option<()> {
        (self.next()? == want).then_some(())
    }

    /// Exactly `n` ASCII digits.
    fn digits(&mut self, n: usize) -> Option<i64> {
        let part = self.s.get(self.i..self.i + n)?;
        let mut v = 0i64;
        for &b in part {
            if !b.is_ascii_digit() {
                return None;
            }
            v = v * 10 + i64::from(b - b'0');
        }
        self.i += n;
        Some(v)
    }

    /// 1 to 9 digits of a fraction of a second, as nanoseconds.
    fn fraction(&mut self) -> Option<u32> {
        let start = self.i;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.i += 1;
        }
        let digits = &self.s[start..self.i];
        if digits.is_empty() || digits.len() > 9 {
            return None;
        }
        let mut v = 0u32;
        for &b in digits {
            v = v * 10 + u32::from(b - b'0');
        }
        Some(v * 10u32.pow(9 - digits.len() as u32))
    }
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 if is_leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> Option<Instant> {
        read_iso_date(s.as_bytes())
    }

    #[test]
    fn dates_and_times() {
        assert_eq!(at("1970-01-01"), Some(Instant { secs: 0, nanos: 0 }));
        assert_eq!(at("1970-01-02").unwrap().secs, 86_400);
        assert_eq!(at("1969-12-31").unwrap().secs, -86_400);
        assert_eq!(at("2000-03-01").unwrap().secs, 951_868_800);
        assert_eq!(at(" 2024-02-29 "), at("2024-02-29T00:00"));
        assert_eq!(
            at("2024-03-01 09:30").unwrap().secs % 86_400,
            9 * 3600 + 30 * 60
        );
        assert_eq!(at("2024-03-01T09:30:15.25").unwrap().nanos, 250_000_000);
        assert_eq!(at("2024-03-01T09:30:15,000000001").unwrap().nanos, 1);
        assert_eq!(at("2024-03-01T10:00:00+04:00"), at("2024-03-01T06:00:00Z"));
        assert_eq!(at("2024-03-01T10:00:00+0400"), at("2024-03-01T06:00:00Z"));
        assert_eq!(at("2024-03-01T02:00:00-04"), at("2024-03-01T06:00:00z"));
        assert!(at("2024-03-01T09:30:15.5Z") > at("2024-03-01T09:30:15.25Z"));
    }

    #[test]
    fn not_dates() {
        for s in [
            "",
            "2024",
            "2024-3-01",
            "2023-02-29",
            "2024-13-01",
            "2024-00-10",
            "2024-04-31",
            "2024-03-01T24:00",
            "2024-03-01T09:60",
            "2024-03-01T09",
            "2024-03-01X09:30",
            "01/03/2024",
            "2024-03-01T09:30:15.",
            "2024-03-01T09:30:15.1234567890",
            "2024-03-01T09:30+25:00",
            "2024-03-01T09:30Zx",
            "２０２４-03-01",
            "20240301",
        ] {
            assert_eq!(at(s), None, "{s}");
        }
    }
}
