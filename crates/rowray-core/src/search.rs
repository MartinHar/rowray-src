//! Search (step 08): which cells of a file match a query, counted exactly and streamed in
//! file order while the search runs.
//!
//! A query compiles to one [`Matcher`]: a `regex::bytes` pattern tested against each cell
//! as stored (quotes removed). Plain text is escaped; case-insensitive search uses Unicode
//! simple case folding; whole word means no letter, digit or `_` right before or after.
//!
//! The unit of a result is a matching cell: a cell with the text twice counts once.
//!
//! Plain text without a `"` is first looked for in each row's raw bytes. A row without a
//! quote character splits into its cells byte for byte, so if its raw text lacks the text,
//! none of its cells has it, and it is skipped without being parsed. Every other row (with
//! a quote, or any row for a regex) is parsed and checked cell by cell.

use std::ops::Range;

use rayon::prelude::*;
use regex::bytes::{Regex, RegexBuilder};

use crate::edit::{Edits, Rows};
use crate::error::Error;
use crate::job::{CancelToken, Progress};
use crate::record::{FieldParser, Record};
use crate::stats::CellRef;
use crate::{CsvSource, RowIndex};

/// Matching cells kept by the app (the count is always exact; see [`search`]).
pub const MAX_KEPT: usize = 1_000_000;
/// Rows per unit of work (cancel and progress between units).
const CHUNK_ROWS: u64 = 4096;
/// Units per thread in one batch: a batch is handed over when all its units are done.
const UNITS_PER_THREAD: usize = 4;
/// Compiled size limit of a pattern (the `regex` default is 10 MB).
const SIZE_LIMIT: usize = 32 << 20;

/// Plain text or a regular expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SearchMode {
    /// The text as typed.
    #[default]
    Plain,
    /// A regular expression (`regex` crate syntax).
    Regex,
}

/// What to look for.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct SearchQuery {
    /// The text or pattern.
    pub text: String,
    /// Plain or regex.
    pub mode: SearchMode,
    /// Upper and lower case differ.
    pub match_case: bool,
    /// Only whole words: no letter, digit or `_` right before or after.
    pub whole_word: bool,
    /// One field (0-based), or `None` for all of them.
    pub column: Option<usize>,
}

/// A compiled [`SearchQuery`].
///
/// # Example
/// ```
/// use rowray_core::search::{Matcher, SearchMode, SearchQuery};
///
/// let query = SearchQuery {
///     text: "pay".into(),
///     whole_word: true,
///     ..SearchQuery::default()
/// };
/// let m = Matcher::new(&query)?;
/// assert!(m.is_match(b"to PAY now"));
/// assert!(!m.is_match(b"payment"));
/// # Ok::<(), rowray_core::Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct Matcher {
    cell: Regex,
    /// For plain text without `"`: the text alone, looked for in raw rows.
    prefilter: Option<Regex>,
    column: Option<usize>,
}

impl Matcher {
    /// Compiles `query`.
    ///
    /// # Errors
    /// [`Error::EmptySearch`] for empty text, [`Error::BadRegex`] for a pattern that isn't
    /// valid, [`Error::SearchTooBig`] for one too large to compile.
    pub fn new(query: &SearchQuery) -> Result<Self, Error> {
        if query.text.is_empty() {
            return Err(Error::EmptySearch);
        }
        let body = match query.mode {
            SearchMode::Plain => regex::escape(&query.text),
            SearchMode::Regex => query.text.clone(),
        };
        let pattern = if query.whole_word {
            format!(r"\b{{start-half}}(?:{body})\b{{end-half}}")
        } else {
            body
        };
        let cell = build(&pattern, query.match_case)?;
        let prefilter = (query.mode == SearchMode::Plain && !query.text.contains('"'))
            .then(|| build(&regex::escape(&query.text), query.match_case))
            .transpose()?;
        Ok(Matcher {
            cell,
            prefilter,
            column: query.column,
        })
    }

    /// `true` if `cell` (as stored, unquoted) matches.
    pub fn is_match(&self, cell: &[u8]) -> bool {
        self.cell.is_match(cell)
    }

