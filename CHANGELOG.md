# Changelog

All notable changes to Rowray. Versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [1.3.0] - 2026-12-10
Editing: change cells, rows and columns, save safely with a `.bak`, review your changes, and get them back after a crash.

### Added
- Columns, in Edit mode: right-click a header to insert a column left or right, delete
  the selected columns, or rename one (or double-click the header). Each is one undo
  step. Moved columns are saved in their new order only if "Save column order" is ticked
  in the save dialog.
- **Review** in the edit bar lists every unsaved change (columns, added and deleted rows,
  cells with old → new); click a line to jump to it, or **Undo** to put one cell back.
  **Compare with file on disk** opens a comparison of the file on disk with your edits.
- Unsaved edits survive a crash: they are kept in a private file in the app's data
  folder (removed on save or discard). The next start asks "Restore unsaved changes to
  *name*?". If the file changed since, the edits open as a copy that only Save As
  writes. Settings: "Keep unsaved edits after a crash" (on).
- The save note says what was saved: "Saved t.csv · 12 cells changed · 3 rows added ·
  1 column renamed · original kept as t.csv.bak".
- Editing (files still open read-only): turn on **Edit** for a tab (Cmd/Ctrl+E), then
  double-click a cell, press Enter or F2, or start typing. Enter, Tab and Shift+Tab move
  on; Esc cancels; Alt+Enter adds a line break. Delete clears the selected cells.
  Cmd/Ctrl+Z undoes, Cmd/Ctrl+Shift+Z (or Ctrl+Y) redoes.
- Edited cells are tinted and marked; the tab name shows • and the window title ● while
  there are unsaved changes; the status bar counts the changed cells.
- Save (Cmd/Ctrl+S) replaces the file after a warning and keeps the old one as
  `name.bak`; Save As (Cmd/Ctrl+Shift+S) writes a new file. Unchanged rows are saved
  byte for byte, in the file's own encoding (UTF-8, UTF-16, Windows-1252). Saving shows
  progress and can be stopped; a stopped or failed save leaves the file as it was.
- Saving warns when the file changed on disk since it was opened, and refuses values the
  file's encoding can't store (with Save As UTF-8 offered). Closing a tab, turning Edit off
  or quitting with unsaved changes asks to save.
- After an edit, search results, the sort/filter view and the file check say they are out
  of date, with Run again; selection totals update at once.
- Rows, in Edit mode: insert above (Cmd/Ctrl+Shift+=) or below, duplicate
  (Cmd/Ctrl+Shift+D) and delete (Cmd/Ctrl+−) the selected rows, from the keys or the
  right-click menu. A sorted or filtered view keeps the new rows in sight.
- Paste (Cmd/Ctrl+V) a value into every selected cell, or a block copied from Excel or
  Rowray from the cursor on; past the last row it asks before adding rows, and columns
  that don't fit are counted. Fill down (Cmd/Ctrl+D) copies the top value down.
- Find and replace (⌘⌥F on macOS, Ctrl+H on Windows): replace in the current cell and go
  on, or replace all after a preview of how many cells change. Regex groups (`$1`) work
  in Regex mode.
- Each of these is one undo step; large ones show progress and can be stopped. The status
  bar and the save note count rows added and deleted.

### Changed
- The debug overlay moved to Cmd/Ctrl+Alt+Shift+D.

## [1.2.0] - 2026-12-09
Search every open file at once, and no more overlapping controls in narrow windows.

### Added
- Search in all open files (Cmd/Ctrl+Shift+F, or "Search in open files…" in the search
  menu): one search runs in every open file tab, and the matches are listed by file.
  Click one to go to it. Each tab also shows the search as its own (highlights, count,
  next / previous).

### Fixed
- Native Calm search box: the options button shows a sliders icon instead of a second
  ⌄, so it no longer looks like "Next match".
- Filter: the value field's text and caret no longer start right against its left edge.
- Small buttons (Choose…, Show them, Show all, Stop adding up, Add up again) have room
  around their text; the close buttons of Go to row and the search results list match the
  other close buttons.
- Compare setup, Columns table: names no longer touch the edge of their row's stripe.
- Narrow windows: nothing is drawn over anything else any more. Go to row moves the
  toolbar's right side to a second line instead of covering Filter and Sort; filter
  conditions, compare result buttons and filters wrap to more lines; the compare setup
  puts the columns table and options one below the other, and shows a file's size and
  rows under its name; the Native Calm search box narrows instead of covering the mode
  switch.
