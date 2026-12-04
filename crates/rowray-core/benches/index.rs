//! Row index and field parsing speed on a generated 32 MiB transactions file.
//! Run with `cargo bench -p rowray-core -- --quick`; compare with docs/PERF.md.

use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use rowray_core::{CancelToken, FieldParser, Progress, Record, RowIndex, detect_dialect};

const SIZE: u64 = 32 << 20;

fn fixture() -> Vec<u8> {
    let path = std::env::temp_dir().join(format!("rowray-bench-{}.csv", std::process::id()));
    gen_fixtures::transactions::generate(&path, SIZE, gen_fixtures::DEFAULT_SEED)
        .expect("generate the bench fixture");
    let text = std::fs::read(&path).expect("read the bench fixture");
    let _ = std::fs::remove_file(&path);
    text
}

fn bench(c: &mut Criterion) {
    let text = fixture();
    let dialect = detect_dialect(&text);
    let index = RowIndex::build(&text, &dialect, &CancelToken::new(), &Progress::default())
        .expect("index the fixture");

    let mut g = c.benchmark_group("index");
    g.throughput(Throughput::Bytes(text.len() as u64));
    g.bench_function("build 32 MiB", |b| {
        b.iter(|| {
            RowIndex::build(
                black_box(&text),
                &dialect,
                &CancelToken::new(),
                &Progress::default(),
            )
        })
    });
    g.finish();

    c.bench_function("index/first 1000 records", |b| {
        b.iter(|| RowIndex::build_prefix(black_box(&text), &dialect, 1000))
    });

    // One screen of rows from the middle of the file.
    let mut parser = FieldParser::new(dialect.delimiter);
    let mut record = Record::default();
    let first = index.row_count() / 2;
    c.bench_function("parse/60 visible rows", |b| {
        b.iter(|| {
            for r in first..first + 60 {
                let range = index.row_range(r).expect("row in range");
                parser.parse(black_box(&text[range]), &mut record);
                black_box(record.len());
            }
        })
    });
}

criterion_group!(benches, bench);
criterion_main!(benches);
