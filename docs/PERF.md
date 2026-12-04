# Performance

| Date | Step | Machine | File | Action | Result |
|---|---|---|---|---|---|
| 2026-12-04 | 02 | M3 Pro, 18 GB | `transactions_1g.csv` (1 073 741 917 B, 5 111 750 rows × 20) | Generate (`gen-fixtures transactions --size 1g`, release) | 5.4 s |
| 2026-12-04 | 02 | M3 Pro, 18 GB | Whole catalogue (~3.2 GB: transactions 10k–1g, variants, compare small + 1g pair) | `gen-fixtures all` (release) | 13.5 s, peak RSS 45 MB |
