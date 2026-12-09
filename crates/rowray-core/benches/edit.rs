//! The edit layer (step 20): reading every row of a generated 32 MiB transactions file
//! through an empty layer (against reading the mapped rows directly), and saving a
//! generated 1 GiB file with one edit to a temporary file on disk (written, synced, then
//! removed). Run with `cargo bench -p rowray-core --bench edit -- --quick`; compare with
//! docs/PERF.md. `ROWRAY_BENCH_SAVE_MB` sets the save file's size (default 1024).

use std::hint::black_box;
use std::time::Duration;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use rowray_core::edit::{CellAt, CellSet, Edits, REPLACE_LIMIT, RowId, Rows, plan_replace};
use rowray_core::save::{SaveFormat, write_temp};
use rowray_core::search::Haystack;
use rowray_core::{CancelToken, CsvSource, FieldParser, OpenOptions, Progress, Record, RowIndex};
use rowray_core::{Matcher, SearchMode, SearchQuery};

const READ_SIZE: u64 = 32 << 20;

fn open(path: &std::path::Path, size: u64) -> (CsvSource, RowIndex) {
    gen_fixtures::transactions::generate(path, size, gen_fixtures::DEFAULT_SEED)
        .expect("generate the bench fixture");
    let (cancel, progress) = (CancelToken::new(), Progress::default());
    let source = CsvSource::open(path, &OpenOptions::default(), &cancel, &progress).expect("open");
    let index =
        RowIndex::build(source.bytes(), &source.dialect(), &cancel, &progress).expect("index");
    (source, index)
}

fn read(c: &mut Criterion) {
    let path = std::env::temp_dir().join(format!("rowray-bench-edit-{}.csv", std::process::id()));
    let (source, index) = open(&path, READ_SIZE);
    let delimiter = source.dialect().delimiter;
    let mut g = c.benchmark_group("edit");
    g.throughput(Throughput::Bytes(source.bytes().len() as u64));
    g.bench_function("read_through_empty", |b| {
        let rows = Rows::of(&source, &index);
        let (mut parser, mut record) = (FieldParser::new(delimiter), Record::default());
        b.iter(|| {
            let mut fields = 0usize;
            for row in 0..rows.row_count() {
                rows.read(row, &mut parser, &mut record);
                fields += record.len();
            }
            black_box(fields)
        })
    });
    g.bench_function("read_mapped_direct", |b| {
        let text = source.bytes();
        let (mut parser, mut record) = (FieldParser::new(delimiter), Record::default());
        b.iter(|| {
            let mut fields = 0usize;
            for row in 0..index.row_count() {
                let range = index.row_range(row).expect("row in range");
                parser.parse(&text[range], &mut record);
                fields += record.len();
            }
            black_box(fields)
        })
    });
    g.finish();
    drop(source);
    let _ = std::fs::remove_file(&path);
}

fn save(c: &mut Criterion) {
    let mb: u64 = std::env::var("ROWRAY_BENCH_SAVE_MB")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1024);
    let dir = std::env::temp_dir().join(format!("rowray-bench-save-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("bench folder");
    let path = dir.join("big.csv");
    let (source, index) = open(&path, mb << 20);
    let rows = Rows::of(&source, &index);
    let at = CellAt {
        row: RowId::file(u32::try_from(index.row_count() / 2).expect("fixture rows fit u32")),
        field: 1,
    };
    let mut edits = Edits::new();
    edits.set(&rows, at, b"EDITED");
    let rows = rows.with_edits(&edits);

    let mut g = c.benchmark_group("edit");
    g.sample_size(10);
    g.measurement_time(Duration::from_secs(20));
    g.throughput(Throughput::Bytes(source.bytes().len() as u64));
    g.bench_function("save_1gb_one_edit", |b| {
        b.iter(|| {
            let (temp, stats) = write_temp(
                &path,
                rows,
                SaveFormat::like(&source),
                &CancelToken::new(),
                &Progress::default(),
            )
            .expect("save");
            // Dropping the temporary file removes it; the target is never replaced.
            drop(temp);
            black_box(stats)
        })
    });
    g.finish();
    drop(source);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The order list on the first row change (target < 1 s), and a replace in one column:
/// planned, then applied (target: the search target + 50 %, 4.5 s).
fn rows_and_replace(c: &mut Criterion) {
    let mb: u64 = std::env::var("ROWRAY_BENCH_SAVE_MB")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1024);
    let path =
        std::env::temp_dir().join(format!("rowray-bench-replace-{}.csv", std::process::id()));
    let (source, index) = open(&path, mb << 20);
    let file = Rows::of(&source, &index);
    let n = index.row_count();
    let mut g = c.benchmark_group("edit");
    g.sample_size(10);
    g.bench_function("first_row_delete_1gb", |b| {
        b.iter(|| {
            let mut e = Edits::new();
            black_box(e.delete_rows(n, &[n / 2]));
            black_box(e.logical_rows(n))
        })
    });
    // Currency column (10): USD is about 28 % of rows.
    let matcher = Matcher::new(&SearchQuery {
        text: "USD".into(),
        mode: SearchMode::Plain,
        match_case: true,
        whole_word: true,
        column: Some(10),
    })
    .expect("valid query");
    let hay = Haystack::of_rows(file);
    g.measurement_time(Duration::from_secs(30));
    g.bench_function("replace_1gb_plan_and_apply", |b| {
        b.iter(|| {
            let (cancel, progress) = (CancelToken::new(), Progress::default());
            let plan = plan_replace(
                &hay,
                &matcher,
                b"US$",
                false,
                REPLACE_LIMIT,
                &cancel,
                &progress,
            )
            .expect("under the limit");
            let cells: Vec<CellSet> = plan
                .cells
                .into_iter()
                .map(|c| (c.row, c.field, c.after))
                .collect();
            let mut e = Edits::new();
            let changes = e
                .set_cells(&file, &cells, &cancel, &progress)
                .expect("applied");
            black_box((changes.len(), e.bytes()))
        })
    });
    g.finish();
    drop(source);
    let _ = std::fs::remove_file(&path);
}

criterion_group!(benches, read, save, rows_and_replace);
criterion_main!(benches);