- Apply filter, Clear, Next broken row, Unfreeze and Stop have the same padding as the
  other small buttons.

## [1.1.1] - 2026-12-07
Bug fixes: long names no longer overlap buttons, and compare results columns can be
resized.

### Fixed
- Compare results: drag a column header's right edge to resize the column, double-click
  it to fit. Columns now start wide enough for a changed value's old and new text, so
  “2021-02-25 2019-12-31” is no longer cut off.
- Compare setup: a long file name no longer runs under the file size and the Choose…
  button; it is shortened with “…” (the full path shows on hover).
- Home, Saved comparisons: a long profile name no longer runs under Run, Rename and Delete.
- Columns list: a long column name no longer runs under its type tag.
- Native Calm sidebar: with Columns open, the sidebar no longer scrolls by a few points,
  which covered the right edge with a scroll bar and cut the hint under the list.
- Native Calm sidebar: the open Columns section shows just “3 of 3”, not a second
  “Columns” heading.

### Security
- serde_json 1.0.157 (RUSTSEC-2026-0649; Rowray doesn't use the affected `RawValue`).

## [1.1.0] - 2026-12-06
A second look for Rowray, accent colours, and a calmer, steadier interface. Files are still
only read, never changed.

### Added
- **Native Calm layout** (Settings → Layout): a macOS-style window with View, Compare and
  Checks in the toolbar; a sidebar of open files, recent files, saved comparisons and the
  columns of the file shown; a column inspector at the right with the selection's totals
  (click to copy), number format, sort, filter and hide; and a right-click menu on cells.
  Type `:14` in its search box to go to row 14. Light and dark. Split Desk stays the default.
- **Accent colour** (Settings → Accent): Layout default, Blue, Purple, Pink, Red, Orange,
  Green or Graphite, each tuned for light and dark. Saved between runs.
- Compare results: **Side by side | One table**. Side by side shows A's values at the left
  and B's at the right, rows aligned and scrolled together.

### Changed
- **Numbers use comma grouping**: totals and row counts show as `4,599.9406` and `10,020`.
  Cell values are still shown exactly as stored, and a click on a total copies the plain
  value.
- **Sum and Count are always shown** in the status bar. When space is short, Average, Min,
  Max and Numeric move under a "+N" note, then file details give way. Sum shows "—" when the
  selection has no numbers.
- **The file toolbar stays on one line**: in a narrower window, Go to row, Show spaces and
  Cell details move into a More menu, then Filter and Sort become icons, then Copy and
  Export join More.
- **Hover animation everywhere**: buttons, tabs, menus, lists and option rows fade their
  highlight in and out. Recent files on Home are full-width rows that highlight on hover.
- **Calmer loading**: one line with percent, time and Cancel over a slim progress bar,
  instead of a large spinner.
- **Settings menu redesigned**: Layout and Theme are segmented controls, the accent is a row
  of swatches, the options are switches. The menu stays open while you try a theme or accent.
- **Dialogs tidied**: every dialog has the same margins, title row and buttons; options show
  their explanation right under them, and the whole row can be clicked.

### Fixed
- The tab bar is shorter, and tabs, Settings and labels show the normal arrow instead of a
  text cursor. The message of a file that can't be opened, and its path, can still be
  selected and copied.
- Home: "Saved comparisons" and "Recent files" start on the same line and line up with the
  boxes above them.
- Compare setup: the column dropdowns use the same chevron as every other dropdown; warnings
  no longer stretch their words.
- Compare results: a long warnings line no longer covers the "= Same" count.
- Health: the count of findings on the selected Health tab is readable again, and the list
  always shows at least nine findings before it scrolls, saying how many are out of view.


## [1.0.0] - 2026-12-05
The first release of Rowray: a free, read-only CSV viewer and compare tool for Windows and
macOS, made for QA work. Files are never changed, values are shown exactly as stored, and
nothing is sent anywhere.

### Added
- **Open** CSV files up to 1 GB: the first rows show at once while the rest is indexed in the
  background (a 1 GB file in 1–3 s). Delimiter (`,` `;` tab `|`), encoding (UTF-8, UTF-16,
  Windows-1252) and header row are detected, with overrides in the status bar. Several files
  open in tabs; Recent files on Home; drag and drop; Finder's Open With on macOS.
- **Grid** that stays smooth on millions of rows: frozen header, freeze, resize, move, hide
  and pin columns (the layout comes back next time), type badges, Go to row, Show spaces and
  a cell details pane. Broken rows are marked and kept, never dropped.
- **Search** in all columns or one: plain text, match case, whole word or regex, with the
  exact number of matching cells, a results list and next / previous.
- **Sort and filter** by one or more columns (numbers, dates, text) and by conditions; the
  file itself is never reordered.
- **Totals** of the selected cells: Sum, Average, Min, Max, Count, Numeric and Skipped, as
  exact decimals (never floating point). Every cell left out is counted, and one click
  lists them.
- **Compare two files** by key columns or row number, with renamed and reordered columns,
  ignored columns, ignore case, spaces, numbers written differently and a numeric
  tolerance. Duplicate and empty keys are reported before you start. Results show changed,
  added, removed and same rows with old → new values, filters and next / previous
  difference. Two 1 GB files compare in about 2 seconds.
- **Compare reports** (an HTML file that opens offline, or a CSV of every difference) and
  **saved comparisons** to run again on new files.
- **Copy and export**: TSV for Excel, CSV, JSON or a Markdown table for Jira; export the rows
  shown to a new CSV file, with optional protection against spreadsheet formulas.
- **Health**: one click checks the whole file (wrong field counts, unclosed quotes, invalid
  characters, spaces at the ends of values, empty rows, blank lines, mixed line endings,
  duplicate or empty column names) and profiles every column (type, empty, unique,
  duplicated, min, max). "Show rows" shows exactly the rows of each finding.
- Light, dark and system themes; About Rowray with the third-party licenses.
- If Rowray crashes, it saves a local crash log (never with values from your files) and can
  open a prefilled GitHub issue, only when you click.

### Downloads
- Windows 10 / 11 x64: portable zip, no installation. macOS 11+: universal dmg (Apple Silicon
  and Intel). The builds are not code-signed: see the README for the one-time first-launch
  step. Check downloads against `SHA256SUMS.txt`.

## [0.1.0] - development builds (never released)
### Added
- Downloads for Windows (portable zip) and macOS (universal dmg for Apple Silicon and Intel),
  with LICENSE and the third-party licenses in each. On macOS, Rowray appears in Finder's
  Open With menu for CSV, TSV and text files.
- App icon, and **About Rowray** in the Settings menu: version, license, the project page and
  the third-party licenses.
- If Rowray ever crashes, it saves a local crash log (never with values from your files) and
  shows "Rowray hit a bug" with the log's location; "Open issue on GitHub" opens a prefilled
  issue in your browser only if you click it. Nothing is sent automatically.
- Health view: the file toolbar's switch now has **Data | Health**. Health reads every row
  (on all cores, with progress and Stop) and lists what is wrong: rows with the wrong
  number of fields, a quote never closed, bytes that aren't valid UTF-8 or characters that
  couldn't be read, values with spaces at the start or end, empty rows, blank lines, rows
  with another line ending, duplicate or empty column names. "Show rows" shows just those
  rows in the grid (a chip in the filter strip; × shows every row again). Below, a profile
  of every column: type, empty, unique, duplicated, min and max as stored; click an empty
  count to see those rows. Unique counts use fixed memory and say "≈" when estimated.
- Compare reports: "Report…" on the results saves an HTML report that opens offline in any
  browser (files, options, summary, warnings, changes per column and the first 10 000
  differences, with the total) or a CSV of every difference, ready to attach to a ticket.
  Values are shown exactly as stored, and text from the files is never read as HTML.
- Saved comparisons: "Save as profile" keeps the key, column mapping, ignored columns and
  options under a name. Load it on the setup screen, or run it on new files from Home,
  where profiles can also be renamed and deleted. Rowray warns when the new files lack a
  column the profile uses.
- Compare screen. Start it from Home ("Compare two files"), with "Compare with…" in a
  file's toolbar, or by dropping two files on Home; each comparison opens in its own tab.
  The setup suggests a key column, shows the columns of both files (map a renamed column,
  untick a column to ignore it), the options, and warns about duplicate and empty keys and
  columns in one file before you start. The results show how many rows changed, were added,
  removed or are the same, with a bar and the warnings; filter by status or by changed
  column, jump to the next or previous difference (Option/Alt+↓ / ↑, or F7 / Shift+F7), and read old and new
  values side by side in one table, with a ruler showing where the differences are.
  Hovering an added or removed row says which file and row it comes from and why it has no
  partner: its key is not in the other file, or the key is on more rows of this file than
  of the other.
- Compare engine: matches the rows of two files by one or
  more key columns or by row number, pairs columns by name in any order or by position with
  renamed columns, and finds added, removed and changed rows and the changed cells. Options:
  ignore columns, spaces around values, case, numbers written differently, and a numeric
  tolerance (absolute or percent). Duplicate and empty keys, columns in one file only and
  broken rows are reported. Two 1 GB files compare in about 2 seconds.
- Copy and export. Cmd/Ctrl+C copies the selected cells as TSV (one cell as its plain
  value), ready to paste into Excel; Cmd/Ctrl+Shift+C copies a Markdown table for Jira. The
  Copy button opens "Copy and export" with TSV, CSV, JSON and Markdown, with or without
  headers, and a preview. Export writes the rows shown (filter and sort applied) to a new
  CSV file, every column or the columns shown, with optional protection against
  spreadsheet formulas. Rowray never writes over a file it has open.

### Changed
- New look (Split Desk): files open in tabs next to a Home tab (Cmd/Ctrl+1…9, Ctrl+Tab,
  Cmd/Ctrl+W; middle-click closes a tab). Home has the drop box, Open file… and Recent files.
  The theme is under Settings. Encoding, delimiter and Header row moved to the status bar.
  New indigo colours in light and dark, checked for contrast.
- The look now follows the Split Desk mockup closely: the system's own font (San Francisco on
  macOS, Segoe UI on Windows) with bold headings; one compact search field with the match
  count, previous / next, the results list and the Aa / ab / .* options inside; Filter and
  Sort buttons with counts; filter conditions as chips on one line; bold column headers with
  the type right after the name; numbers right-aligned so decimals line up; the cursor's row
  and borderless encoding, delimiter and header chips in the status bar, totals at the right.

