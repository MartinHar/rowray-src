//! The edit layer (step 20): reading every row of a generated 32 MiB transactions file
//! through an empty layer (against reading the mapped rows directly), and saving a
//! generated 1 GiB file with one edit to a temporary file on disk (written, synced, then
//! removed). Run with `cargo bench -p rowray-core --bench edit -- --quick`; compare with
//! docs/PERF.md. `ROWRAY_BENCH_SAVE_MB` sets the save file's size (default 1024).

use std::hint::black_box;
use std::time::Duration;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use rowray_core::edit::{CellAt, Edits, Rows};
use rowray_core::save::{SaveFormat, write_temp};
use rowray_core::{CancelToken, CsvSource, FieldParser, OpenOptions, Progress, Record, RowIndex};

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
        row: u32::try_from(index.row_count() / 2).expect("fixture rows fit u32"),
        field: 1,
    };
    let mut edits = Edits::new();
    edits.set(rows.raw(u64::from(at.row)), rows.delimiter(), at, b"EDITED");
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

criterion_group!(benches, read, save);
criterion_main!(benches);
