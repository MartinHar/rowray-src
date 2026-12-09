# Step 22 — Columns, review changes and crash recovery

**Phase:** Edit · **Depends on:** 21 · **Design:** `architecture.md` §9, DECISIONS 035

## Goal
Change the file's columns, see every unsaved change in one place, compare the edited file
with the file on disk, and keep unsaved edits safe if Rowray or the computer crashes.

## Tasks
1. **Column layer.** `Edits` gains a column list (`Src(u32)` / `New(u32)`) and header
   names. Add column left / right, delete columns, rename (double-click the header in Edit
   mode), and **save the current column order** (moving columns stays a view setting
   unless "Save column order" is ticked in the save dialog). All undoable.
2. **Review changes panel.** Lists changed cells (row, column, old → new), added and
   deleted rows and column changes, with jump to each and "Undo this change" where it is
   safe (a cell edit; row and column ops undo through history only). Virtualised list for
   millions of changes.
3. **Compare with the file on disk.** Opens a compare tab between the saved file and the
   edited version, matched by row number or by a key, using the existing compare engine
   reading through `Rows` (no temp file). The report export works as usual.
4. **Recovery journal.** While a file has unsaved edits, every operation is appended to a
   journal in the app's data folder (one file per open file, named by a hash of the path,
   readable only by the user). It stores the file's size and modified time and the
   operations. Deleted on save, discard or close without saving. On start, a journal
   whose file still matches offers "Restore unsaved changes to *name*?"; one whose file
   changed offers "Open as Save As copy" or "Discard". Setting: "Keep unsaved edits after
   a crash" (on by default, Martin can change).
5. **Save note.** After saving: "Saved name.csv · 12 cells, 3 rows added, 1 column renamed ·
   original kept as name.csv.bak".

## Acceptance criteria
- [ ] Column ops with random cell and row ops match the model; saved file reads back equal.
- [ ] Review changes lists exactly the changes in history (property test).
- [ ] Compare with disk shows exactly the edits (added/removed/changed counts match).
- [ ] Killing the app mid-edit and restarting restores identical edits (test drives the
      journal reader with a truncated last record: the record is dropped and counted).
- [ ] The journal never leaves the data folder, and is removed on save/discard.

## Tests
Unit/property tests for column ops, review list and journal (including a torn last
write); UI tests for rename, review panel, restore prompt.

## Martin tests by hand
- [ ] Add, rename and delete columns; save; open in Excel.
- [ ] Make edits, open Review changes, jump to some, undo one.
- [ ] Compare with the file on disk: the compare view shows your edits.
- [ ] Make edits, force-quit Rowray (Activity Monitor / Task Manager), start it again:
      restore works; discard removes the journal.