### Fixed
- The × on a file or comparison tab now closes it (the click went to the tab itself).
- The selection totals no longer overlap the encoding, delimiter and header chips when the
  window is narrow: they move to a second status-bar line.
- A file opened from the command line with a relative path is saved in Recent as a full path,
  so it no longer shows twice and still opens when Rowray is started from another folder.
  Relative entries left in old settings are dropped. Recent entries are aligned left.

### Added
- Columns panel on the left: find a column by name, show or hide it, drag to reorder, pin up
  to a column, click a name to go to it. The layout of each file comes back the next time it
  opens, as long as its header is the same (only a hash of the header is saved, no names).
- Type badges on each column (ID, 123, 1.0, date, time, Aa), read from the first 200 rows.
- Show spaces (Cmd/Ctrl+.): spaces at the start and end of values show as `·` and empty
  cells say "empty". Display only: totals, search, sort and filter use the stored value.
- Sort and filter: right-click a column header to sort ascending or descending, add more
  columns with "Then by", and choose how a column compares (Auto, Text, Number, Date). Numbers
  sort as exact decimals, ISO dates and times by their moment in UTC; cells that aren't numbers
  or dates come after them and empty cells always last, and the strip says how many. The sort
  is stable. The filter bar (Filter, or "Filter by this column…") keeps rows where all or any
  conditions hold: contains, doesn't contain, equals, doesn't equal, regex, empty, not empty,
  number ≥, ≤ or between, with Match case. The strip shows "Showing N of M rows" and how the
  rows are sorted, with progress and Stop while it works (a 1 GB file sorts in about 0.6 s)
  and one "Clear filter and sort" button. Row numbers stay the file's; Go to row says when the
  filter hides a row. Totals and search follow the rows shown. The file is never changed.
