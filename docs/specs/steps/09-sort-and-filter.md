# Step 09 — Sort & filter

**Phase:** V1 · **Depends on:** 08

## Goal
Reorder and narrow rows without changing the file.

## Tasks
1. Sort by one or more columns: text, number, date-like text in ISO format.
2. Filters: contains, equals, regex, empty, numeric ranges; combined with AND / OR.
3. Filtered row count shown; clear all in one click.
4. Totals and search respect the current view.

## Acceptance criteria
- [ ] Single-column sort of the reference file < 5 s, cancellable.
- [ ] Sort is stable and decimal-correct.

## Tests
Compare with a reference implementation.

## Martin tests by hand
- [ ] Filter one symbol, sort by amount, select the column and check the sum.
