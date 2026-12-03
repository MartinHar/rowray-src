# Step 10 — Copy & export

**Phase:** V1 · **Depends on:** 09

## Goal
Get data out.

## Tasks
1. Copy selection as TSV, CSV, JSON, Markdown, with or without headers.
2. Export the filtered and sorted view to a new CSV.
3. Size guard for huge clipboard copies.
4. Optional protection against spreadsheet formula injection in exported CSV (values starting with `=`, `+`, `-`, `@`), off by default, never altering plain numbers.

## Acceptance criteria
- [ ] Exported CSV re-opens with identical values.
- [ ] Export never overwrites the source file.

## Tests
Round-trip tests.

## Martin tests by hand
- [ ] Paste a selection into Jira and Excel.
- [ ] Export a filtered view and open it.