- Search: a search bar above the grid (Cmd/Ctrl+F) finds cells in all columns or one column,
  as plain text or a regular expression, with Match case and Whole word. Enter searches (or
  goes to the next match), Shift+Enter goes back, F3 / Shift+F3 work anywhere; moves wrap at
  the ends. Matching cells are highlighted, the current one stronger. The exact number of
  matching cells counts up while the search runs (a 1 GB file takes about 0.2 s for plain
  text, up to 2 s for a regex), and Stop keeps what was found. The results list shows each
  matching cell with the text around the match; click one to jump to it. An invalid regex
  says what is wrong. Recent searches are kept while Rowray runs (never saved to disk), with
  Clear history.
- Selection and totals: select cells (click, drag, Shift-click), add ranges with Cmd/Ctrl-click,
  whole columns (click the header), whole rows (click the row number), everything
  (Cmd/Ctrl+A); Shift+arrows stretch, Esc goes back to one cell. From two cells on, the status
  bar shows Sum, Average, Min, Max, Count, Numeric and Skipped, as exact decimals (never
  floats); overlapping ranges count each cell once. Click a value to copy it; click Skipped to
  list the cells left out and jump to them. Warnings for mixed currencies and fields broken
  rows don't have; percent cells are noted in the Sum tooltip. Numbers follow the rules table:
  `1,234.56`, `$100`, `100 USD`, `AMD 100`, `(50)`, `12%`, `1e3`; `007` stays text. Each
  column's decimal style (`1,234.56` or `1.234,56`) is detected and can be set in the header
  menu. Large selections are added up on a worker with progress and a stop button (a full
  column of the 1 GB file takes about 0.2 s).
