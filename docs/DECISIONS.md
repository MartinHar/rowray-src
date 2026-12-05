# Decisions

Short entries, newest last.

## 001 · 2026-12-03 · Planning · QA-focused viewer and comparer
**Decision (Martin):** V1 views and compares; no editing. Files up to 1 GB are enough.

## 002 · 2026-12-03 · Planning · Command line last
**Decision (Martin):** Not a priority; build at the very end if possible (step 19).

## 003 · 2026-12-03 · Planning · Repositories and license
**Decision (Martin):** Separate code repo, releases in a public repo, as for Braceray. Freeware, not MIT.

## 004 · 2026-12-03 · Planning · Proposed defaults (Martin can change)
Rust + egui; no index cache (re-indexing 1 GB should be fast enough); number rules in `overview.md`, including leading-zero integers treated as text.

## 005 · 2026-12-03 · Step 01 · CI is manual, test locally
**Decision (Martin):** Test and build locally (`scripts/ci-local.sh`). CI on GitHub runs only by hand (`workflow_dispatch`), and only when really needed, e.g. a Windows-only check or a release. It does not run on push or pull requests. One baseline run was made at step 01.

## 006 · 2026-12-04 · Step 02 · Fixture generator without extra dependencies
**Decision (Claude, technical):** `gen-fixtures` uses its own SplitMix64 PRNG, a small hand-written argument parser and std temp folders in tests, instead of adding `fastrand`, `clap` or `tempfile` (not in the fixed stack). Benefits: bytes can't change because a dependency was updated, and the dependency list stays the agreed one. Sums are computed in integer minor units. Tests check them independently with `rust_decimal`.

## 007 · 2026-12-04 · Step 02 · Expected answers for compare edge cases
**Decision (Claude, proposed; Martin can change):** the compare manifest assumes that duplicate keys are paired in order of appearance, so an extra copy is reported as removed / added with `occurrence` 2 (architecture §6.4). Rows with an empty key are listed separately and are neither matched nor counted as unchanged. Changed cells are classified as `value`, `case_only`, `space_only`, `numeric_format` and `small_delta` (0.01), so step 11 can check each compare option.

## 008 · 2026-12-04 · Step 03 · Detection rules
**Decision (Claude, technical; Martin can change):**
- UTF-8 is checked on three 64 KiB samples (start, middle, end), not on every byte, so a 1 GB file opens in milliseconds. A stray invalid byte elsewhere is shown as `�` when its row is drawn.
- Not UTF-8 → UTF-16 if every other byte is NUL (no BOM needed); binary if over 1 % NUL or over 10 % control bytes in the first 64 KiB; otherwise Windows-1252. UTF-32 gets a clear "not supported" message.
- Delimiter: of `,` `;` tab `|`, the one whose first 100 records (quotes respected) most often have the same field count; ties go to more fields. A file that no candidate splits is one column, comma.
- Header: the first record has no number- or date-like cell. All-text files are guessed to have a header; the user can switch it off.
- Large-file warning above 1.1 GB (10⁹ bytes), not 1 GiB, so the ~1 GB reference file (1 073 741 917 B) opens without one.

## 009 · 2026-12-04 · Step 03 · Temporary UTF-8 copies use a lock file
**Decision (Claude, technical):** a converted copy is `<temp>/rowray/<id>.utf8.csv` plus `<id>.lock`, which the owning process keeps locked (`File::try_lock`, std) while the copy is open. At start, the app removes copies whose lock is free and that are older than 60 s (the owner ended without cleaning up). A copy in use by another running Rowray is never removed. No process-id check and no extra dependency (`tempfile` is not in the fixed stack). Files are created user-only (0600 / 0700 on Unix).

