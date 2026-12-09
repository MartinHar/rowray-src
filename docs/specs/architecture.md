# Rowray — architecture

## 1. Workspace
```
rowray/
├── crates/rowray-core/   # loading, parsing, index, search, sort, stats, compare, checks
├── crates/rowray-app/    # egui UI (lib + thin binary `rowray`)
├── tools/fixtures/       # test data generator `gen-fixtures`
├── packaging/            # macOS, Windows, public-repo files
└── scripts/              # release scripts
```

## 2. Loading
- `memmap2` mapping, read-only. Detect BOM; UTF-8, UTF-16 LE/BE, Windows-1252.
- Non-UTF-8 input is converted in chunks to a temporary UTF-8 file (removed on close, and stale ones on start).
- Delimiter detection (`,` `;` tab `|`) from a sample, respecting quotes. Header row detection with manual toggle.
- Watch size and modified time; if the file changes, show a "Reload" banner and handle truncation without crashing.

## 3. Row index
- `Vec<u64>` of record start offsets. A newline inside quotes does not start a record.
- Single pass tracking quote state; parallel chunking only if the measured target is missed, and then tested against the single-pass result.
- Fields of a row are parsed on demand (`csv-core`), with a small cache for visible rows.
- Rows with the wrong field count or an unterminated quote are flagged, never dropped.

## 4. Threading
Workers run jobs with a progress value and a `CancelToken`. The UI polls each frame.
Sort and filter never reorder the file: they produce a `Vec<u32>` view of row numbers.

## 5. Numbers
`rust_decimal`. One parser in `rowray-core::number`, used by totals, sort, filter and compare, following `overview.md` → Rules for numbers.

## 6. Compare
1. Resolve the column mapping, ignored columns and key columns.
2. Pass over file A: map `hash(normalised key)` → row numbers. Verify the real key bytes on every hash hit.
3. Pass over file B: look up each key, compare the mapped cells (normalisation, then tolerance). Rows left in A are *removed*; unmatched rows in B are *added*.
4. Duplicate keys are reported and paired in order of appearance.
5. Store only row-number pairs, status and a changed-column bitmask. Cell text is read from the mapping when shown.

Normalisation order: trim → case fold → numeric parse → tolerance. Each part is off by default except exact comparison.

## 7. Settings and profiles
JSON in the OS config folder. Profiles hold keys, mapping, ignored columns, options and tolerance, never file contents.

## 8. UI
Same calm, native-feeling style as Braceray: sidebar (open and recent files, profiles), toolbar with search, grid, bottom status bar. Light, dark and system themes.

## 9. Editing (DECISIONS 035)
The mapped file is never written. Edits are a layer on top of it, like a text editor's piece table.
- `rowray-core::edit::Edits`: changed cells per source row (`BTreeMap<u32, RowPatch>`); from step 21 a logical row list `Vec<RowId>` (`Src(u32)` | `New(u32)`) built on the first insert or delete, and new rows in an append-only store; from step 22 a column list and header names. An empty layer costs nothing.
- **Reads** go through one `Rows` view (source + edits). Search, sort, filter, stats, checks, copy, export and compare use it; results computed before an edit are marked out of date, never silently reused.
- **History**: operations with their inverse; a paste, fill or replace is one step; capped by memory, with a note when old steps are dropped.
- **Save** (worker, progress, Stop): write a hidden temp file in the target's folder (`create_new`) in the original encoding, BOM, delimiter and line ending; copy unchanged records byte for byte, write edited ones with the least quoting; sync; copy permissions; copy the original to `name.bak`; release the mapping; rename the temp file over the original; reopen and re-index. A failure at any point leaves the original as it was. Non-UTF-8 files: unchanged rows are encoded back from the UTF-8 copy (lossless, tested byte for byte); a character the encoding can't hold blocks the save (counted) and Save As UTF-8 is offered.
- Before saving, size and modified time are checked against the file on disk; a change asks before overwriting.
- **Recovery** (step 22): while edits are unsaved, operations are appended to a journal in the app's data folder; deleted on save, discard or close.
