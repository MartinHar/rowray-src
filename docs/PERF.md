# Performance

| Date | Step | Machine | File | Action | Result |
|---|---|---|---|---|---|
| 2026-12-04 | 02 | M3 Pro, 18 GB | `transactions_1g.csv` (1 073 741 917 B, 5 111 750 rows × 20) | Generate (`gen-fixtures transactions --size 1g`, release) | 5.4 s |
| 2026-12-04 | 02 | M3 Pro, 18 GB | Whole catalogue (~3.2 GB: transactions 10k–1g, variants, compare small + 1g pair) | `gen-fixtures all` (release) | 13.5 s, peak RSS 45 MB |
| 2026-12-04 | 03 | M3 Pro, 18 GB | `transactions_1g.csv` | `CsvSource::open` (detect encoding, delimiter, header; release) | 2–3 ms |
| 2026-12-04 | 03 | M3 Pro, 18 GB | `transactions_100m.csv` forced to Windows-1252 | Open with conversion to a temp UTF-8 copy (release) | 0.24 s (435 MB/s); ≈ 2.5 s for 1 GB |
| 2026-12-04 | 04 | M3 Pro, 18 GB | `transactions_1g.csv` | `RowIndex::build_prefix` + parse first 1000 rows (release, right after open) | 0.9–4 ms |
| 2026-12-04 | 04 | M3 Pro, 18 GB | `transactions_1g.csv` | `RowIndex::build`, full index, 5 111 750 rows (release) | 0.8 s with the file in the page cache; 1.2–3.2 s on first touch of the mapping (OS cache state; read-ahead hints made no reliable difference) |
| 2026-12-04 | 04 | M3 Pro, 18 GB | 32 MiB transactions (bench, in memory) | `index/build 32 MiB` | 24.1 ms (1.30 GiB/s) |
| 2026-12-04 | 04 | M3 Pro, 18 GB | 32 MiB transactions (bench) | `index/first 1000 records` | 141 µs |
| 2026-12-04 | 04 | M3 Pro, 18 GB | 32 MiB transactions (bench) | `parse/60 visible rows` (one screen, middle of the file) | 8.9 µs |
| 2026-12-04 | 06 | M3 Pro, 18 GB | `transactions_1g.csv` | Grid UI pass while scrolling (test harness, release, no GPU): 300 wheel steps, 300 jumps across the file, 100 sideways steps | p50 0.26 · p99 1.50 · max 4.29 ms (target frame p99 < 16 ms) |