    /// Where `cell` first matches (a byte range), if it does.
    pub fn find_first(&self, cell: &[u8]) -> Option<Range<usize>> {
        self.cell.find(cell).map(|m| m.range())
    }

    /// `cell` with every match replaced by `with`, or `None` if nothing matches. With
    /// `expand` (regex mode), `$1`, `${name}` and `$$` in `with` stand for groups and `$`;
    /// otherwise `with` is put in as it is.
    pub fn replace(&self, cell: &[u8], with: &[u8], expand: bool) -> Option<Vec<u8>> {
        if !self.cell.is_match(cell) {
            return None;
        }
        let out = if expand {
            self.cell.replace_all(cell, with)
        } else {
            self.cell.replace_all(cell, regex::bytes::NoExpand(with))
        };
        Some(out.into_owned())
    }

    /// The field searched, or `None` for all.
    pub fn column(&self) -> Option<usize> {
        self.column
    }

    /// `false` if `raw` (a row as stored) certainly has no matching cell, without parsing it.
    pub(crate) fn may_match_row(&self, raw: &[u8]) -> bool {
        match &self.prefilter {
            Some(p) => memchr::memchr(b'"', raw).is_some() || p.is_match(raw),
            None => true,
        }
    }
}

fn build(pattern: &str, match_case: bool) -> Result<Regex, Error> {
    RegexBuilder::new(pattern)
        .case_insensitive(!match_case)
        .unicode(true)
        .size_limit(SIZE_LIMIT)
        .build()
        .map_err(|e| match e {
            regex::Error::CompiledTooBig(_) => Error::SearchTooBig,
            regex::Error::Syntax(text) => Error::BadRegex {
                reason: syntax_reason(&text),
            },
            _ => Error::BadRegex {
                reason: "it can't be read".to_owned(),
            },
        })
}

/// The `error: …` line of a `regex` syntax message (the rest repeats the pattern).
fn syntax_reason(text: &str) -> String {
    text.lines()
        .find_map(|l| l.trim().strip_prefix("error: "))
        .map_or_else(|| "it can't be read".to_owned(), str::to_owned)
}

/// The text to search and how it is split.
#[derive(Debug, Clone, Copy)]
pub struct Haystack<'a> {
    /// The file's rows with their edits (row numbers are logical).
    pub rows: Rows<'a>,
    /// The rows to search, in this order (a [`RowView`](crate::view::RowView)'s rows), or
    /// `None` for every row in order. Results are positions in this list.
    pub view: Option<&'a [u32]>,
}

impl<'a> Haystack<'a> {
    /// The text of an opened file.
    pub fn of(source: &'a CsvSource, index: &'a RowIndex) -> Self {
        Haystack::of_rows(Rows::of(source, index))
    }

    /// The same text with `edits` on top.
    #[must_use]
    pub fn with_edits(self, edits: &'a Edits) -> Self {
        Haystack {
            rows: self.rows.with_edits(edits),
            ..self
        }
    }

    /// Every row of `rows`.
    pub fn of_rows(rows: Rows<'a>) -> Self {
        Haystack { rows, view: None }
    }

    /// Field delimiter.
    #[inline]
    pub fn delimiter(&self) -> u8 {
        self.rows.delimiter()
    }

    /// Row `row` (logical) as a record to parse, with its edits. Empty past the end.
    #[inline]
    pub fn raw(&self, row: u64) -> &'a [u8] {
        self.rows.raw(row)
    }

    /// Row `row` without cell changes (a file row with its line end). Empty past the end.
    #[inline]
    pub fn original(&self, row: u64) -> &'a [u8] {
        self.rows.original(row)
    }

    /// Searches only `view`, in its order (positions in it become the result rows).
    pub fn with_rows(self, view: Option<&'a [u32]>) -> Self {
        Haystack { view, ..self }
    }

    /// Rows searched.
    pub fn len(&self) -> u64 {
        self.view
            .map_or_else(|| self.rows.row_count(), |r| r.len() as u64)
    }

    /// No rows to search.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The (logical) row at position `pos`.
    pub fn file_row(&self, pos: u64) -> u64 {
        match self.view {
            Some(r) => usize::try_from(pos)
                .ok()
                .and_then(|i| r.get(i))
                .map_or(u64::MAX, |&x| u64::from(x)),
            None => pos,
        }
    }
}

