# Step 07 — Selection & status bar totals

**Phase:** V1 · **Depends on:** 06

## Goal
Select numbers and read the totals in the status bar.

## Tasks
1. Select cells, ranges, whole columns and rows; multi-select with Cmd/Ctrl.
2. Number parser following overview.md → Rules for numbers.
3. Status bar: sum, count, numeric count, average, min, max, skipped, mixed-currency warning.
4. Click a value to copy it; click "skipped" to list those cells.
5. Large selections are computed on a worker with progress.
6. Per-column number format override.

## Acceptance criteria
- [ ] Sums match the fixture manifests exactly.
- [ ] A full-column sum on 5 million rows never freezes the UI.
- [ ] Overlapping selections count each cell once.

## Tests
Table-driven number tests; UI test of the status bar; fuzz the number parser.

## Martin tests by hand
- [ ] Compare a few selections with Excel or a calculator.
- [ ] Try mixed text, blanks, `(50)`, and two currencies.
