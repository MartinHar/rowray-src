//! File check and column profile (step 14) on a generated 32 MiB transactions file, and a
//! view narrowed to a finding's rows. Run with `cargo bench -p rowray-core -- --quick`;
//! compare with docs/PERF.md.

use std::sync::Arc;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use rowray_core::check::check_file;
use rowray_core::search::Haystack;
use rowray_core::view::{Filter, RowFilter, RowSet, build_view};
use rowray_core::{CancelToken, CsvSource, OpenOptions, Progress, RowIndex};

const SIZE: u64 = 32 << 20;

fn bench(c: &mut Criterion) {
    let path = std::env::temp_dir().join(format!("rowray-bench-check-{}.csv", std::process::id()));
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
    let hay = Haystack::of(&source, &index);

    let mut g = c.benchmark_group("check");
    g.throughput(Throughput::Bytes(source.bytes().len() as u64));
    g.bench_function("whole file 32 MiB", |b| {
        b.iter(|| {
            check_file(&hay, false, &[], &CancelToken::new(), &Progress::default())
                .expect("check")
        })
    });
    // Every third row, as "Show rows" of a large finding would.
    let rows: Vec<u32> = (0..index.row_count() as u32).step_by(3).collect();
    let filter = Filter {
        only: Some(RowSet::new("rows", Arc::from(rows))),
        ..Filter::default()
    };
    let rf = RowFilter::new(&filter, &[]).expect("filter");
    g.bench_function("view of a row set", |b| {
        b.iter(|| {
            build_view(
                &hay,
                Some(&rf),
                &[],
                &[],
                &CancelToken::new(),
                &Progress::default(),
            )
            .expect("view")
        })
    });
    g.finish();
    let _ = std::fs::remove_file(&path);
}

criterion_group!(benches, bench);
criterion_main!(benches);