/// Matching cells found by one batch of work, in file order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchBatch {
    /// Matching cells kept (by row, then field), after those of earlier batches.
    pub hits: Vec<CellRef>,
    /// Matching cells in this batch, kept or not.
    pub count: u64,
}

/// The whole search.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SearchSummary {
    /// Matching cells.
    pub count: u64,
    /// Matching cells handed over in batches (the first ones, at most `keep`).
    pub kept: usize,
}

/// Searches every data row (header excluded), or the rows of `hay.view` in their order
/// (then a result's row is its position in that list). Matching cells are handed to `on_batch` in
/// file order as each batch finishes; only the first `keep` are listed, the rest counted.
/// Runs on all cores; progress counts rows.
///
/// # Errors
/// [`Error::Cancelled`] when `cancel` is set (batches already handed over stay valid).
pub fn search(
    hay: &Haystack<'_>,
    matcher: &Matcher,
    keep: usize,
    cancel: &CancelToken,
    progress: &Progress,
    mut on_batch: impl FnMut(SearchBatch),
) -> Result<SearchSummary, Error> {
    let rows = hay.len();
    progress.reset(rows);
    let units: Vec<Range<u64>> = (0..rows)
        .step_by(CHUNK_ROWS as usize)
        .map(|a| a..(a + CHUNK_ROWS).min(rows))
        .collect();
    let per_batch = rayon::current_num_threads().max(1) * UNITS_PER_THREAD;
    let mut summary = SearchSummary::default();
    for group in units.chunks(per_batch) {
        cancel.check()?;
        let room = keep - summary.kept;
        let parts: Vec<Result<SearchBatch, Error>> = group
            .par_iter()
            .map_init(
                || (FieldParser::new(hay.delimiter()), Record::default()),
                |(parser, record), unit| {
                    cancel.check()?;
                    let b = scan(hay, matcher, unit.clone(), room, parser, record);
                    progress.add(unit.end - unit.start);
                    Ok(b)
                },
            )
            .collect();
        let mut batch = SearchBatch::default();
        for part in parts {
            let part = part?;
            batch.count += part.count;
            let take = (room - batch.hits.len()).min(part.hits.len());
            batch.hits.extend_from_slice(&part.hits[..take]);
        }
        summary.count += batch.count;
        summary.kept += batch.hits.len();
        on_batch(batch);
    }
    Ok(summary)
}

