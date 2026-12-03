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
