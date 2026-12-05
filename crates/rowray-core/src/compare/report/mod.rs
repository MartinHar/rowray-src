//! Compare reports (step 13): the differences as a CSV file ([`write_diff_csv`]) and a
//! self-contained HTML report ([`write_html_report`]) to attach to a ticket.
//!
//! Both read cell text from the two files as they go (only the rows written), and write
//! values exactly as stored. Write them to a file with
//! [`write_new_file`](crate::export::write_new_file), which never overwrites a compared
//! file.

mod csv;
mod html;

use std::time::{SystemTime, UNIX_EPOCH};

pub use csv::write_diff_csv;
pub use html::{REPORT_ROWS, write_html_report};

use super::{CompareKey, CompareOptions, Comparison, DiffRow, Side, Status, column_names};
use crate::record::{FieldParser, Record};

/// Rows between checks for cancel (and progress updates).
const CHECK_ROWS: u64 = 4096;

/// What a report is made from: the two files, the options the comparison ran with and its
/// result.
#[derive(Debug, Clone, Copy)]
pub struct ReportInput<'a> {
    pub a: Side<'a>,
    pub b: Side<'a>,
    pub options: &'a CompareOptions,
    pub comparison: &'a Comparison,
}

impl ReportInput<'_> {
    /// File names (without their folder) of A and B.
    fn names(&self) -> (String, String) {
        let name = |s: &Side| {
            s.source
                .path()
                .file_name()
                .map_or_else(|| "file".to_owned(), |n| n.to_string_lossy().into_owned())
        };
        (name(&self.a), name(&self.b))
    }

    /// Column names of A and B.
    fn columns(&self) -> (Vec<String>, Vec<String>) {
        let names =
            |s: &Side| column_names(s.source.bytes(), s.index, s.source.dialect().delimiter);
        (names(&self.a), names(&self.b))
    }

    /// Key column pairs (indexes into the plan's pairs); empty when matched by row number.
    fn key_pairs(&self) -> Vec<usize> {
        match &self.options.key {
            CompareKey::Columns(k) => k
                .iter()
                .copied()
                .filter(|&k| k < self.options.columns.pairs.len())
                .collect(),
            CompareKey::RowNumber => Vec::new(),
        }
    }

    /// Changed, added and removed rows, in the result's order.
    fn differences(&self) -> impl Iterator<Item = &DiffRow> {
        self.comparison
            .rows()
            .iter()
            .filter(|r| r.status() != Status::Unchanged)
    }

    /// Number of changed, added and removed rows.
    fn difference_count(&self) -> u64 {
        let c = &self.comparison.counts;
        c.changed + c.added + c.removed
    }
}

/// Reads data rows of one file.
struct Rows<'a> {
    side: Side<'a>,
    parser: FieldParser,
    record: Record,
}

impl<'a> Rows<'a> {
    fn new(side: Side<'a>) -> Self {
        Rows {
            side,
            parser: FieldParser::new(side.source.dialect().delimiter),
            record: Record::default(),
        }
    }

    /// Data row `row` (0-based); an empty record if it isn't there.
    fn read(&mut self, row: u64) -> &Record {
        let raw = self
            .side
            .index
            .row_range(row)
            .and_then(|r| self.side.source.bytes().get(r))
            .unwrap_or(&[]);
        self.parser.parse(raw, &mut self.record);
        &self.record
    }
}

/// Status word used in both reports.
fn status_word(s: Status) -> &'static str {
    match s {
        Status::Changed => "changed",
        Status::Added => "added",
        Status::Removed => "removed",
        Status::Unchanged => "same",
    }
}

/// `time` as `2026-12-05 09:41 UTC`.
pub fn utc_stamp(time: SystemTime) -> String {
    let secs = time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let (y, m, d) = civil_from_days(days);
    let rest = secs % 86_400;
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        rest / 3600,
        rest % 3600 / 60
    )
}

/// Year, month, day of a day count since 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    // `d` is 1..=31 and `m` 1..=12, so the casts can't fail.
    (
        y,
        u32::try_from(m).unwrap_or(1),
        u32::try_from(d).unwrap_or(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn utc_stamp_reads_the_calendar() {
        assert_eq!(utc_stamp(UNIX_EPOCH), "1970-01-01 00:00 UTC");
        // 2024-02-29 13:05:00 UTC (a leap day).
        let t = UNIX_EPOCH + Duration::from_secs(1_709_211_900);
        assert_eq!(utc_stamp(t), "2024-02-29 13:05 UTC");
    }

    #[test]
    fn html_escaping_covers_markup_and_quotes() {
        let mut h = String::new();
        html::esc(&mut h, "<script>alert('x')</script> & \"q\"");
        assert_eq!(
            h,
            "&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt; &amp; &quot;q&quot;"
        );
    }
}