## 010 · 2026-12-04 · Step 03 · SIGBUS guard for files truncated while mapped
**Decision (Martin):** yes, add it now. Ported from Braceray (its DECISIONS 028) as `rowray-core::mmap::guard` (Unix only; `unsafe` stays inside the `mmap` module). Each mapping registers its range in 256 atomic slots (seqlock per slot). A process-wide `SIGBUS` handler maps zero pages over the rest of a registered range and marks it faulted, so the read is retried and sees zeros; other faults go to the previous handler or the default action. `CsvSource::check_changed` returns `Truncated` once the mapping faulted. New direct dependencies `libc` and `tracing` (Unix only for now). Windows needs nothing: a mapped file can't be truncated there.
**Also (Claude, security review):** converted copies refuse a temp folder that is a link, that others can write to, or that belongs to another user (relevant only on a shared `/tmp`; macOS and Windows temp folders are per-user).

## 011 · 2026-12-04 · Step 04 · Row index rules
**Decision (Claude, technical; Martin can change):**
- Records are split exactly as the `csv` crate reads them (its default settings), so later steps can use it as the oracle: a quote is special only at the start of a field, text after a closing quote stays in the field, and **empty lines are skipped** (they are not rows). A record's offset is its first byte, after any skipped line ends.
- Broken = a quote never closed (the record runs to the end of the file), or a field count different from the header's. Without a header the expected count is the most common one in the first 100 records (ties: the first seen), so one odd first row does not flag every other row. One flag per record; an open quote wins over the count.
- Line numbers are physical lines as a text editor counts them (`\n`, `\r\n` or a lone `\r`), 1-based. Only broken records store theirs, to keep the index at 8 bytes per row.
- One thread, no parallel chunking: 1 GB takes 0.8–3.2 s against the 10 s target (architecture §3 allows parallel only if the target is missed). For the first screen, `RowIndex::build_prefix` indexes the first N records in microseconds while the full index runs on a worker.
- A quote or line break as the delimiter is refused with a clear message.

