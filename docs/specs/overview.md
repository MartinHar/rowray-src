# Rowray — product overview

**Open a CSV, find things, total them, and compare two versions.**

## Project constants
| Constant | Value |
|---|---|
| App name / binary | Rowray / `rowray` |
| License | Freeware, all rights reserved |
| Copyright holder | Martin Harutyunyan |
| Code repo (private) | `https://github.com/MartinHar/rowray-src` |
| Public repo | `https://github.com/MartinHar/rowray` (downloads, README, issues) |
| macOS bundle id | `io.github.martinhar.rowray` |
| Budget | $0: no Apple Developer account, no signing certificate |

## Platforms
| OS | Build |
|---|---|
| macOS 11+ | Universal `.dmg`, ad-hoc signed |
| Windows 10/11 x64 | Portable `.zip`, unsigned |

## V1 features
**View and search**
- Files up to 1 GB; frozen header row and columns; smooth scrolling
- Auto-detected delimiter and encoding, with manual override
- Global and column search: plain, case, whole word, regex; match count; next / previous
- Search in all open files at once, results grouped by file
- Sort and filter
- Status bar for a selection: sum, count, numeric count, average, min, max, skipped
- Copy as CSV / TSV / JSON / Markdown; export filtered rows

**Compare**
- Two files, matched by one or more key columns, or by row number
- Added, removed, changed, unchanged; changed cells highlighted; next difference
- Ignore columns, numeric tolerance, ignore case / surrounding spaces / column order
- Column mapping for renamed headers; duplicate and empty key warnings
- Export differences as CSV or a self-contained HTML report
- Saved comparison profiles

**QA checks**
- Broken rows and wrong column counts; duplicates, empty and unique values per column

## Editing (steps 20–22)
- Files open read-only; an **Edit** switch per tab turns editing on
- Edit cells, undo / redo; add, delete, duplicate rows; paste blocks; fill down; find & replace
- Add, delete, rename columns; save the column order
- **Save** replaces the file after a warning and keeps the previous version as `name.bak`; **Save As** writes a new file
- Saved in the file's own encoding, BOM, delimiter and line ending; unchanged rows are written byte for byte
- Review changes, compare with the file on disk, restore unsaved edits after a crash

## V2
Validation rules, group by with totals, masking of sensitive columns in reports.
The command line comes last and is not a priority.

## Not planned
Formulas, charts, database connections, cloud sync, files over 1 GB (they may open, with a warning, but are not tested or supported).

## Rules for numbers
| Cell | Treated as |
|---|---|
| `1234.56`, `-5`, `+5`, `1e3` | number |
| `1,234.56` | number (column format "dot decimal", the default) |
| `1.234,56` | number when the column format is "comma decimal" |
| `$100`, `€100`, `100 USD`, `AMD 100` | number; mixed currencies in a selection show a warning |
| `(50)` | -50 |
| `12%` | 0.12, with a note in the tooltip |
| `007` (leading zero integer) | text (likely an ID) |
| empty | not counted; shown as empty |
| anything else, or beyond decimal precision | text; counted as skipped |

The column format is detected from a sample and can be changed by right-clicking the header.
**Count** = non-empty selected cells. **Numeric count** = cells used in the sum.

## Performance targets
Reference file: 1 GB, about 5 million rows × 20 columns. These are goals, to be measured on Martin's machine.

| Action | Target |
|---|---|
| First rows visible | < 1 s |
| Full indexing | < 10 s |
| Full-text search | < 3 s |
| Sort by one column | < 5 s |
| Compare two 1 GB files | < 60 s |
| Peak memory during compare (excluding mapped files) | < 1.5 GB |
| Scrolling | frame p99 < 16 ms |
| Save 1 GB file with a few edits | < 10 s |
| Download size | < 20 MB |
