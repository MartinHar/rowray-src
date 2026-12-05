# Rowray

<img src="images/icon-128.png" alt="" width="96" align="right">

**Open a CSV, find things, total them, and compare two versions.**

Rowray is a free, read-only desktop app for Windows and macOS that opens CSV files up to 1 GB
in a moment, adds up the cells you select with exact decimals, and compares two versions of
a file row by row. It is made for QA work: values are shown exactly as stored, nothing is
skipped without being counted, and your files are never changed.

![Rowray comparing two 1 GB files: 2 000 differences in 5 million rows, old and new values side by side](images/screenshot.png)

## Features

**View and search**
- Opens files up to 1 GB: the first rows show at once while the rest is indexed in the
  background (a 1 GB file takes 1–3 s), with progress and Cancel. Several files open in tabs.
- Detects the delimiter (`,` `;` tab `|`), the encoding (UTF-8, UTF-16, Windows-1252) and the
  header row, with manual overrides in the status bar.
- A grid that stays smooth on millions of rows: frozen header, freeze columns, resize, move,
  hide and pin columns (the layout comes back next time), type badges, Go to row.
- Values exactly as stored: no reformatting of dates, long IDs or leading zeros. Show spaces
  (`·`) reveals spaces at the start and end of values; the cell pane shows the full value.
- Broken rows (wrong number of fields, a quote never closed) are marked and kept, never
  dropped.
- Search in all columns or one: plain text, match case, whole word or regex, with the exact
  number of matching cells, a results list and next / previous.
- Sort by one or more columns (numbers, dates, text) and filter by conditions; the file
  itself is never reordered.

**Totals**
- Select cells, columns or rows: Sum, Average, Min, Max, Count, Numeric and Skipped in the
  status bar, as **exact decimals, never floating point**. `1,234.56`, `$100`, `100 USD`,
  `(50)`, `12%` and `1e3` count as numbers; `007` stays text. Every cell left out is counted
  in Skipped, and one click lists them.

**Compare two files**
- Match rows by one or more key columns, or by row number. Columns pair by name in any order;
  map renamed columns, ignore columns.
- Options: ignore case, spaces around values, numbers written differently, and a numeric
  tolerance (absolute or percent).
- Duplicate and empty keys and columns in one file are reported before you start.
- Results: changed, added, removed and same rows, old → new values in one table, filters by
  status or column, next / previous difference. Two 1 GB files compare in about 2 seconds.
- Save a **report**: an HTML file that opens offline in any browser (ready to attach to a
  ticket) or a CSV of every difference.
- **Saved comparisons**: keep the key, mapping and options under a name and run them on new
  files.

**Copy and export**
- Copy cells as TSV for Excel, or as CSV, JSON or a Markdown table for Jira; export the rows
  shown to a new CSV file, with optional protection against spreadsheet formulas.

**Health**
- One click checks the whole file: wrong field counts, unclosed quotes, invalid characters,
  values with spaces at the ends, empty rows, blank lines, mixed line endings, duplicate or
  empty column names. "Show rows" shows exactly the rows of each finding.
- A profile of every column: type, empty, unique, duplicated, min and max.

Light, dark and system themes. Not planned: editing, formulas, charts, database connections,
cloud features, accounts, telemetry.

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
