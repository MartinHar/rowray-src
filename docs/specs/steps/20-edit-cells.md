# Step 20 — Cell editing, undo and save

**Phase:** Edit · **Depends on:** 15b · **Design:** `architecture.md` §9, DECISIONS 035

## Goal
Change cell values in a file of any supported size, undo and redo, and save over the
original (with a warning and a `.bak` copy) or under a new name, in the file's own
encoding. Everything that reads the file (grid, search, sort, filter, totals, checks,
copy, export, compare) sees the edited values.

## Tasks
1. **Edit layer (`rowray-core::edit`).** `Edits` holds changed cells per source row
   (`BTreeMap<u32, RowPatch>`, a patch = changed columns → bytes as typed). Empty layer =
   zero cost: every read takes the existing fast path.
2. **One way to read rows.** A `Rows` view (source + edits) gives row count and a row's
   fields. Move every direct reader of `CsvSource::bytes()` that reads *cells* onto it
   (search, stats, view sort/filter, columns, check, compare, export, copy, app grid,
   totals, results). Readers that need the raw record (export of unchanged rows, line
   numbers) keep a raw path for unpatched rows.
3. **Undo / redo.** A history of operations, each with its inverse; a group (Delete on a
   selection, later paste or replace) is one step. Cmd/Ctrl+Z, Cmd/Ctrl+Shift+Z and
   Ctrl+Y. History is limited by memory (64 MB of text); when old steps are dropped the
   status line says so.
4. **Edit mode.** Files open read-only. An **Edit** switch per tab (both layouts' toolbar,
   Cmd/Ctrl+E) turns editing on; it is available only after the full row index is built.
   Turning it off with unsaved changes asks Save / Discard / Cancel.
5. **Editing in the grid.** Double-click, Enter or F2 edits the cursor's cell; typing a
   character starts editing with that character. Enter commits and moves down, Tab
   right, Shift+Enter/Shift+Tab back, Esc cancels. Alt/Option+Enter inserts a line break.
   Delete / Backspace on a selection clears its cells (one undo step). The value is kept
   exactly as typed; nothing is trimmed or reformatted.
6. **Marks.** An edited cell gets a light accent tint and a corner mark; its row number
   gets a dot. The tab title and window title get a ● while there are unsaved changes.
   The status bar shows "N cells changed".
7. **Derived results.** Totals recompute on edit. Search results, sort, filter, QA checks
   and column profile that were computed before an edit are marked "out of date · Run
   again" (no automatic re-run on a 1 GB file; rows don't jump while you type).
8. **Save (Cmd/Ctrl+S).** On a worker, with progress and Stop:
   1. Warning dialog: "Save over *name*? The original is kept as *name*.bak." Save /
      Save As… / Cancel.
   2. Write a hidden temp file next to the target (`create_new`, same folder), in the
      original encoding, BOM, delimiter and line ending. Unchanged records are copied
      byte for byte; edited records are written with the least quoting.
   3. Sync it; copy the original's permissions to it.
   4. Copy the original to `name.bak` (a clone on APFS, replacing an older `.bak`).
   5. Release the mapping, rename the temp file over the original, open and index it
      again; keep the scroll position, cursor, column layout, and re-apply sort/filter.
   A stopped or failed save leaves the original untouched and no temp file behind.
9. **Save As (Cmd/Ctrl+Shift+S).** Same writer to a new path (never over another open
   file, as Export). The tab then points at the new file; the original is not changed and
   no `.bak` is made.
10. **Encodings.** UTF-8 as is. Windows-1252 through `encoding_rs`. UTF-16 LE/BE encoded by
    hand (`encode_utf16`), BOM kept. A typed character the encoding can't hold blocks
    the save with a count and the first cell ("3 cells have characters Windows-1252 can't
    store · Go to first") and offers Save As UTF-8. Nothing is replaced silently.
11. **Safety.** Before saving, check the file on disk (size + modified time, as the Reload
    banner): if it changed, warn "*name* changed on disk since it was opened" with Save As
    / Overwrite / Cancel. A file locked by another program (Excel on Windows) gives a
    clear message and offers Save As. Closing a tab or quitting with unsaved changes asks
    Save / Don't save / Cancel (eframe close request).
12. **No cell values in logs**, as before.

## Acceptance criteria
- [ ] Saving with no edits produces a byte-identical file for every fixture (UTF-8 with and
      without BOM, UTF-16 LE/BE, Windows-1252; `\n`, `\r\n`, `\r`; quoted fields; broken
      rows; no final line end).
- [ ] After edits, the saved file read with the `csv` crate equals the model (property test
      over random edits), and every unedited line is byte-identical to the original.
- [ ] A random sequence of edits, undos and redos ends equal to the model; undo of all
      returns the original.
- [ ] Search, sort, filter, totals, checks, copy, export and compare see edited values.
- [ ] A save stopped part-way or failing (disk full simulated) leaves the original and no
      temp file; `.bak` equals the pre-save file.
- [ ] A character the encoding can't hold blocks the save with a count; Save As UTF-8 works.
- [ ] With an empty edit layer, search and sort benchmarks within 3 % of `docs/PERF.md`.
- [ ] Save of the 1 GB fixture with one edit: under 10 s (target, measured in `PERF.md`).
- [ ] Quality gates pass; files under ~500 lines; no new `unsafe`.

## Tests
- Unit: `Edits`, history, writer (quoting, line ends, encodings), `.bak` and temp handling.
- Property: round trip with no edits; random edits vs a `Vec<Vec<String>>` model (tests
  only) read back with `csv`; undo/redo sequences.
- Fuzz: `fuzz_edit_save` — random file bytes + random edit ops → save → parse back.
- UI (`egui_kittest`): edit a cell, Enter/Tab/Esc, Delete on a selection, undo, ● mark,
  save dialog, close prompt.
- Bench: `edit/read_through_empty`, `edit/save_1gb_one_edit`.

## Martin tests by hand
- [ ] Open a sample export, turn Edit on, change a few cells (one with a comma, one with a
      quote, one multi-line), undo and redo, save over the file. Open it in Excel and a
      text editor: only those lines differ; `.bak` is the old file.
- [ ] Same with a Windows-1252 file containing é/ü and with a UTF-16 file (from Excel
      "Unicode text"); type a character like 😀 and check the save is blocked with Save As
      UTF-8 offered.
- [ ] Edit the 1 GB fixture, save: progress shows, Stop leaves the file untouched; a full
      save finishes in a reasonable time.
- [ ] Change the file in another program while it has unsaved edits, then save: warning.
- [ ] On Windows: save over a file that Excel has open: clear message, Save As works.
- [ ] Close the tab / quit with unsaved changes: the prompt appears and each choice works.
