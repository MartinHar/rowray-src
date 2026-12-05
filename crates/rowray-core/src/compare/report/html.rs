//! The self-contained HTML report: one file with inline styles, no script and no external
//! resource, so it opens offline in any browser. Every text taken from the files (names
//! and values) is HTML-escaped.

use std::fmt::Write as _;
use std::io::{self, Write};

use super::{CHECK_ROWS, ReportInput, Rows};
use crate::compare::{Duplicate, Status, Tolerance};
use crate::error::Error;
use crate::job::{CancelToken, Progress};
use crate::record::Record;

/// Differences listed in the report at most (the total is always stated).
pub const REPORT_ROWS: usize = 10_000;
/// Characters of one value shown; the rest is counted ("… 1 234 more characters").
const VALUE_CHARS: usize = 1_000;
/// Row numbers given as examples in a warning.
const EXAMPLES: usize = 10;
/// Bytes buffered before a write.
const FLUSH_AT: usize = 1 << 16;

const STYLE: &str = "
:root{--bg:#fff;--text:#1d1d1f;--muted:#6e6e73;--line:#e3e3e8;--head:#f5f5f7;--chg:#9a5b00;
--add:#1b7f3b;--del:#c0362c;--addbg:#eaf6ee;--delbg:#fcecea;--warn:#fff6e0}
@media (prefers-color-scheme:dark){:root{--bg:#1c1c1e;--text:#f2f2f7;--muted:#a1a1a6;
--line:#3a3a3c;--head:#2c2c2e;--chg:#ffb340;--add:#4cd472;--del:#ff6961;--addbg:#16301f;
--delbg:#3a1c1a;--warn:#3a3020}}
*{box-sizing:border-box}
body{margin:0;padding:28px 36px;background:var(--bg);color:var(--text);
font:14px/1.45 -apple-system,BlinkMacSystemFont,'Segoe UI',system-ui,sans-serif}
h1{font-size:24px;margin:0 0 4px}h2{font-size:16px;margin:28px 0 8px}
.sub,.muted{color:var(--muted)}
table{border-collapse:collapse;margin:4px 0}
th,td{border-bottom:1px solid var(--line);padding:5px 12px 5px 0;text-align:left;vertical-align:top}
th{font-weight:600;background:var(--head);padding-left:6px}td:first-child{padding-left:6px}
td.n,th.n{text-align:right;font-variant-numeric:tabular-nums;white-space:nowrap}
td.k .v,td[class^=st-]{white-space:nowrap}
dl{display:grid;grid-template-columns:max-content 1fr;gap:4px 16px;margin:4px 0}
dt{color:var(--muted)}dd{margin:0}
.warn{background:var(--warn);padding:8px 12px;border-radius:6px;margin:4px 0}
.v{white-space:pre-wrap;word-break:break-word;font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;font-size:13px}
.empty{color:var(--muted);font-style:italic}
del{color:var(--del)}ins{color:var(--add);text-decoration:none}
.st-changed{color:var(--chg)}.st-added{color:var(--add)}.st-removed{color:var(--del)}
tr.added{background:var(--addbg)}tr.removed{background:var(--delbg)}
.chg{margin:1px 0}.col{font-weight:600;margin-right:6px}
details summary{cursor:pointer}
footer{margin-top:28px;color:var(--muted);font-size:12px}
@media print{body{padding:0}tr{break-inside:avoid}}
";

/// Writes the HTML report to `out`: files, options, summary, warnings, changes per column
/// and the first [`REPORT_ROWS`] differences (the total is stated). `generated` is the time
/// shown (see [`utc_stamp`](super::utc_stamp)). Returns the differences listed.
///
/// # Errors
/// [`Error::Cancelled`]; [`Error::Write`] if `out` fails.
pub fn write_html_report<W: Write>(
    input: &ReportInput,
    generated: &str,
    out: &mut W,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<u64, Error> {
    let io = |source: io::Error| Error::Write {
        place: "the report".to_owned(),
        source,
    };
    let mut h = String::with_capacity(FLUSH_AT * 2);
    let (file_a, file_b) = input.names();
    let total = input.difference_count();
    let c = &input.comparison.counts;

    h.push_str("<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">");
    h.push_str("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">");
    h.push_str("<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">");
    h.push_str("<title>Compare report: ");
    esc(&mut h, &file_a);
    h.push_str(" vs ");
    esc(&mut h, &file_b);
    let _ = write!(h, "</title><style>{STYLE}</style></head><body>\n<h1>");
    match total {
        0 => h.push_str("No differences"),
        1 => h.push_str("1 difference"),
        n => {
            let _ = write!(h, "{} differences", group(n));
        }
    }
    h.push_str("</h1><p class=\"sub\">");
    esc(&mut h, &file_a);
    h.push_str(" vs ");
    esc(&mut h, &file_b);
    let _ = writeln!(
        h,
        " · made {} with Rowray {}</p>",
        esc_str(generated),
        crate::VERSION
    );

    files(&mut h, input, &file_a, &file_b);
    summary(&mut h, c);
    options(&mut h, input);
    warnings(&mut h, input, &file_a, &file_b);
    per_column(&mut h, input);

    h.push_str("<h2>Differences</h2>\n<p class=\"muted\">");
    let listed = total.min(REPORT_ROWS as u64);
    if total == 0 {
        h.push_str("Every compared row is the same in both files.");
    } else if listed < total {
        let _ = write!(
            h,
            "The first {} of {} differences. Export the CSV of differences to get all of them.",
            group(listed),
            group(total)
        );
    } else {
        let _ = write!(h, "All {} listed.", group(total));
    }
    h.push_str(" Values are shown exactly as stored.</p>\n");
    out.write_all(h.as_bytes()).map_err(io)?;
    h.clear();

    if total > 0 {
        differences(
            &mut h, input, listed, &file_a, &file_b, out, cancel, progress,
        )?;
    }
    h.push_str("<footer>Made on this computer by Rowray. Nothing was sent anywhere.</footer>\n</body></html>\n");
    out.write_all(h.as_bytes()).map_err(io)?;
    out.flush().map_err(io)?;
    Ok(listed)
}

fn files(h: &mut String, input: &ReportInput, file_a: &str, file_b: &str) {
    h.push_str("<h2>Files</h2>\n<table><tr><th></th><th>File</th><th class=\"n\">Rows</th><th class=\"n\">Size</th></tr>\n");
    for (label, name, side) in [("A", file_a, &input.a), ("B", file_b, &input.b)] {
        let _ = write!(h, "<tr><td>{label}</td><td>");
        esc(h, name);
        let _ = writeln!(
            h,
            "</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
            group(side.index.row_count()),
            size(side.source.file_len())
        );
    }
    h.push_str("</table>\n");
}

fn summary(h: &mut String, c: &crate::compare::Counts) {
    h.push_str("<h2>Summary</h2>\n<table>");
    for (class, label, n) in [
        ("st-changed", "~ Changed", c.changed),
        ("st-added", "+ Added", c.added),
        ("st-removed", "− Removed", c.removed),
        ("", "= Same", c.unchanged),
    ] {
        let _ = writeln!(
            h,
            "<tr><td class=\"{class}\">{label}</td><td class=\"n\">{}</td></tr>",
            group(n)
        );
    }
    h.push_str("</table>\n");
}

fn options(h: &mut String, input: &ReportInput) {
    let (names_a, names_b) = input.columns();
    let o = input.options;
    let pairs = &o.columns.pairs;
    let name_a = |f: usize| names_a.get(f).map_or("", String::as_str);
    let name_b = |f: usize| names_b.get(f).map_or("", String::as_str);
    let list = |h: &mut String, names: &mut dyn Iterator<Item = &str>| {
        let mut first = true;
        for n in names {
            if !first {
                h.push_str(", ");
            }
            first = false;
            h.push_str("<b>");
            esc(h, n);
            h.push_str("</b>");
        }
        if first {
            h.push_str("none");
        }
    };
    h.push_str("<h2>Options</h2>\n<dl><dt>Rows matched by</dt><dd>");
    let keys = input.key_pairs();
    if keys.is_empty() {
        h.push_str("row number");
    } else {
        h.push_str(if keys.len() == 1 {
            "key column "
        } else {
            "key columns "
        });
        list(h, &mut keys.iter().map(|&k| name_a(pairs[k].a)));
    }
    let compared = pairs.len() - o.ignored.len().min(pairs.len());
    let _ = write!(
        h,
        "</dd>\n<dt>Columns compared</dt><dd>{}",
        group(compared as u64)
    );
    h.push_str(if o.columns.order_differs {
        ", paired by name (their order differs)"
    } else {
        ""
    });
    h.push_str("</dd>\n<dt>Not compared</dt><dd>");
    list(
        h,
        &mut o
            .ignored
            .iter()
            .filter_map(|&k| pairs.get(k))
            .map(|p| name_a(p.a)),
    );
    let renamed: Vec<_> = pairs
        .iter()
        .filter(|p| name_a(p.a) != name_b(p.b))
        .collect();
    if !renamed.is_empty() {
        h.push_str("</dd>\n<dt>Renamed</dt><dd>");
        for (i, p) in renamed.iter().enumerate() {
            if i > 0 {
                h.push_str(", ");
            }
            h.push_str("<b>");
            esc(h, name_a(p.a));
            h.push_str("</b> → <b>");
            esc(h, name_b(p.b));
            h.push_str("</b>");
        }
    }
    let mut values = Vec::new();
    if o.trim {
        values.push("spaces around values ignored".to_owned());
    }
    if o.ignore_case {
        values.push("upper and lower case ignored".to_owned());
    }
    match o.tolerance {
        Some(Tolerance::Absolute(v)) => values.push(format!("numbers may differ by {v}")),
        Some(Tolerance::Percent(v)) => values.push(format!("numbers may differ by {v} %")),
        None if o.numbers => values.push("numbers compared by value".to_owned()),
        None => {}
    }
    if values.is_empty() {
        values.push("exact, byte for byte".to_owned());
    }
    let _ = write!(
        h,
        "</dd>\n<dt>Values</dt><dd>{}</dd></dl>\n",
        esc_str(&values.join("; "))
    );
}

fn warnings(h: &mut String, input: &ReportInput, file_a: &str, file_b: &str) {
    let (names_a, names_b) = input.columns();
    let c = input.comparison;
    let mut lines: Vec<String> = Vec::new();
    for (dups, file) in [(&c.duplicates_a, file_a), (&c.duplicates_b, file_b)] {
        if !dups.is_empty() {
            lines.push(format!(
                "{} keys appear on more than one row of {} (first at rows {}). Their rows are paired in order.",
                group(dups.len() as u64),
                esc_str(file),
                examples(dups.iter().map(|d: &Duplicate| u64::from(d.first_row)), dups.len())
            ));
        }
    }
    for (empty, file) in [(&c.empty_keys_a, file_a), (&c.empty_keys_b, file_b)] {
        if !empty.is_empty() {
            let (rows, have) = if empty.len() == 1 {
                ("row", "has")
            } else {
                ("rows", "have")
            };
            lines.push(format!(
                "{} {rows} of {} {have} an empty key and {} not compared (rows {}).",
                group(empty.len() as u64),
                esc_str(file),
                if empty.len() == 1 { "was" } else { "were" },
                examples(empty.iter().map(|&r| u64::from(r)), empty.len())
            ));
        }
    }
    for (broken, file) in [(c.broken_a, file_a), (c.broken_b, file_b)] {
        if broken > 0 {
            lines.push(format!(
                "{} broken rows in {} (wrong number of fields or an open quote), compared as read.",
                group(broken),
                esc_str(file)
            ));
        }
    }
    let plan = &input.options.columns;
    for (only, names, file) in [
        (&plan.only_a, &names_a, file_a),
        (&plan.only_b, &names_b, file_b),
    ] {
        if !only.is_empty() {
            let list: Vec<String> = only
                .iter()
                .map(|&f| {
                    format!(
                        "<b>{}</b>",
                        esc_str(names.get(f).map_or("", String::as_str))
                    )
                })
                .collect();
            lines.push(format!(
                "Only in {}, not compared: {}.",
                esc_str(file),
                list.join(", ")
            ));
        }
    }
    if lines.is_empty() {
        return;
    }
    h.push_str("<h2>Warnings</h2>\n");
    for l in lines {
        let _ = writeln!(h, "<div class=\"warn\">{l}</div>");
    }
}

fn per_column(h: &mut String, input: &ReportInput) {
    let (names_a, _) = input.columns();
    let pairs = &input.options.columns.pairs;
    let changed = &input.comparison.changed_per_pair;
    if changed.iter().all(|&n| n == 0) {
        return;
    }
    h.push_str("<h2>Changes per column</h2>\n<table><tr><th>Column</th><th class=\"n\">Rows changed</th></tr>\n");
    for (k, &n) in changed.iter().enumerate().filter(|(_, n)| **n > 0) {
        let name = pairs
            .get(k)
            .and_then(|p| names_a.get(p.a))
            .map_or("", String::as_str);
        let _ = writeln!(
            h,
            "<tr><td>{}</td><td class=\"n\">{}</td></tr>",
            esc_str(name),
            group(n)
        );
    }
    h.push_str("</table>\n");
}

#[allow(clippy::too_many_arguments)]
fn differences<W: Write>(
    h: &mut String,
    input: &ReportInput,
    listed: u64,
    file_a: &str,
    file_b: &str,
    out: &mut W,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<(), Error> {
    let io = |source: io::Error| Error::Write {
        place: "the report".to_owned(),
        source,
    };
    let (names_a, _) = input.columns();
    let pairs = &input.options.columns.pairs;
    let keys = input.key_pairs();
    let name = |f: usize| names_a.get(f).map_or("", String::as_str);
    h.push_str("<table><tr><th class=\"n\">Row A</th><th class=\"n\">Row B</th><th>Status</th>");
    for &k in &keys {
        h.push_str("<th>");
        esc(h, name(pairs[k].a));
        h.push_str("</th>");
    }
    h.push_str("<th>Changes</th></tr>\n");
    let (mut ra, mut rb) = (Rows::new(input.a), Rows::new(input.b));
    progress.reset(listed);
    let mut copy_a = Record::default();
    for (n, row) in input.differences().take(listed as usize).enumerate() {
        if (n as u64).is_multiple_of(CHECK_ROWS) {
            cancel.check()?;
            progress.add(CHECK_ROWS.min(listed - n as u64));
        }
        let status = row.status();
        let (class, label) = match status {
            Status::Changed => ("changed", "~ Changed"),
            Status::Added => ("added", "+ Added"),
            Status::Removed => ("removed", "− Removed"),
            Status::Unchanged => ("", "= Same"),
        };
        let num = |r: Option<u64>| r.map_or_else(|| "—".to_owned(), |r| group(r + 1));
        let _ = write!(
            h,
            "<tr class=\"{class}\"><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"st-{class}\">{label}</td>",
            num(row.a()),
            num(row.b())
        );
        // The row's own record (A's, or B's for an added row) gives the key values.
        let (rec, from_b) = match (row.a(), row.b()) {
            (Some(a), _) => {
                copy_a.clone_from(ra.read(a));
                (&copy_a, false)
            }
            (None, Some(b)) => (rb.read(b), true),
            (None, None) => continue,
        };
        for &k in &keys {
            let f = if from_b { pairs[k].b } else { pairs[k].a };
            h.push_str("<td class=\"k\">");
            value(h, rec.get(f));
            h.push_str("</td>");
        }
        h.push_str("<td>");
        match status {
            Status::Changed => {
                let rec_b = row.b().map(|b| rb.read(b));
                for p in input.comparison.changed_pairs(row) {
                    h.push_str("<div class=\"chg\"><span class=\"col\">");
                    esc(h, name(pairs[p].a));
                    h.push_str("</span><del>");
                    value(h, copy_a.get(pairs[p].a));
                    h.push_str("</del> → <ins>");
                    value(h, rec_b.as_ref().and_then(|r| r.get(pairs[p].b)));
                    h.push_str("</ins></div>");
                }
            }
            Status::Added | Status::Removed => {
                let file = if from_b { file_b } else { file_a };
                h.push_str("<details><summary>Only in ");
                esc(h, file);
                h.push_str("</summary><dl>");
                let rec = if from_b {
                    row.b().map(|b| rb.read(b))
                } else {
                    Some(&copy_a)
                };
                for p in pairs {
                    h.push_str("<dt>");
                    esc(h, name(p.a));
                    h.push_str("</dt><dd>");
                    let f = if from_b { p.b } else { p.a };
                    value(h, rec.and_then(|r| r.get(f)));
                    h.push_str("</dd>");
                }
                h.push_str("</dl></details>");
            }
            Status::Unchanged => {}
        }
        h.push_str("</td></tr>\n");
        if h.len() >= FLUSH_AT {
            out.write_all(h.as_bytes()).map_err(io)?;
            h.clear();
        }
    }
    h.push_str("</table>\n");
    Ok(())
}

/// One value: escaped, at most [`VALUE_CHARS`] characters (the rest counted); empty and
/// missing values are named.
fn value(h: &mut String, v: Option<&[u8]>) {
    let Some(v) = v else {
        h.push_str("<span class=\"empty\">no value (broken row)</span>");
        return;
    };
    if v.is_empty() {
        h.push_str("<span class=\"empty\">empty</span>");
        return;
    }
    let text = String::from_utf8_lossy(v);
    h.push_str("<span class=\"v\">");
    match text.char_indices().nth(VALUE_CHARS) {
        Some((cut, _)) => {
            esc(h, &text[..cut]);
            let more = text[cut..].chars().count() as u64;
            let _ = write!(
                h,
                "</span><span class=\"empty\"> … {} more characters</span>",
                group(more)
            );
        }
        None => {
            esc(h, &text);
            h.push_str("</span>");
        }
    }
}

/// Appends `s` with `& < > " '` escaped.
pub(super) fn esc(h: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '&' => h.push_str("&amp;"),
            '<' => h.push_str("&lt;"),
            '>' => h.push_str("&gt;"),
            '"' => h.push_str("&quot;"),
            '\'' => h.push_str("&#39;"),
            c => h.push(c),
        }
    }
}

fn esc_str(s: &str) -> String {
    let mut h = String::with_capacity(s.len());
    esc(&mut h, s);
    h
}

/// `1234567` → `1 234 567`.
fn group(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

/// A file size: bytes, KB, MB or GB (1 000 based is not used: 1 KB = 1 024 bytes).
fn size(bytes: u64) -> String {
    const UNITS: [&str; 3] = ["KB", "MB", "GB"];
    if bytes < 1024 {
        return format!("{bytes} bytes");
    }
    let mut v = bytes as f64 / 1024.0;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    format!("{v:.1} {}", UNITS[unit])
}

/// Up to [`EXAMPLES`] row numbers (1-based), then "…" if there are more.
fn examples(rows: impl Iterator<Item = u64>, count: usize) -> String {
    let mut s: Vec<String> = rows.take(EXAMPLES).map(|r| group(r + 1)).collect();
    if count > EXAMPLES {
        s.push("…".to_owned());
    }
    s.join(", ")
}
