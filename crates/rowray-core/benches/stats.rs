//! Number reading and selection totals on a generated 32 MiB transactions file.
//! Run with `cargo bench -p rowray-core -- --quick`; compare with docs/PERF.md.

use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use rowray_core::{
    CancelToken, CellBlock, CsvSource, NumberFormat, OpenOptions, Progress, RowIndex,
    compute_totals, read_number,
};

const SIZE: u64 = 32 << 20;

fn bench(c: &mut Criterion) {
    let cells: [&[u8]; 8] = [
        b"1234.56",
        b"-0.000123",
        b"1,234,567.89",
        b"$100",
        b"(50)",
        b"12%",
        b"007",
        b"Jane Doe",
    ];
    let mut g = c.benchmark_group("number");
    g.throughput(Throughput::Elements(cells.len() as u64));
    g.bench_function("read 8 cells", |b| {
        b.iter(|| {
            for cell in cells {
                black_box(read_number(black_box(cell), NumberFormat::Dot));
            }
        })
    });
    g.finish();

    let path = std::env::temp_dir().join(format!("rowray-bench-stats-{}.csv", std::process::id()));
    gen_fixtures::transactions::generate(&path, SIZE, gen_fixtures::DEFAULT_SEED)
        .expect("generate the bench fixture");
    let source = CsvSource::open(
        &path,
        &OpenOptions::default(),
        &CancelToken::new(),
        &Progress::default(),
    )
    .expect("open the bench fixture");
    let index = RowIndex::build(
        source.bytes(),
        &source.dialect(),
        &CancelToken::new(),
        &Progress::default(),
    )
    .expect("index the bench fixture");
    let rows = index.row_count();
    let mut g = c.benchmark_group("totals");
    g.throughput(Throughput::Elements(rows));
    for (name, fields) in [
        ("amount column", vec![9]),
        ("all 20 columns", (0..20).collect()),
    ] {
        let blocks = [CellBlock {
            rows: 0..rows,
            fields,
        }];
        g.bench_function(name, |b| {
            b.iter(|| {
                compute_totals(
                    rowray_core::Rows::of(&source, &index),
                    black_box(&blocks),
                    &[],
                    None,
                    &CancelToken::new(),
                    &Progress::default(),
                )
            })
        });
    }
    g.finish();
    drop(source);
    let _ = std::fs::remove_file(&path);
}

criterion_group!(benches, bench);
criterion_main!(benches);
