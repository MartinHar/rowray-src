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
| 2026-12-04 | 07 | M3 Pro, 18 GB | `transactions_1g.csv` | Totals of one full column, 5 111 750 cells (`compute_totals`, release, rayon) | 0.14–0.19 s per column; sums equal the manifest |
| 2026-12-04 | 07 | M3 Pro, 18 GB | `transactions_1g.csv` | Totals of all 20 columns (102 M cells) | 0.98 s |
| 2026-12-04 | 07 | M3 Pro, 18 GB | `transactions_1g.csv` | In the app (test harness, release): click the amount / price header until the totals show | 0.18 / 0.17 s; slowest frame meanwhile 1.0 / 1.4 ms |
| 2026-12-04 | 07 | M3 Pro, 18 GB | bench | `number/read 8 cells` (mixed numbers, currency, brackets, percent, text) | 395 ns (≈ 49 ns per cell) |
| 2026-12-04 | 07 | M3 Pro, 18 GB | 32 MiB transactions (bench) | `totals/amount column` · `totals/all 20 columns` | 9.3 ms · 50.6 ms |
| 2026-12-04 | 07 | M3 Pro, 18 GB | 32 MiB transactions (bench) | `index/build 32 MiB` (re-run, no index change) | 23.3 ms (1.34 GiB/s), within noise of step 04 |
| 2026-12-04 | 08 | M3 Pro, 18 GB | `transactions_1g.csv` | Search, all columns (`search`, release, rayon; file in page cache): `NEEDLE_RARE` plain / no case / regex | 0.22 / 0.25 / 0.72 s (52 cells) |
| 2026-12-04 | 08 | M3 Pro, 18 GB | `transactions_1g.csv` | Search `needle_common` plain / no case / regex no case | 0.17 / 0.20 / 0.65 s (33 840 / 48 554 cells) |
| 2026-12-04 | 08 | M3 Pro, 18 GB | `transactions_1g.csv` | Search whole word `Yerevan` · regex `^-?\d+\.\d{2}$` (9.7 M cells) · plain `0` (30 M cells) | 0.36 · 1.48 · 1.97 s |
| 2026-12-04 | 08 | M3 Pro, 18 GB | `transactions_1g.csv` | In the app (test harness, release): Enter until the search is done; 20 × F3 | 0.19–0.21 s, slowest frame meanwhile 2.8–6.2 ms; 20 × F3 in 12 ms |
| 2026-12-04 | 08 | M3 Pro, 18 GB | 32 MiB transactions (bench) | `search/plain rare` · `plain no case` · `plain word` · `regex` | 6.3 ms (4.9 GiB/s) · 6.7 ms · 7.1 ms · 39.9 ms (0.80 GiB/s) |
| 2026-12-04 | 08 | M3 Pro, 18 GB | 32 MiB transactions (bench) | `index/build 32 MiB` · `totals/amount column` · `totals/all 20 columns` (re-run, no change to them) | 24.0 ms · 9.7 ms · 50.8 ms, within noise of step 07 |
| 2026-12-05 | 09 | M3 Pro, 18 GB | `transactions_1g.csv` | Sort, all rows (`build_view`, release, rayon): amount (number) · amount descending · symbol (text) · settle_time (ISO date) · symbol then amount | 0.57 · 0.50 · 0.28 · 0.50 · 0.97 s (target < 5 s) |
| 2026-12-05 | 09 | M3 Pro, 18 GB | `transactions_1g.csv` | Filter symbol = AAPL (231 503 rows) · then sort by amount · filter amount between 100 and 1000 (724 517 rows) | 0.19 · 0.22 · 0.18 s |
| 2026-12-05 | 09 | M3 Pro, 18 GB | 32 MiB transactions (bench) | `view/sort amount` · `sort symbol` · `sort settle_time` · `filter symbol` · `filter then sort` | 12.4 · 10.2 · 9.3 · 7.4 · 10.6 ms |
| 2026-12-05 | 09 | M3 Pro, 18 GB | 32 MiB transactions (bench) | Re-run after search and totals took an optional row view: index, parse, number, totals within noise (≤ 7 %, p > 0.05). `search/regex` read +20–27 % (p = 0.10) under machine load (load average ≈ 6); alternating the step-08 build and this build gave 48–65 ms and 46–74 ms: noise, no regression from the change | — |
| 2026-12-05 | 10 | M3 Pro, 18 GB | `transactions_1g.csv` | Export every row to a new CSV (`export_to_file`, release, file in page cache): file order · reversed view | 3.05 · 2.86 s; output byte-identical in size to the source (1 073 741 917 B) |
| 2026-12-05 | 10 | M3 Pro, 18 GB | 32 MiB transactions (bench) | `export/all rows 32 MiB` · `reversed view` · `3 columns, protected` (to a sink) | 86.1 ms (≈ 397 MiB/s) · 86.7 ms · 43.9 ms |
| 2026-12-05 | 10 | M3 Pro, 18 GB | 32 MiB transactions (bench) | `copy/10k rows x 20` TSV · CSV · JSON · Markdown (200 000 cells) | 6.3 · 6.6 · 8.5 · 6.8 ms (≈ 31–42 ns per cell) |
| 2026-12-05 | 10 | M3 Pro, 18 GB | `transactions_1g.csv` | Copy a whole column as TSV (`copy_text`, release): amount · id + amount | 1.16 s, 34.5 MB · refused past 50 MB after 0.88 s (the app refuses Cmd+A at once from its size estimate) |
| 2026-12-05 | 11 | M3 Pro, 18 GB | `compare/1g` pair (2 × 1.06 GB, 5 041 242 rows each) | Compare by `id` with 2 renamed + reordered columns (`compare`, release, files in page cache): exact · trim, case, tolerance 0.01 | 1.32–1.78 s · 1.27–2.21 s (target < 60 s); peak heap 307 MB (target < 1.5 GB, counting allocator, mappings excluded), result 77 MB; results equal the manifest |
| 2026-12-05 | 11 | M3 Pro, 18 GB | ≈ 32 MiB pair (bench, 157 k rows each) | `compare/by key, exact` · `by key, trim case tolerance` · `by row number` | 42.1 ms (1.46 GiB/s) · 46.7 ms · 15.0 ms |
| 2026-12-05 | 12 | M3 Pro, 18 GB | `compare/1g` pair (2 × 1.06 GB, 5 041 242 rows each) | In the app (test harness, release): Compare button to results on screen (files already open and key checked; compare plus the difference list on the worker) · filter "Same" · filter "All rows" · 800 scroll frames of the results table | 1.25–1.53 s · 0.0 ms · 2.4–2.8 ms · p50 1.16–1.18 / p99 1.67–1.82 / max 1.77–3.59 ms (target p99 < 16 ms); counts equal the manifest. Compare engine unchanged since step 11 (only `check_keys` / `suggest_key` added), so no core bench re-run |
| 2026-12-05 | 12 | M3 Pro, 18 GB | ≈ 32 MiB pair (bench, 157 k rows each) | Re-run after the join also lists left-over duplicate rows: `compare/by key, exact` · `trim case tolerance` · `by row number` | 43.1 · 50.5 · 14.3 ms (+2.5 % · +8.0 % · −3.8 %, p > 0.05: noise) |
| 2026-12-05 | 13 | M3 Pro, 18 GB | `compare/1g` pair | Reports (release): CSV of differences · HTML report, by `id` (2 000 differences) · by row number (1 578 131 changed rows) | 0.01 s · 0.01 s (1.4 MB) · CSV 28.9 M lines, 1.4 GB in 5.51 s · HTML (first 10 000) 0.03 s; CSV lines equal the manifest's changed cells + added + removed |
| 2026-12-05 | 13 | M3 Pro, 18 GB | 32 MiB (bench) | `export/all rows 32 MiB` after the field writer was shared with the reports · same bench on the step 12 code, same session | 89.5 ms · 92.6 ms (the +4–7 % against the step 10 row is this machine today, not the change) |