- Grid view: the rows of the file in a table that stays smooth on millions of rows (only the
  rows and columns on screen are read and drawn). Row numbers; header row always visible;
  freeze the first columns; resize (drag the edge), auto-fit (double-click the edge or the
  header menu), hide, show and move columns (drag the header). Values are shown exactly as
  stored; line breaks and tabs inside a cell show as marks, and the cell details pane
  (Space) shows the full value with spaces at the ends, line breaks and length. Broken rows
  are marked, with their line and problem, and "Next broken row"; extra fields get their own
  columns. Go to row (Cmd/Ctrl+G); arrows, Page Up/Down, Home/End, Cmd/Ctrl+Home/End.
  Debug overlay with frame times (Cmd/Ctrl+Shift+D).
- App shell: open files with the Open dialog (Cmd/Ctrl+O), drag & drop, the Recent list or the
  command line, and on macOS from Finder (Open With / double-click, once Rowray is packaged as an app); several files open at once in the sidebar (close with × or Cmd/Ctrl+W). Each file
  opens and indexes on a worker with a progress bar and Cancel; the first rows' summary shows at
  once. A "changed on disk" banner offers Reload. Delimiter, encoding and header overrides in the
  toolbar. Light, dark and system theme; theme, recent files and sidebar saved in the OS config
  folder. Until the grid arrives (step 06), the centre shows a file summary: size, encoding,
  delimiter, header, line ending, rows, columns, broken rows and column names.
- Row index and field parsing (`rowray-core`): one pass records where every row starts, so any
  row is read on demand (quoted line breaks, `""` and `\r`, `\n`, `\r\n` handled as the `csv`
  crate does; empty lines skipped). Rows with too many or too few fields, and a quote never
  closed, are flagged with their line number and kept. Progress and cancel; the first rows are
  available in milliseconds. The 1 GB reference file indexes in about 1–3 s.
- `index_any_bytes` fuzz target and `criterion` benches (`cargo bench -p rowray-core`).
- File loading (`rowray-core`): read-only memory mapping; UTF-8 (with or without BOM), UTF-16 LE/BE
  (with or without BOM) and Windows-1252 detection; non-UTF-8 files read through a private temp
  UTF-8 copy with progress and cancel, removed on close and at the next start after a crash;
  delimiter (`,` `;` tab `|`), header and line-ending detection with overrides; clear messages for
  missing, folder, permission, empty, binary and UTF-32 files; warning above 1.1 GB and for
  replaced characters; change detection (modified, truncated, missing). On macOS, a file cut short by
  another program while open no longer crashes Rowray (reads past the cut see zeros, the file is
  reported as truncated).
- `load_any_bytes` fuzz target.
- `gen-fixtures`: deterministic synthetic CSV data (`transactions` up to 1 GB, `variants/` for
  delimiter, encoding, header and broken-row detection, `compare/` pairs, number-rules table), each
  with a JSON manifest of exact expected rows, sums, needle counts and differences.
- Cargo workspace: `rowray-core`, `rowray-app` (binary `rowray`), `gen-fixtures` skeleton.
- Empty Rowray window with the "Drop a CSV file here" hint, minimum size 900×600.
- Quality gates: rustfmt, clippy, tests (core smoke test, `egui_kittest` window test), cargo-deny
  license and advisory checks, `cargo about` third-party license list.
- CI on Windows and macOS for `main` and pull requests.
