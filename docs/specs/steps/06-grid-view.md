# Step 06 — Grid view

**Phase:** V1 · **Depends on:** 05

## Goal
A virtualized table that stays smooth on millions of rows.

## Tasks
1. Virtualized rows and columns with row numbers.
2. Frozen header; freeze first N columns.
3. Resize, auto-fit, hide and reorder columns.
4. Cell detail pane for long text.
5. Go to row; keyboard navigation.
6. Mark broken rows.

## Acceptance criteria
- [ ] Frame p99 < 16 ms while scrolling the reference file.
- [ ] Values appear exactly as stored.

## Tests
UI tests for virtualization, freezing and column actions.

## Martin tests by hand
- [ ] Scroll the 1 GB file fast, to the end and sideways.
- [ ] Check leading zeros and long IDs.
