//! Any bytes through the file check and column profile: no panic, every finding's rows
//! are data rows in ascending order, one profile per expected column. The first byte picks
//! the delimiter, the header flag and "converted".
#![no_main]

use libfuzzer_sys::fuzz_target;
use rowray_core::check::check_file;
use rowray_core::search::Haystack;
use rowray_core::{CancelToken, DELIMITERS, Dialect, Progress, RowIndex};

fuzz_target!(|data: &[u8]| {
    let Some((&first, text)) = data.split_first() else {
        return;
    };
    let delimiter = DELIMITERS[usize::from(first) % DELIMITERS.len()];
    let dialect = Dialect {
        delimiter,
        has_header: first & 0x80 != 0,
        line_ending: None,
    };
    let index = RowIndex::build(text, &dialect, &CancelToken::new(), &Progress::default())
        .expect("a known delimiter is accepted");
    let hay = Haystack {
        text,
        delimiter,
        index: &index,
        rows: None,
        edits: &rowray_core::edit::NO_EDITS,
    };
    let check = check_file(
        &hay,
        first & 0x40 != 0,
        &[],
        &CancelToken::new(),
        &Progress::default(),
    )
    .expect("not cancelled, few rows");
    assert_eq!(check.rows, index.row_count());
    for f in &check.findings {
        assert!(f.rows.windows(2).all(|w| w[0] < w[1]), "rows ascending");
        assert!(f.rows.iter().all(|&r| u64::from(r) < index.row_count()));
    }
    let expected = usize::try_from(index.expected_fields()).unwrap_or(usize::MAX);
    assert_eq!(check.columns.len() as u64 + check.not_profiled, expected as u64);
});
