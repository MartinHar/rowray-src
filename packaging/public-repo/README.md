# Rowray

<img src="images/icon-128.png" alt="" width="96" align="right">

**Open a CSV, find things, total them, and compare two versions.**

Rowray is a free, read-only desktop app for Windows and macOS that opens CSV files up to 1 GB
in a moment, adds up the cells you select with exact decimals, checks a file for problems,
and compares two versions of a file row by row. It is made for QA work: values are shown
exactly as stored, nothing is skipped without being counted, and your files are never changed.

**[Download Rowray for Windows or macOS](https://github.com/MartinHar/rowray/releases/latest)** ·
free · no account · no internet connection needed

![Rowray comparing two 1 GB files: 2 000 differences in 5 million rows, old and new values side by side](images/screenshot.png)

## Why Rowray

- **Big files, instantly.** A 1 GB file (5 million rows) shows its first rows at once and is
  fully indexed in 1–3 seconds. Search, sort and filter it in under a second or two. There is
  no row limit like Excel's 1 048 576.
- **What you see is what is in the file.** `007` stays `007`, `1234567890123456789` keeps every
  digit, dates keep their format. Nothing is
  converted or reformatted on open.
- **Totals you can trust.** Select cells and get Sum, Average, Min and Max in **exact
  decimals**, never floating point, so `0.1 + 0.2` is `0.3`. Every cell left out of a total
  is counted in *Skipped*, and one click lists them.
- **Compare two files the way QA needs it.** Match rows by key columns (not by line
  position), see changed, added and removed rows with old → new values, and find out about
  duplicate and empty keys **before** you trust the result. Two 1 GB files compare in about
  2 seconds. Save an HTML report for the ticket.
- **A health check for any CSV.** One click finds broken rows, unclosed quotes, invalid
  characters, spaces around values, blank lines, mixed line endings and duplicate column
  names, and profiles every column.
- **Safe for sensitive data.** Read-only by design, no telemetry, no network access, no
  account. Your files never leave your computer.

## Features

### View, search, sort and filter

![The grid with the amount column selected: exact totals in the status bar](images/grid.png)

- Opens files up to 1 GB: the first rows show at once while the rest is indexed in the
  background, with progress and Cancel. Several files open in tabs.
- Detects the delimiter (`,` `;` tab `|`), the encoding (UTF-8, UTF-16, Windows-1252) and the
  header row, with manual overrides in the status bar.
- A grid that stays smooth on millions of rows: frozen header, freeze columns, resize, move,
  hide and pin columns (the layout comes back next time), type badges, Go to row.
- Values exactly as stored. Show spaces (`·`) reveals spaces at the start and end of values;
  the cell pane shows the full value.
- Broken rows (wrong number of fields, a quote never closed) are marked and kept, never
  dropped.
- Sort by one or more columns (numbers, dates, text) and filter by conditions; the file
  itself is never reordered.

![Search for "settlement": 4 659 matching cells, highlighted in the grid and listed with the text around them](images/search.png)

- Search in all columns or one: plain text, match case, whole word or regex, with the exact
  number of matching cells, a results list and next / previous.
- **Search in all open files** at once (`Mod+Shift+F`): one search runs in every open file,
  and the matches are listed by file with a count each. Click a match to go to that file and
  cell; each file also keeps the search, so its matches stay highlighted. Files that couldn't
  be opened or weren't searched are named, never skipped silently.

### Totals

- Select cells, columns or rows: Sum, Average, Min, Max, Count, Numeric and Skipped in the
  status bar, as **exact decimals, never floating point**. `1,234.56`, `$100`, `100 USD`,
  `(50)`, `12%` and `1e3` count as numbers; `007` stays text. Each column's decimal style
  (`1,234.56` or `1.234,56`) is detected. Mixed currencies are flagged.

### Compare two files

![Compare setup: key column suggested, columns paired by name, and duplicate and empty keys reported before the run](images/compare-setup.png)

- Match rows by one or more key columns, or by row number. Columns pair by name in any order;
  map renamed columns, ignore columns.
- Options: ignore case, spaces around values, numbers written differently, and a numeric
  tolerance (absolute or percent).
- Duplicate and empty keys and columns in only one file are reported before you start.
- Results: changed, added, removed and same rows, old → new values in one table, filters by
  status or column, next / previous difference, and a ruler showing where the differences
  are.
- Save a **report**: an HTML file that opens offline in any browser (ready to attach to a
  ticket) or a CSV of every difference.
- **Saved comparisons**: keep the key, mapping and options under a name and run them on new
  files.

### Health check and column profile

![Health of a file: seven findings with Show rows, and a profile of every column](images/health.png)

- One click checks the whole file: wrong field counts, unclosed quotes, invalid characters,
  values with spaces at the ends, empty rows, blank lines, mixed line endings, duplicate or
  empty column names. **Show rows** shows exactly the rows of each finding.
- A profile of every column: type, empty, unique, duplicated, min and max. Click an empty
  count to see those rows.

### Copy and export

- Copy cells as TSV for Excel, or as CSV, JSON or a Markdown table for Jira; export the rows
  shown to a new CSV file, with optional protection against spreadsheet formulas.

### Light and dark

![The same grid in the dark theme](images/grid-dark.png)

Light, dark and system themes. Not planned: formulas, charts, database connections, cloud
features, accounts, telemetry.

## Coming next: editing

Editing is planned for the next versions. **It is not in Rowray 1.2.0**: today Rowray only
reads your files. This is how it will work:

- **Read-only until you say so.** Files still open read-only; an **Edit** switch per tab turns
  editing on, so a file can't be changed by accident.
- **Cells, rows and columns.** Edit cells with undo and redo; add, delete and duplicate rows;
  paste blocks from Excel; fill down; find and replace (also with regex); add, rename and
  delete columns. Edited cells are marked until you save.
- **Safe saving.** **Save** replaces the file only after a warning and keeps the previous
  version next to it as `name.bak`; **Save As** writes a new file. Saving writes a temporary
  copy first, so a failed or stopped save leaves your file as it was. If the file changed on
  disk in the meantime, Rowray asks before overwriting it.
- **Nothing else changes.** The file keeps its encoding, delimiter, line endings and quoting;
  rows you didn't edit are written back byte for byte, so a diff shows only your changes.
  Values are saved exactly as typed: `007` stays `007`.
- **Large files too.** Edits are kept beside the file until you save, so editing a 1 GB file
  stays fast.
- **See and undo your changes.** A list of every unsaved change, a compare of your edits with
  the file on disk, and unsaved edits restored after a crash.

This README will be updated when editing is released.

## How Rowray compares

Rowray does one job: **look at CSV files and compare them, without changing them**. Here is
how it sits next to tools people often use for the same work.

| | **Rowray** | Excel | Modern CSV | Tad | Beyond Compare | WinMerge |
|---|---|---|---|---|---|---|
| Made for | Viewing, totalling, checking and comparing CSV | Spreadsheets | Editing CSV | Viewing and pivoting data (CSV, Parquet, databases) | Comparing files and folders | Comparing files and folders |
| Price | **Free** | Paid (Microsoft 365 / Office) | Free tier; Premium $49 / year or $69 once | Free (open source) | $35 Standard, $70 Pro | Free (open source) |
| Windows and macOS | ✓ | ✓ | ✓ (and Linux) | ✓ (and Linux) | ✓ (and Linux) | Windows only |
| Values shown exactly as stored | ✓ | — converts leading zeros, long numbers and dates by default | ✓ | Column types are detected on load | ✓ | ✓ |
| Totals of selected cells in exact decimals | ✓ with skipped cells listed | Floating point (15 significant digits) | — | — | — | — |
| Compare two CSV files by key columns | ✓ | — | — | — | ✓ | — (line by line) |
| Duplicate and empty keys reported before comparing | ✓ | — | — | — | — | — |
| Offline HTML report of a comparison | ✓ | — | — | — | ✓ | ✓ |
| File health check and column profile | ✓ | — | Column statistics (paid) | — | — | — |
| Can change your file | **Never** (read-only) | Yes | Yes (has a read-only mode) | No | Yes | Yes |

✓ built in · — not built in, or not in the product's documentation. From each product's
public documentation and pricing pages in December 2026; products change, so check their
sites for the latest. If something here is
wrong, please [open an issue](https://github.com/MartinHar/rowray/issues/new/choose) and it
will be corrected.

**In short:**
- **Instead of Excel:** Rowray opens files with more rows than Excel's 1 048 576, never turns `007` into
  `7` or a long ID into `1.23457E+18`, and adds money up exactly. You don't have to import a
  file with the right column types first just to look at it.
- **Instead of a CSV editor:** Rowray can't change the file by accident, and it adds a
  key-based compare, a health check and exact totals.
- **Instead of a diff tool:** Rowray understands rows and columns: it matches rows by key
  wherever they are in the file, pairs columns by name in any order, compares numbers by
  value with a tolerance, and warns about duplicate keys first. It stays fast on two 1 GB
  files.

**When another tool is the better choice:**
- You need to **edit** the data, use formulas or make charts: use a spreadsheet or a CSV
  editor.
- You need **pivot tables, SQL** or Parquet files: use Tad or a database tool.
- You compare **source code, folders or text documents**: use Beyond Compare or WinMerge.
- You work on **Linux**: Rowray runs on Windows and macOS only.

## Install

Download the latest release from
[GitHub Releases](https://github.com/MartinHar/rowray/releases/latest). Rowray is a free
project, so its builds are not code-signed; your system asks once before the first launch.

### Windows 10 / 11 (x64)
1. Download `Rowray-<version>-windows-x64.zip` and extract it.
2. Run `Rowray.exe`. No installation is needed.
3. If **SmartScreen** says "Windows protected your PC": click **More info**, then **Run anyway**.

To open `.csv` files with Rowray: right-click a file → *Open with* → *Choose another app* →
*Look for another app on this PC* → select `Rowray.exe`.

### macOS 11+ (Apple Silicon and Intel)
1. Download `Rowray-<version>-macos-universal.dmg`, open it and drag **Rowray** to
   **Applications**.
2. First launch: if macOS says it can't verify the developer, open *System Settings → Privacy &
   Security*, scroll down and click **Open Anyway**. Or in Terminal:
   `xattr -dr com.apple.quarantine /Applications/Rowray.app`
3. Rowray then appears in Finder's *Open With* menu for `.csv`, `.tsv` and `.txt` files.

Check a download against `SHA256SUMS.txt` from the same release:
`shasum -a 256 <file>` (macOS) or `Get-FileHash <file>` (PowerShell).

## Keyboard shortcuts

`Mod` is Cmd on macOS and Ctrl on Windows.

| Keys | Action |
|---|---|
| `Mod+O` / `Mod+W` | Open a file / close the tab |
| `Mod+1` … `Mod+9`, `Ctrl+Tab` | Switch tabs |
| `Mod+F` | Search |
| `Mod+Shift+F` | Search in all open files |
| `Enter` / `Shift+Enter`, `F3` / `Shift+F3` | Next / previous match |
| `Mod+G` | Go to row |
| `Mod+A`, `Shift+arrows`, `Mod+click` | Select everything, stretch, add a range |
| `Mod+C` / `Mod+Shift+C` | Copy as TSV / as a Markdown table |
| `Space` | Cell details |
| `Mod+.` | Show spaces |
| `Mod+Home` / `Mod+End` | First / last row |
| `F7` / `Shift+F7`, `Alt+↓` / `Alt+↑` | Next / previous difference (compare) |
| `Mod+Shift+D` | Frame-time overlay |

## Performance

Measured on an Apple M3 Pro (12 cores, 18 GB) with a generated 1 GB file (5.1 million rows ×
20 columns) and a pair of 1 GB files to compare.

| Action | Target | Measured |
|---|---|---|
| First rows visible | < 1 s | a few milliseconds |
| Full index | < 10 s | 0.8–3.2 s |
| Search in every cell | < 3 s | 0.2 s plain text, up to 2 s for a regex |
| Sort by one column | < 5 s | 0.3–0.6 s |
| Compare two 1 GB files | < 60 s | 1.3–2.2 s |
| Memory while comparing (files excluded) | < 1.5 GB | about 310 MB |
| Scrolling | 60 fps | frames under 2 ms (p99) |

## Privacy

Rowray never sends your data anywhere: no telemetry, no accounts, no network access. Files are
opened read-only and never modified. If the app crashes, it writes a local log (without any
cell values) and offers to open a prefilled GitHub issue in your browser; nothing is sent
automatically.

### Where the app keeps its files
- Settings, recent files, column layouts, saved comparisons and crash logs:
  `~/Library/Application Support/io.github.martinhar.rowray/` (macOS),
  `%APPDATA%\martinhar\rowray\config\` (Windows). Saved comparisons hold column names and
  options, never file contents. Recent searches are kept only while Rowray runs.
- Files that aren't UTF-8 are read through a temporary UTF-8 copy in the system temp folder
  (`rowray`), removed when the file is closed.

## Problems and ideas

Please [open an issue](https://github.com/MartinHar/rowray/issues/new/choose). For a crash,
the app's crash dialog fills in the details for you. Please don't attach files with private
data. Security problems: see [SECURITY.md](SECURITY.md).

## License

Rowray is **freeware**: free to use on any number of computers, for personal and commercial
purposes. Modifying, reverse engineering and reselling it are not allowed; the source code is
not published. The full terms are in [LICENSE](LICENSE); the open-source components it is
built with and their licenses are in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) (also
in the app: *Settings → About Rowray → Third-party licenses*).
