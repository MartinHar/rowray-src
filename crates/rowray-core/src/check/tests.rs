use super::*;
use crate::detect_dialect;

fn run(text: &[u8], converted: bool) -> FileCheck {
    let dialect = detect_dialect(text);
    let index = RowIndex::build(text, &dialect, &CancelToken::new(), &Progress::default()).unwrap();
    let hay = Haystack {
        text,
        delimiter: dialect.delimiter,
        index: &index,
        rows: None,
        edits: &crate::edit::NO_EDITS,
    };
    check_file(
        &hay,
        converted,
        &[],
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap()
}

fn find<'a>(c: &'a FileCheck, kind: &FindingKind) -> Option<&'a Finding> {
    c.findings.iter().find(|f| &f.kind == kind)
}

fn rows(f: Option<&Finding>) -> Vec<u32> {
    f.map(|f| f.rows.to_vec()).unwrap_or_default()
}

#[test]
fn a_clean_file_has_no_findings() {
    let c = run(b"id,name\n1,a\n2,b\n", false);
    assert!(c.findings.is_empty(), "{:?}", c.findings);
    assert_eq!(c.rows, 2);
    assert_eq!(c.header_names, Some(2));
    assert_eq!(
        c.line_ends,
        LineEnds {
            lf: 3,
            ..LineEnds::default()
        }
    );
    assert_eq!(c.columns.len(), 2);
}

#[test]
fn every_row_finding() {
    let text = b"id,name,id,\n\
        1,a,x,y\n\
        2, b,x,y\n\
        3,a,x\n\
        4,a,x,y,z\n\
        ,,,\n\
        6,a\xff,x,y\r\n\
        \n\
        \n\
        8,a,x,y\n\
        9,c,x,y,z\n\
        10,\"never closed\n";
    let c = run(text, false);
    // Breaking first: field counts (most rows first), then the quote.
    let kinds: Vec<&FindingKind> = c.findings.iter().map(|f| &f.kind).collect();
    assert_eq!(
        kinds[..3],
        [
            &FindingKind::FieldCount {
                fields: 5,
                expected: 4
            },
            &FindingKind::FieldCount {
                fields: 3,
                expected: 4
            },
            &FindingKind::UnclosedQuote,
        ]
    );
    assert_eq!(c.breaking(), 3);
    assert_eq!(rows(c.findings.first()), [3, 7]);
    assert_eq!(rows(c.findings.get(1)), [2]);
    assert_eq!(rows(find(&c, &FindingKind::UnclosedQuote)), [8]);
    assert_eq!(rows(find(&c, &FindingKind::InvalidUtf8)), [5]);
    let sp = find(&c, &FindingKind::Spaces).unwrap();
    assert_eq!((sp.rows.to_vec(), sp.count), (vec![1], 1));
    assert_eq!(rows(find(&c, &FindingKind::EmptyRows)), [4]);
    let bl = find(&c, &FindingKind::BlankLines).unwrap();
    assert_eq!((bl.rows.to_vec(), bl.count), (vec![5], 2));
    let le = find(&c, &FindingKind::MixedLineEnds { most: LineEnd::Lf }).unwrap();
    assert_eq!(le.rows.to_vec(), [5]);
    let dup = c
        .findings
        .iter()
        .find(|f| matches!(f.kind, FindingKind::DuplicateNames { .. }))
        .unwrap();
    assert_eq!(
        dup.kind,
        FindingKind::DuplicateNames {
            name: "id".into(),
            columns: vec![0, 2]
        }
    );
    assert_eq!(
        find(&c, &FindingKind::EmptyNames { columns: vec![3] }).map(|f| f.count),
        Some(1)
    );
    // Profile: column 0 has the empty cell of row 4 (",,,"); the short row and the
    // unclosed quote (two fields) lack column 3.
    assert_eq!(c.columns[0].empty, 1);
    assert_eq!(c.columns[3].missing, 2);
}

#[test]
fn converted_text_reports_replacement_characters() {
    let c = run("a,b\n1,x\u{FFFD}\n2,y\n".as_bytes(), true);
    assert_eq!(rows(find(&c, &FindingKind::Unreadable)), [0]);
    // The same text read as UTF-8 is valid: nothing to report.
    let c = run("a,b\n1,x\u{FFFD}\n2,y\n".as_bytes(), false);
    assert!(c.findings.is_empty());
}

#[test]
fn leading_blank_lines_and_header_line_end() {
    let c = run(b"\n\na,b\r\n1,2\n3,4\n", false);
    assert_eq!(find(&c, &FindingKind::BlankLines).map(|f| f.count), Some(2));
    // Only the header ends with CRLF: mixed, with no data rows to show.
    let le = find(&c, &FindingKind::MixedLineEnds { most: LineEnd::Lf }).unwrap();
    assert!(le.rows.is_empty());
}

#[test]
fn many_rows_split_over_workers_give_one_answer() {
    let mut text = b"n,s\n".to_vec();
    for i in 0..50_000u32 {
        let pad = if i % 1000 == 7 { " " } else { "" };
        text.extend_from_slice(format!("{},{pad}v{}\n", i % 30_000, i % 3).as_bytes());
    }
    let c = run(&text, false);
    let sp = find(&c, &FindingKind::Spaces).unwrap();
    assert_eq!(sp.count, 50);
    assert!(sp.rows.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(sp.rows[0], 7);
    let n = &c.columns[0];
    assert_eq!(n.kind, crate::ColumnKind::Integer);
    assert_eq!((n.filled, n.empty), (50_000, 0));
    assert_eq!(n.min.as_deref(), Some(&b"0"[..]));
    assert_eq!(n.max.as_deref(), Some(&b"29999"[..]));
    if n.unique.exact {
        assert_eq!(n.unique.count, 30_000);
    } else {
        let err = (n.unique.count as f64 - 30_000.0).abs() / 30_000.0;
        assert!(err < 0.05, "{:?}", n.unique);
    }
    assert_eq!(n.duplicated(), 50_000 - n.unique.count);
    let s = &c.columns[1];
    assert_eq!(
        s.unique,
        DistinctCount {
            count: 6,
            exact: true
        }
    );
}

#[test]
fn cancel_stops_the_check() {
    let text = b"a\n1\n2\n";
    let dialect = detect_dialect(text);
    let index = RowIndex::build(text, &dialect, &CancelToken::new(), &Progress::default()).unwrap();
    let hay = Haystack {
        text,
        delimiter: dialect.delimiter,
        index: &index,
        rows: None,
        edits: &crate::edit::NO_EDITS,
    };
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(matches!(
        check_file(&hay, false, &[], &cancel, &Progress::default()),
        Err(Error::Cancelled)
    ));
}

#[test]
fn very_wide_files_stay_within_the_budget() {
    let n = MAX_PROFILE_COLUMNS + 10;
    let header: Vec<String> = (0..n).map(|i| format!("c{i}")).collect();
    let row = vec!["1"; n].join(",");
    let text = format!("{}\n{row}\n{row}\n", header.join(","));
    let c = run(text.as_bytes(), false);
    assert_eq!(c.columns.len(), MAX_PROFILE_COLUMNS);
    assert_eq!(c.not_profiled, 10);
    // Counters of every worker and column, at most twice the limit each, fit the budget.
    let workers =
        rayon::current_num_threads().clamp(1, UNIQUE_BUDGET / (MAX_PROFILE_COLUMNS * UNIQUE_MIN));
    assert!(workers * MAX_PROFILE_COLUMNS * c.unique_limit <= UNIQUE_BUDGET);
    assert_eq!(c.columns[3].unique.count, 1);
}
