//! Search on a generated 32 MiB transactions file: the plain-text fast path, no case, a
//! whole word, and a regex (every row parsed). Run with `cargo bench -p rowray-core --
//! --quick`; compare with docs/PERF.md.

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use rowray_core::search::{Haystack, MAX_KEPT, search};
use rowray_core::{
    CancelToken, CsvSource, Matcher, OpenOptions, Progress, RowIndex, SearchMode, SearchQuery,
};

const SIZE: u64 = 32 << 20;

fn bench(c: &mut Criterion) {
    let path = std::env::temp_dir().join(format!("rowray-bench-search-{}.csv", std::process::id()));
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
    let mut g = c.benchmark_group("search");
    g.throughput(Throughput::Bytes(source.bytes().len() as u64));
    let cases = [
        ("plain rare", "NEEDLE_RARE", SearchMode::Plain, true, false),
        (
            "plain no case",
            "needle_common",
            SearchMode::Plain,
            false,
            false,
        ),
        (
            "plain word",
            "needle_common",
            SearchMode::Plain,
            false,
            true,
        ),
        ("regex", r"^-?\d+\.\d{2}$", SearchMode::Regex, true, false),
    ];
    for (name, text, mode, match_case, whole_word) in cases {
        let matcher = Matcher::new(&SearchQuery {
            text: text.to_owned(),
            mode,
            match_case,
            whole_word,
            column: None,
        })
        .expect("valid query");
        g.bench_function(name, |b| {
            b.iter(|| {
                search(
                    &hay,
                    &matcher,
                    MAX_KEPT,
                    &CancelToken::new(),
                    &Progress::default(),
                    |_| {},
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
