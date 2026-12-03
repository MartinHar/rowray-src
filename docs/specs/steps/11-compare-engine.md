# Step 11 — Compare engine

**Phase:** V1 · **Depends on:** 04, 07

## Goal
Compare two files correctly and within memory limits. Core only.

## Tasks
1. Implement architecture.md §6.
2. Key by one or more columns, or by row number.
3. Options: ignore columns, trim, ignore case, column order, numeric tolerance (absolute or percent), column mapping.
4. Report duplicate and empty keys, columns present in one file only, broken rows.
5. Progress and cancel.

## Acceptance criteria
- [ ] Results equal every fixture manifest exactly.
- [ ] Two reference files compare in < 60 s with peak memory < 1.5 GB (excluding mappings).
- [ ] A forced hash collision still gives correct results.

## Tests
Manifest tests, property tests (a file against itself has no differences; swapping files swaps added and removed).

## Martin tests by hand
- [ ] None (core only). Check the numbers in PERF.md.
