//! Sort and filter (row views) on a generated 32 MiB transactions file: sort by a number
//! column, a text column and a date column, a filter, and a filter then a sort. Run with
//! `cargo bench -p rowray-core -- --quick`; compare with docs/PERF.md.

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use rowray_core::search::Haystack;
use rowray_core::view::{Condition, Filter, FilterOp, RowFilter, SortAs, SortKey, build_view};
use rowray_core::{CancelToken, CsvSource, OpenOptions, Progress, RowIndex};

const SIZE: u64 = 32 << 20;
const SETTLE_TIME: usize = 4;
const SYMBOL: usize = 5;
const AMOUNT: usize = 9;

fn bench(c: &mut Criterion) {
    let path = std::env::temp_dir().join(format!("rowray-bench-view-{}.csv", std::process::id()));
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
    let key = |column| SortKey {
        column,
        descending: false,
        sort_as: SortAs::Auto,
    };
    let filter = RowFilter::new(
        &Filter {
            conditions: vec![Condition {
                column: SYMBOL,
                op: FilterOp::Equals,
                value: "AAPL".into(),
                value2: String::new(),
            }],
            ..Filter::default()
        },
        &[],
    )
    .expect("valid filter");
    let mut g = c.benchmark_group("view");
    g.throughput(Throughput::Bytes(source.bytes().len() as u64));
    let cases: [(&str, Option<&RowFilter>, Vec<SortKey>); 5] = [
        ("sort amount", None, vec![key(AMOUNT)]),
        ("sort symbol", None, vec![key(SYMBOL)]),
        ("sort settle_time", None, vec![key(SETTLE_TIME)]),
        ("filter symbol", Some(&filter), vec![]),
        ("filter then sort", Some(&filter), vec![key(AMOUNT)]),
    ];
    for (name, f, sort) in &cases {
        g.bench_function(*name, |b| {
            b.iter(|| {
                build_view(
                    &hay,
                    *f,
                    sort,
                    &[],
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
