# Step 04 — CSV parser & row index

**Phase:** V1 · **Depends on:** 03

## Goal
Index 1 GB quickly and read any row on demand.

## Tasks
1. Row offset index handling quoted newlines.
2. On-demand field parsing.
3. Flag broken rows with their line numbers.
4. Progress and cancel.
5. Benchmarks.

## Acceptance criteria
- [ ] Matches the `csv` crate on all valid fixtures and proptest input.
- [ ] Reference file indexed in < 10 s; first rows available in < 1 s.
- [ ] Results recorded in PERF.md.

## Tests
Oracle, property and fuzz tests.

## Martin tests by hand
- [ ] None (core only). Check the numbers in PERF.md.
