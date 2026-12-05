//! Compare of a generated pair of about 32 MiB per file (key `id`, renamed and reordered
//! columns). Run with `cargo bench -p rowray-core -- --quick`; compare with docs/PERF.md.

use std::hint::black_box;
use std::path::Path;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use rowray_core::compare::{
    ColumnPlan, CompareKey, CompareOptions, Rename, Side, Tolerance, column_names, compare,
};
use rowray_core::{CancelToken, CsvSource, Decimal, OpenOptions, Progress, RowIndex};

const SIZE: u64 = 32 << 20;

fn open(path: &Path) -> (CsvSource, RowIndex) {
    let source = CsvSource::open(
        path,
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
    (source, index)
}

fn bench(c: &mut Criterion) {
    let dir = std::env::temp_dir().join(format!("rowray-bench-compare-{}", std::process::id()));
    let opts = gen_fixtures::compare::Opts {
        rows: gen_fixtures::compare::rows_for_size(SIZE),
        changes: 1000,
        seed: gen_fixtures::DEFAULT_SEED,
    };
    let m = gen_fixtures::compare::generate(&dir, opts).expect("generate the bench pair");
    let (sa, ia) = open(&dir.join("a.csv"));
    let (sb, ib) = open(&dir.join("b.csv"));
    let names_a = column_names(sa.bytes(), &ia, sa.dialect().delimiter);
    let names_b = column_names(sb.bytes(), &ib, sb.dialect().delimiter);
    let renames: Vec<Rename> = m
        .column_mapping
        .iter()
        .map(|c| Rename {
            a: c.a.clone(),
            b: c.b.clone(),
        })
        .collect();
    let plan = ColumnPlan::by_name(&names_a, &names_b, &renames);
    let exact = CompareOptions::new(plan.clone(), CompareKey::Columns(vec![0]));
    let loose = CompareOptions {
        trim: true,
        ignore_case: true,
        tolerance: Some(Tolerance::Absolute(Decimal::new(1, 2))),
        ..exact.clone()
    };
    let by_row = CompareOptions::new(plan, CompareKey::RowNumber);
    let (a, b) = (
        Side {
            source: &sa,
            index: &ia,
        },
        Side {
            source: &sb,
            index: &ib,
        },
    );

    let mut g = c.benchmark_group("compare");
    g.throughput(Throughput::Bytes(
        (sa.bytes().len() + sb.bytes().len()) as u64,
    ));
    for (name, o) in [
        ("by key, exact", &exact),
        ("by key, trim case tolerance", &loose),
        ("by row number", &by_row),
    ] {
        g.bench_function(name, |bench| {
            bench.iter(|| {
                compare(
                    a,
                    b,
                    black_box(o),
                    &CancelToken::new(),
                    &Progress::default(),
                )
                .expect("compare")
            })
        });
    }
    g.finish();
    let _ = std::fs::remove_dir_all(&dir);
}

criterion_group!(benches, bench);
criterion_main!(benches);
