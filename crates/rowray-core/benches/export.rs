//! Copy and export on a generated 32 MiB transactions file.
//! Run with `cargo bench -p rowray-core -- --quick`; compare with docs/PERF.md.

use std::hint::black_box;
use std::io::{self, Write};

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use rowray_core::{
    COPY_LIMIT, CancelToken, CellBlock, CopyFormat, CopyOptions, CsvSource, ExportOptions,
    OpenOptions, Progress, RowIndex, copy_text, write_csv,
};

const SIZE: u64 = 32 << 20;

/// Counts bytes and drops them (the bench measures Rowray, not the disk).
struct Sink(u64);

impl Write for Sink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0 += buf.len() as u64;
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn bench(c: &mut Criterion) {
    let path = std::env::temp_dir().join(format!("rowray-bench-export-{}.csv", std::process::id()));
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
    let reversed: Vec<u32> = (0..rows as u32).rev().collect();

    let mut g = c.benchmark_group("export");
    g.throughput(Throughput::Bytes(source.bytes().len() as u64));
    let all = ExportOptions::like(&source);
    let picked = ExportOptions {
        fields: Some(vec![9, 0, 5]),
        protect_formulas: true,
        ..ExportOptions::like(&source)
    };
    for (name, view, opts) in [
        ("all rows 32 MiB", None, &all),
        ("reversed view", Some(reversed.as_slice()), &all),
        ("3 columns, protected", None, &picked),
    ] {
        g.bench_function(name, |b| {
            b.iter(|| {
                let mut sink = Sink(0);
                write_csv(
                    rowray_core::Rows::of(&source, &index),
                    view,
                    opts,
                    &mut sink,
                    &CancelToken::new(),
                    &Progress::default(),
                )
                .expect("export");
                black_box(sink.0)
            })
        });
    }
    g.finish();

    let names: Vec<String> = (0..20).map(|k| format!("c{k}")).collect();
    let order: Vec<usize> = (0..20).collect();
    let mut g = c.benchmark_group("copy");
    let blocks = [CellBlock {
        rows: 0..10_000,
        fields: order.clone(),
    }];
    g.throughput(Throughput::Elements(10_000 * 20));
    for format in CopyFormat::ALL {
        let opts = CopyOptions {
            format,
            headers: true,
            order: &order,
            names: &names,
            limit: COPY_LIMIT,
        };
        g.bench_function(format!("10k rows x 20 {}", format.name()), |b| {
            b.iter(|| {
                copy_text(
                    rowray_core::Rows::of(&source, &index),
                    None,
                    black_box(&blocks),
                    &opts,
                    &CancelToken::new(),
                    &Progress::default(),
                )
                .expect("copy")
                .text
                .len()
            })
        });
    }
    g.finish();
    drop(source);
    let _ = std::fs::remove_file(&path);
}

criterion_group!(benches, bench);
criterion_main!(benches);