/// Matching cells of data rows `rows`; at most `room` kept.
fn scan(
    hay: &Haystack<'_>,
    matcher: &Matcher,
    rows: Range<u64>,
    room: usize,
    parser: &mut FieldParser,
    record: &mut Record,
) -> SearchBatch {
    let mut out = SearchBatch::default();
    for row in rows {
        let raw = hay.raw(hay.file_row(row));
        if !matcher.may_match_row(raw) {
            continue;
        }
        parser.parse(raw, record);
        hay.rows.project(record);
        let mut found = |field: usize| {
            out.count += 1;
            if out.hits.len() < room {
                out.hits.push(CellRef { row, field });
            }
        };
        match matcher.column {
            Some(c) => {
                if record.get(c).is_some_and(|f| matcher.is_match(f)) {
                    found(c);
                }
            }
            None => {
                for (i, f) in record.iter().enumerate() {
                    if matcher.is_match(f) {
                        found(i);
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(text: &str, mode: SearchMode, case: bool, word: bool) -> SearchQuery {
        SearchQuery {
            text: text.to_owned(),
            mode,
            match_case: case,
            whole_word: word,
            column: None,
        }
    }

    fn m(text: &str, mode: SearchMode, case: bool, word: bool) -> Matcher {
        Matcher::new(&q(text, mode, case, word)).unwrap()
    }

    #[test]
    fn plain_text_is_literal() {
        let p = m("a.b(", SearchMode::Plain, true, false);
        assert!(p.is_match(b"xa.b(y"));
        assert!(!p.is_match(b"axb("));
        let p = m("$100", SearchMode::Plain, true, false);
        assert!(p.is_match(b"cost $100"));
    }

    #[test]
    fn case_folding_is_unicode() {
        let p = m("ÉCOLE", SearchMode::Plain, false, false);
        assert!(p.is_match("une école".as_bytes()));
        assert!(!m("ÉCOLE", SearchMode::Plain, true, false).is_match("école".as_bytes()));
        assert!(m("needle_common", SearchMode::Plain, false, false).is_match(b"NEEDLE_COMMON"));
        assert!(!m("needle_common", SearchMode::Plain, true, false).is_match(b"Needle_Common"));
    }

    #[test]
    fn whole_words() {
        let p = m("pay", SearchMode::Plain, false, true);
        assert!(p.is_match(b"pay"));
        assert!(p.is_match(b"to pay."));
        assert!(p.is_match(b"(pay)"));
        assert!(!p.is_match(b"payment"));
        assert!(!p.is_match(b"repay"));
        assert!(!p.is_match(b"pay_day"));
        assert!(!p.is_match(b"pay2"));
        assert!(!p.is_match("payé".as_bytes()));
        // Text that starts or ends with a non-word character.
        assert!(m("-5", SearchMode::Plain, true, true).is_match(b"x -5 y"));
        assert!(!m("-5", SearchMode::Plain, true, true).is_match(b"-50"));
        assert!(m("100%", SearchMode::Plain, true, true).is_match(b"is 100% done"));
        assert!(!m("100%", SearchMode::Plain, true, true).is_match(b"100%x"));
        // A regex with alternatives is one word as a whole.
        let r = m("cat|dog", SearchMode::Regex, true, true);
        assert!(r.is_match(b"a dog"));
        assert!(!r.is_match(b"dogs"));
    }

    #[test]
    fn regex_anchors_are_the_cell() {
        let r = m(r"^\d{3}$", SearchMode::Regex, true, false);
        assert!(r.is_match(b"007"));
        assert!(!r.is_match(b"0071"));
        assert!(!r.is_match(b"a\n007"));
        assert!(m("(?m)^007$", SearchMode::Regex, true, false).is_match(b"a\n007"));
    }

    #[test]
    fn errors_are_clear() {
        let e = Matcher::new(&q("(abc", SearchMode::Regex, true, false)).unwrap_err();
        assert_eq!(
            e.to_string(),
            "This regular expression isn't valid: unclosed group."
        );
        assert!(Matcher::new(&q("(abc", SearchMode::Plain, true, false)).is_ok());
        let e = Matcher::new(&q("a{99999}{99999}", SearchMode::Regex, true, false)).unwrap_err();
        assert!(
            matches!(e, Error::SearchTooBig | Error::BadRegex { .. }),
            "{e}"
        );
        assert!(matches!(
            Matcher::new(&q("", SearchMode::Plain, true, false)),
            Err(Error::EmptySearch)
        ));
    }

    #[test]
    fn first_range() {
        let p = m("ab", SearchMode::Plain, false, false);
        assert_eq!(p.find_first(b"xAbab"), Some(1..3));
        assert_eq!(p.find_first(b"xa"), None);
        let w = m("ab", SearchMode::Plain, false, true);
        assert_eq!(w.find_first(b"abc ab"), Some(4..6));
        assert_eq!(
            m("x*", SearchMode::Regex, true, false).find_first(b"ab"),
            Some(0..0)
        );
    }

    #[test]
    fn prefilter_keeps_rows_with_quotes() {
        let p = m("bc", SearchMode::Plain, true, false);
        // `"ab"cd` reads as `abcd`: the raw text has no `bc`, the cell has.
        assert!(p.may_match_row(b"1,\"ab\"cd\n"));
        assert!(!p.may_match_row(b"1,abd\n"));
        assert!(p.may_match_row(b"1,xbcx\n"));
        // Regex: always parsed.
        assert!(m("bc", SearchMode::Regex, true, false).may_match_row(b"1,abd\n"));
    }
}
