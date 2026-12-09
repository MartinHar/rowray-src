# Step 21 — Rows, paste and find & replace

**Phase:** Edit · **Depends on:** 20 · **Design:** `architecture.md` §9, DECISIONS 035

## Goal
Add, delete and duplicate rows, paste blocks of cells, fill down, and find & replace,
all undoable, on files up to 1 GB.

## Tasks
1. **Row order layer.** On the first insert or delete, `Edits` builds the logical row list
   `Vec<RowId>` (`Src(u32)` or `New(u32)`, 8 bytes a row: 40 MB for 5 M rows), built on a
   worker with progress. Until then the order is the file's (no cost). New rows live in
   an append-only store. Sort and filter views hold logical row numbers.
2. **Insert row above / below** (context menu, Cmd/Ctrl+Shift+=), **delete rows**
   (Cmd/Ctrl+−, with the count in a confirmation for more than 1 000 rows), **duplicate
   rows** (Cmd/Ctrl+Shift+D). Works on the selected rows; in a sorted/filtered view the new row
   appears where it was inserted and stays shown until the view is run again.
3. **Paste (Cmd/Ctrl+V)** of TSV or CSV text (detected as Copy writes it; a single value
   pastes as is) into the cursor's cell or over a selection; a single value pasted on a
   selection fills it. Rows past the end ask "Add N rows?"; columns past the last one are
   cut and counted in the note (adding columns comes in step 22). Size limit as Copy
   (50 MB of text). One undo step.
4. **Fill down (Cmd/Ctrl+D, as in Excel):** copies the first selected row's values down
   through the selection, column by column. One undo step.
5. **Find & replace (Cmd/Ctrl+H).** Reuses the search engine and its options (case, whole
   word, regex, column). Replacement may use `$1` groups in regex mode. Runs on a worker
   with progress and Stop; first shows "N cells in M rows will change" with a preview of
   the first 20 changes; then applies as one undo step. Replace in the current cell /
   Replace next / Replace all. A replace that would store more than 512 MB of edits is
   refused with a clear message (suggest a tool for bulk rewrites).
6. **Broken rows.** Editing a broken row writes it as a normal record with the cells shown;
   the save note counts "N broken rows were rewritten". Deleting one is allowed.
7. Status bar: "N cells changed · M rows added · K rows deleted".

## Acceptance criteria
- [ ] Random sequences of insert / delete / duplicate / paste / fill / replace / undo / redo
      match the model; saved files read back equal to the model; untouched lines are
      byte-identical.
- [ ] Building the row order layer for the 1 GB fixture: under 1 s; memory as stated.
- [ ] Replace-all on the 1 GB fixture (a value in one column, ~5 M matches): within the
      search target + 50 %, cancellable, one undo step.
- [ ] Paste over the edge counts what was cut; nothing is left out silently.
- [ ] Benchmarks with an empty layer unchanged (within 3 %).

## Tests
Unit and property tests against the model; paste parser (TSV, CSV, quotes, `\r\n`);
replace with regex groups; UI tests for insert/delete/paste/replace dialog; fuzz target
extended with row ops.

## Martin tests by hand
- [ ] Insert, duplicate and delete rows in a sorted and filtered view; undo each.
- [ ] Copy a block from Excel and paste it into Rowray (inside the grid and over the edge).
- [ ] Find & replace with and without regex on a 1 GB file; Stop part-way; undo.
- [ ] Save and open in Excel: rows are where expected.