## 012 · 2026-12-04 · Step 05 · App shell choices
**Decision (Claude, technical; Martin can change):**
- One worker thread per open file runs open → first 1000 rows → full index. The UI polls a channel every frame and redraws every 100 ms while a job runs. Closing or reloading cancels the job; the mapping and any converted copy are freed when the worker lets go (tests check both).
- The Open dialog is rfd's async dialog, created on the UI thread and awaited on a worker with a 15-line `block_on` (std only, no `pollster`).
- Changes on disk are checked every 2 s and when the window gets focus back. The `stat` runs on a short-lived thread, so a slow network drive never stalls a frame.
- A file is added to Recent only once it opened (a typo on the command line doesn't fill the list). A missing recent file shows "not found" with "Remove from Recent".
- Settings: Braceray's tolerant loader (each bad field falls back alone) and background write-then-rename. Folder: `~/Library/Application Support/io.github.martinhar.rowray` (macOS), `%APPDATA%\martinhar\rowray\config` (Windows).
- Theme: a small palette (light/dark) checked for text contrast in a test. egui's default fonts for now; no symbol glyphs that the fonts may lack.

## 013 · 2026-12-04 · Step 05 · macOS Open With (unsafe outside mmap)
**Decision (Martin left the timing to Claude → now):** Finder's "Open With" and double-click arrive as an "open documents" Apple Event, which winit doesn't forward. `open_requests.rs` installs a handler for it (ported unchanged from Braceray, its ADR 030). This is the app's only `unsafe` code: Objective-C class definition and message sends, each with a `// SAFETY:` comment. New macOS-only dependencies `objc2` and `objc2-foundation` (MIT/Apache/Zlib). Checked end to end with a temporary ad-hoc-signed `.app`: a file passed at launch and a file sent to the running app both opened. The real bundle needs `CFBundleDocumentTypes` for `public.comma-separated-values-text` (and `.tsv`/`.txt`) in its `Info.plist`: step 15 packaging.

## 014 · 2026-12-04 · Step 06 · Grid view
**Decision (Claude, technical; Martin can change):**
- A hand-painted grid (Braceray's table pattern), not `egui_extras` tables or a `ScrollArea`: those keep the scroll position in `f32` points, and 5 111 750 rows × 22 pt ≈ 112 M pt is past what `f32` holds exactly. The position is kept in rows (`f64`) with the grid's own scrollbars. One widget for the whole body (the cell is found from the pointer) instead of one per cell.
- Only the rows on screen are parsed, every frame, straight from the mapping (≈ 10 µs per screen); no row cache. Only the columns on screen are drawn. A row over 256 KB is parsed up to that length; cells past it say so ("row too long to show here") rather than look empty.
- Values are drawn as stored: no trimming, no number or date formatting. A grid row is one line, so line breaks show as `↵`, tabs as `→`, and other control characters and invalid UTF-8 bytes as `□` (the monospace font has these; it has no U+FFFD or warning sign, which a test checks). The detail pane shows the exact value with line breaks, and lists spaces at the ends, line breaks, length and invalid bytes.
- Rows with more fields than the header get extra columns ("extra 1"…) so no field is hidden; a missing field (too few fields) is drawn as a dimmed box, not as an empty value. Broken rows have a tinted background, a bar and a coloured number in the row-number column, a tooltip with line and problem, and "Next broken row".
- The grid shows at most 16 384 columns (security review: one broken row with millions of delimiters would otherwise allocate a name and layout entry per field). Columns past that are counted and named in the strip ("N more columns not shown"), never dropped silently.
- Column widths are fitted once to the header and the first rows shown (at most 420 pt; drag to widen). Auto-fit measures the rows on screen. Layout, frozen columns and scroll position are per open file and reset when it is opened again with other settings; they aren't saved across restarts yet.
- The grid takes the keyboard whenever no text field has it and no menu is open (no focus juggling).
- Frame time is measured with a debug overlay (Cmd/Ctrl+Shift+D, from Braceray) and an ignored test that scrolls the 1 GB file in the test harness.

## 015 · 2026-12-04 · Step 07 · Number rules in detail, selection and totals
**Decision (Claude, technical; Martin can change):**
- **Number parser** (`rowray-core::number`, the only one; sort, filter and compare will use it). Spaces and tabs around a value are ignored; a cell of only spaces is text (skipped, so it shows up in the list). Signs `-`, `+` and `−` (U+2212). Currency symbols are read as the ISO code they most often mean (`$` = USD, `€` = EUR, `£` = GBP, `֏` = AMD…), so `$5` and `5 USD` are one currency; three-letter codes are accepted only from a built-in list of ~75 ISO codes (`100 PCS` stays text). A code or symbol may stand before or after the number, with or without a space. `(50)`, `$(50)`, `(50) USD` are -50. A percent with a currency is text. Grouping must be regular (`1,23` is text) and is not allowed with an exponent. The leading-zero rule applies to the whole part (`007`, `00.5` → text; `0.5` → number). Cells over 128 bytes, and values past `rust_decimal` (28 decimals, 96-bit mantissa), are text.
- **Column number format**: detected from the first 200 rows; comma decimal wins when more cells read as numbers only that way than only the dot way (integers don't vote). Changed per column in the header menu; not saved across restarts yet.
- **Totals** appear from two selected cells on (as in spreadsheets). Count = non-empty cells; empty cells are counted in the tooltip; fields that broken rows lack are counted as "missing" (never silently dropped). The first 1000 skipped cells are listed with a jump to each. If the exact sum would need more than 28–29 digits (or `Decimal` would round), no sum is shown ("too large to add exactly"). Average = sum ÷ numeric count, rounded to 10 decimals. Mixed-currency warning only for two different currency codes (plain numbers don't count). Values show grouped with thin spaces; a click copies the plain value (`1234.50`).
- **Overlaps**: the selection is cut into row segments, each with its set of fields, so every cell counts once (checked against a naive set implementation with proptest).
- **Speed**: fields are read with a streaming `csv-core` reader into a 256-byte buffer (no allocation; stops after the last selected field; a longer field is text). A selection covering ≤ 256 KiB of rows is added on the UI thread; larger ones on a worker thread using `rayon` over 32 768-row chunks, with progress and cancel per chunk. A new selection cancels the running job. 1 GB file, one full column: 0.14–0.19 s; all 20 columns (102 M cells): 1.0 s.
- **Selection** is kept in visible column positions and cleared when columns are moved, hidden or shown. Click / drag / Shift-click / Cmd-Ctrl-click on cells; click a header for the column (dragging a header still moves it); click a row number for the row; Cmd/Ctrl+A all; Shift+arrows stretch; Esc back to one cell.

## 016 · 2026-12-04 · Step 08 · Search
**Decision (Claude, technical; Martin can change):**
- **What a result is**: a matching cell. A cell with the text twice counts once (as in the fixture manifests); the count is always exact. The header row is never searched.
- **Matching**: one `regex::bytes` pattern per query, tested on each cell as stored (quotes removed). Plain text is escaped. "Match case" off = Unicode simple case folding (`É` finds `é`). "Whole word" = no letter, digit or `_` (Unicode) right before or after the match; with a regex it applies to the whole pattern. In a regex `^` and `$` are the cell's start and end (`(?m)` for lines inside a cell). An invalid regex gives one line: "This regular expression isn't valid: unclosed group."
- **Fast path**: plain text without `"` is first looked for in each row's raw bytes. A row with no hit and no quote character can't have a matching cell and is skipped unparsed. A row with a quote is always parsed (`"ab"cd` reads as `abcd`, which the raw text doesn't show). Regex: every row parsed. Checked against a slow reference (`csv` crate + naive matching) with proptest.
- **Work**: `rayon` over 4096-row units, in batches of 4 units per thread; each batch is handed over in file order when done, so the count, the list and the highlights grow while it runs. Cancel between units; Stop keeps what was found and says the search is incomplete. 1 GB file: plain text 0.17–0.36 s, regex 0.65–1.5 s; the worst case (`0`, 30 M matching cells) 2.0 s.
- **Kept matches**: the first 1 000 000 matching cells (16 MB) are kept for next / previous, the list and the highlights; the rest are counted, and the bar says so.
- **Moves**: a new search goes to the first match at or after the cursor; next / previous go from the cursor if it moved, else from the current match, in row then column-number order; they wrap with a note. A match in a hidden column moves to its row and says which hidden column holds it.
- **Starting**: Enter (no search while typing: a 1 GB search per key would waste work); changing an option re-runs an existing search. A search asked for while rows are still being counted starts by itself when counting ends.
- **Highlights**: whole cells (matching cells tinted, the current one stronger and outlined). The results list shows the text around the first match in the cell, the match marked.
- **History** (Martin, 2026-12-05: "keep only while open"): the last 20 searches (each ≤ 500 characters), with "Clear history", are kept in memory while Rowray runs and never written to disk, because a search may be a value from a file (an ID, a name). A history saved in `settings.json` by the first step-08 build is removed from the file on the next start.

## 017 · 2026-12-05 · Step 09 · Sort and filter
**Decision (Claude, technical; Martin can change):**
- **A view, never a reordered file**: a filter and a sort give a `RowView`, a `Vec<u32>` of data rows in display order (architecture §4; 20 MB for 5 M rows). Built on a worker (`rayon`, 16 384-row units, progress and cancel per unit; the final merge sort can't stop half-way, ≈ 0.3 s on 1 GB). The grid, the selection, totals and search all work on positions in the view; only reading a row and showing its number map a position to the file's row. Past 4 294 967 295 rows sort and filter refuse with a clear message.
- **Row numbers stay the file's**: the row-number column, the strip, the detail pane, the results and skipped lists show the file's row number, so a row is the same row whatever the order. Go to row takes a file row number and says so when the filter hides that row (finding it in a sorted view is a scan, ≈ 2–5 ms).
- **Filter**: conditions contains, doesn't contain, equals, doesn't equal, matches regex, is empty, isn't empty, number ≥, number ≤, number between (both ends included; the two values in any order); all (AND) or any (OR); one Match case for the text conditions (off = Unicode simple case folding, as in search). Numbers are read with the one number parser in the column's format (chosen, or detected from the first rows), also the values typed. Every condition is tested on every row (no short cut), so the counts don't depend on the order. Cells that aren't numbers in a number condition, and fields broken rows lack, fail the condition (a missing field passes only "is empty") and are counted under the strip. A filter is applied with Apply or Enter, not while typing (a 1 GB pass per key would waste work); sort applies at once from the header menu.
- **Sort**: one or more columns from the header menu (Sort ascending / descending replaces the sort; "Then by" adds a key; the header shows ↑ / ↓ and the key's place). Each key compares as Auto, Text, Number or Date (ISO). Auto looks at the first 200 rows shown: dates if ≥ 80 % of the non-empty cells are ISO dates, else numbers if ≥ 80 % are numbers, else text. Numbers are exact decimals (`10.5` = `10.50`, so they keep file order); dates and times are moved to UTC by their offset (a time without one is taken as written; a date alone is its midnight). Within a number or date column, cells that aren't one come after those that are, sorted as text; empty cells and missing fields always come last, in both directions; both are counted under the strip. Text compares ASCII letters without case first (`apple` < `Banana`), then byte for byte (`B` < `b`); other characters by code point (no locale collation). The sort is stable (`par_sort_by`, a merge sort): equal keys keep file order.
- **Keys** are read once per row: a decimal, a date (`i64` seconds + nanoseconds) or text copied into per-chunk arenas (`Record` copies fields, so they can't point into the mapping). Memory for a sort: 24 bytes per row per key plus the text of text keys (≈ 120 MB + the column's text for 5 M rows), freed when the sort ends.
- **What follows the view**: totals add the selected positions' cells (a large selection still goes to a worker; its size is estimated as rows × the average row length, since the rows are scattered); search searches the rows shown in view order and runs again by itself when the view changes; the selection, the cursor and the scroll position reset to the top.
- **Not kept**: filter and sort are per open file and not saved across restarts (like the column layout).
- The fonts: the proportional font has no arrows (`↑ ↓`), so header arrows are drawn in the monospace font and the strip says "largest first", "A to Z", "oldest first"; a test checks the glyphs.

## 018 · 2026-12-05 · Design · Split Desk redesign
**Decision (Martin, product):**
- Of five design directions (`docs/design/rowray-design-versions.html`), Martin chose **4. Split Desk**: document tabs with a Home tab, a compare-first Home screen (File A / File B slots, saved comparisons), a file toolbar with a Data / Health / Group / Rules switch, a columns panel on the left, overrides in the status bar, and compare results as one table with old → new values, a proportion bar and a difference ruler.
- **When**: a new step **09b** right after Martin's hand tests of 08 and 09, before step 10. Steps 10–18 are built straight in this style.
- **Headings**: the built-in sans, bold and larger. No serif font is bundled (no license or size cost).
- **Included in 09b**: columns panel, Show spaces toggle, column type badges, overrides moved to the status bar (theme moves to Settings).
- **Not shown before it exists**: Health, Group, Rules, File B, saved comparisons, Copy / Export and "Compare with…" appear in the steps that build them; no disabled placeholders.

**Decision (Claude, technical; Martin can change):**
- **Column layout saved per file**: order, widths, hidden and pinned columns are kept in `settings.json` for the 50 most recently used files, by path, with the column count and an xxh3 hash of the header row. No header names are stored, so the settings file holds nothing from inside a file. If the hash or the count no longer matches, the default layout is used.
- **Column kinds** (type badges) are read from the first 200 rows: a kind wins when at least 80 % of the filled cells have it; codes (`TX-1`, `007`) mixed with plain numbers stay ID. Display only: sort and filter keep their own "Auto" reading.

**Notes from building it (Claude, 2026-12-05):**
- ~~egui's built-in font has a single weight, so headings are larger, not bold.~~ Superseded below (system fonts).
- The settings button reads **Settings**: the built-in fonts have no ⚙ glyph.
- ~~Filter, Sort, Show spaces and Columns sit at the right of the strip.~~ Superseded below (1:1 pass).

**1:1 pass with the mockup (Martin 2026-12-05: "make it look exactly like the mockup; the filter controls are too spread out"):**
- **Fonts**: Rowray reads the **system's own UI font at start** — San Francisco (`/System/Library/Fonts/SFNS.ttf`, variable: text optical size, weight 600 for bold) on macOS, Segoe UI (+ Semibold) on Windows, with SF Mono / Consolas for monospace. Nothing is bundled or redistributed, so no font license applies; the fonts are read in `main` before the window opens. egui's built-in fonts stay behind them as fallbacks, and the tests always use only the built-in ones (the same layout on every machine). Headings and header names are real bold now.
- **Number cells are monospace and right-aligned**: San Francisco's digits differ in width, so decimals wouldn't line up; equal-width slots left visible gaps around `1`. Cells with marks (`↵ → □ ·`) are monospace too (the UI font lacks those glyphs).
- **Toolbar** as in the mockup: Data, one search field (icon, text, count `1 / 52`, ↑ ↓, results list, Aa / ab / .*, history, clear), the column choice, Filter n, Sort n; at the right Go to row, Show spaces, Cell details (Copy, Export, Compare join later). The columns panel is shown or hidden from Settings only. Screen readers (and tests) still get the full names ("Match case", "1 of 52 matching cells").
- **Strip** = the mockup's filter strip: conditions as chips `[column | test | value ×]`, + Add condition, all / any (from two conditions), Aa, Apply while edited, the summary, Clear at the right. It shows only when it has something to say (filter, sort, broken rows, frozen / hidden columns). "Row N of M" moved to the status bar.
- **Status bar**: `5 111 750 rows`, the cursor's row, columns and size, borderless Encoding / Delimiter / Header chips, totals at the right in the mockup's order (Sum, Count, Numeric, Average, Min, Max, Skipped), laid out right to left in one pass.
- **Icons** are drawn (search, filter, sort, file, close, chevrons, list, clock): the fonts have none.
- Tabs carry the accessibility role *Tab* (selected state), which also keeps tests from mixing a tab up with a Recent entry of the same name.

## 019 · 2026-12-05 · Step 10 · Copy and export
**Decision (Claude, technical and product details; Martin can change):**
- **Keys**: Cmd/Ctrl+C copies the selection as TSV without headers, as spreadsheets do; one cell copies its plain value (no quotes), so it pastes into any text field as stored. Cmd/Ctrl+Shift+C copies a Markdown table with the column names (Jira, GitHub, Confluence), as in the mockup's command list. Nothing selected: the cursor's cell.
- **Dialog** "Copy and export" (mockup): toolbar buttons Copy and Export open it on their tab. Copy selection: TSV · for Excel, CSV, JSON, Markdown · for Jira, With headers (on by default), a preview of the first 4 rows. Export rows: the rows shown in their order, every column (file order, each row's fields as they are) or the columns shown in their order, formula protection. "Mask sensitive columns" comes with step 18, "Compare report" with step 13.
- **A selection that isn't a rectangle** (Cmd/Ctrl-click) is copied as one table: the rows with a selected cell × the columns with a selected cell, in display order; the cells in between that aren't selected are empty (JSON: left out of the object; `null` in an array). Rows and columns are those of the view (sort, filter, hidden and moved columns).
- **Formats**: TSV and CSV quote a value holding the separator, a quote or a line break (`"` doubled), which Excel and RFC 4180 read back. Lines end with `\n` on the clipboard. JSON with headers is an array of objects (an empty name becomes `column N`, a repeated one `name (2)`), without headers an array of arrays; every value is a string, exactly as stored. Markdown escapes `|` and writes line breaks as `<br>`; without headers its header row is empty. Bytes that aren't UTF-8 become `�` and are counted in the note; fields broken rows lack are empty (JSON `null`) and counted.
- **Size guard**: up to 50 MB of text. A selection estimated over 100 MB is refused at once; otherwise the copy stops when it passes 50 MB, and the note says to export instead. Copies of ≤ 256 KiB of rows run at once; larger ones on a worker with progress and Stop (as totals).
- **Export**: a new comma-separated UTF-8 file with the source's line ending, and a BOM only if the source had one. Values are written as stored with the least quoting; a line of one empty field is written `""` (an empty line would be skipped by readers). The 1 GB file exports in about 3 s, byte-identical in size. A field a broken row lacks (chosen columns) is written empty and counted.
- **Never over an open file**: the target is compared with every open file (same device and inode on Unix, else the resolved path), so a link or another spelling is caught. The export is written to a new hidden temporary file next to the target (`create_new`, never following a link), synced, and renamed over the target only when complete; a stopped or failed export leaves nothing behind.
- **Formula protection** (off by default): `'` before a value whose first character is `=`, `+`, `-` or `@` (also after spaces), tab or carriage return, unless it is a plain number (`-5`, `+1.5`, `-2e3`). The header row is protected too (a spreadsheet reads it as cells). Changed values are counted in the note.
- **Notes**: a line at the bottom of the grid says what happened ("Copied 26 rows × 3 columns as TSV", "Exported 231 503 rows to out.csv · 12 values got ' in front"); it hides after 5 s, errors stay until closed. While a job runs it shows progress and Stop.

## 020 · 2026-12-05 · Step 11 · Compare engine
**Decision (Claude, technical and product details; Martin can change):**
- **Columns** are paired by header name by default, whatever their order (the "ignore column order" option of the overview); a name used twice pairs in order of appearance; renames (A name → B name) are paired first. Pairing by position is the other choice. Columns in one file only, and renames that match nothing, are listed, never dropped silently. Files without a header use `Column 1`, `Column 2`…
- **Matching**: each file's normalised key (trim, ignore case; never read as a number, so `007` ≠ `7`) is hashed with xxh3 into a `(hash, row)` table sorted in parallel; the two tables are merged in 1024 parallel hash ranges. Every hit is checked on the real key bytes, so a hash collision only costs time (tests force total collisions). Duplicates are paired in order of appearance; the rest of a duplicate group is added or removed. Rows whose key cells are all empty are listed per file and not matched.
- **Cells**: trim → ignore case → numbers by value (number format of each column detected per file, currencies must match, `007` stays text) → tolerance, absolute or percent of A's value. A field a broken row lacks differs from any value, even an empty one; broken rows are counted per file. Ignored columns are not compared.
- **Result**: row pairs, status and a changed-column bitmask (64 columns per word), changes per column, duplicates (first row, count), empty-key rows: about 16 bytes per result row, cell text is read from the files when shown. Rows are in A's order, an added row right after the matched row before it in B.
- **Measuring "peak memory excluding mappings"**: a counting global allocator (`peak_alloc`, MIT, dev-only, so no `unsafe` in our code) in the compare test binary. The 1 GB pair: 1.3–2.2 s, peak heap 307 MB, result 77 MB.


## 021 · 2026-12-05 · Step 12 · Compare view
**Decision (Claude, layout per the Split Desk mockup, DECISIONS 018; Martin can change):**
- **One table, not two grids side by side** (the step file's wording): the mockup shows one table with Row A, Row B, Status and the compared columns; a changed cell shows the old value struck through, then the new one. Added and removed rows are tinted and say so in the Status column ("+ Added", "− Removed", "~ Changed", "= Same"), so colour is never the only signal. A difference ruler beside the scrollbar shows where the differences are (click to jump). The tooltip on a cell shows the full A and B values.
- **Compare tabs** sit next to file tabs and are named `a.csv vs b.csv` (the built-in fonts have no `⇄` in the proportional face). Each compare opens its own copy of the two files, so closing a file tab never breaks a comparison.
- **Started from** Home's second slot "Compare two files", "Compare with…" in a file's toolbar, or dropping two files on Home. Home's heading is now "Open one file to read it. Open two to compare."
- **Key suggestion** (`suggest_key`): a column of A filled and distinct in at least 95 % of the first 1 000 rows; names `id`, then `…id`, then key / ref / code / number / no, then the leftmost. 95 %, not 100 %, so a file with a few duplicate IDs still gets its ID column suggested and the duplicates are reported. The key is checked (duplicates and empty keys of both files) on a worker as soon as it changes, and shown under "Before you start" before anything runs.
- **The Compare button is in a footer that stays visible** whatever the setup's height.
- **Filters stay fast with millions of rows**: the list of difference rows is made on the worker with the comparison. "Differences", each status and "Changed in" filter that list; "All rows" shows every row as is; "Same" is every row not in it, found by binary search (no list made). On the 1 GB pair every filter change takes under 3 ms.
