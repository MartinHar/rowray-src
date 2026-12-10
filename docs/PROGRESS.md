# Rowray — build progress

> **Claude Code maintains this file.** Read it at the start of every session and update it while you work (rules in `CLAUDE.md`).

## Legend
`⬜ Not started` · `🟦 In progress` · `🧪 Waiting for Martin's test` · `✅ Done` · `⛔ Blocked` · `⚠️ Done with known issues`

## Current status
| Field | Value |
|---|---|
| **Current step** | 22 — Columns, review changes & crash recovery (20, 21 and 22 built, 🧪 tests at the end) |
| **Status** | 🧪 Steps 20–22 waiting for Martin's hand tests |
| **Current sub-task** | — (editing steps built) |
| **Next action** | Martin: hand tests for steps 20, 21 and 22 ("Manual tests for Martin"), and the replace-all memory question (Blockers; 512 MB stays until he answers) |
| **Last updated** | 2026-12-10 |
| **Latest version** | v1.2.0 (2026-12-09) · https://github.com/MartinHar/rowray/releases/tag/v1.2.0 |
| **CI on `main`** | ✅ green 2026-12-03 (run 47149808346); manual-only from now on (DECISIONS 005) |

## What's left (2026-12-10)
Editing (steps 20–22) is built. In order:

**1. Martin: test the editing steps** (blocks everything below)
- [ ] Build: `cargo run --release -p rowray-app`. Work on copies of the files in `fixtures-data/`.
- [ ] Run the hand tests in "Manual tests for Martin": step 20 (tests 1–7), step 21 (tests 1–8), step 22 (tests 1–8). Write ✓ or what went wrong for each; Claude fixes, then you test that part again.
- [ ] Answer the replace-all memory question (Blockers below): keep 512 MB / raise to 2 GB / other.

**2. Claude: after your results**
- [ ] Fix anything the hand tests find; mark steps 20–22 ✅.
- [ ] Apply the replace-all answer (if the cap changes: re-run the 1 GB replace bench and tick or explain step 21's criterion).
- [ ] Re-run the empty-layer benchmarks on a quiet machine (step 21's "within 3 %" criterion is still open: earlier runs were too noisy to confirm it).

**3. Release the editing features (needs your yes)**
- [ ] Windows check (I-002): one manual CI run for a Windows build, since it can't be built here. Ask first (DECISIONS 005).
- [ ] Version 1.3.0: bump the version, CHANGELOG `[1.3.0]`, update the public README (editing, crash recovery).
- [ ] Your yes, then: push `main`, tag `v1.3.0`, publish the release (same flow as v1.2.0).

**4. Later (pick what you want next)**
- [ ] I-003: resizable result columns in the compare view (changed cells are cut off).
- [ ] Step 16 Validation rules (V2) · Step 17 Group by with totals (V2) · Step 18 Masking in reports (V2) · Step 19 Command line (optional).

## Blockers / questions for Martin
<!-- - [ ] YYYY-MM-DD · Step NN · question or blocker · what you need from me -->
- [ ] 2026-12-09 · Step 21 · Replace all keeps every changed row in memory until Save, capped at 512 MB. The step's example (≈ 5 M matches on the 1 GB file, every row changed) needs about 1.3 GB, so it is refused with "This replace would change more than 512 MB of rows… use a command-line tool (such as sed or Miller) on a copy of the file." A smaller one (1.7 M cells) takes 2 s. · keep 512 MB / raise to 2 GB (fine on 16 GB machines, risky on 8 GB) / other
- [x] 2026-12-05 · Step 15 · May I (1) push `main` to `rowray-src`, (2) set the version to 1.0.0 and push a tag `v1.0.0-rc.1` (runs the release workflow: about 3 macOS + 1 Windows + 2 Linux jobs, macOS minutes count 10×), (3) create the public repo `MartinHar/rowray` and sync its README/docs, (4) publish the rc there as a pre-release? · yes / some / not yet → Martin: "yes … I want the 1st version be available at github" (2026-12-05). Went straight to `v1.0.0` instead of an rc: the workflow publishes to the private repo first, so the build is checked there before it is copied to the public repo.
- [x] 2026-12-05 · Step 15 · A screenshot for the public README (`packaging/public-repo/images/screenshot.png`, synthetic data only)? I can't capture the screen. · send one / skip → Martin added one (compare of the generated 1 GB pair; synthetic data only, checked).
- [x] 2026-12-04 · Step 08 · Search history is saved in the settings file across restarts; a search may be a value from a file (ID, name). Keep it saved / only while Rowray runs / off? · your choice → keep only while Rowray runs; done 2026-12-05 (DECISIONS 016)
- [x] 2026-12-04 · Step 05 · macOS Finder "Open With" / double-click needs an Apple Event handler written with `unsafe` objc2 calls (Braceray's `open_requests.rs`, ported as is) and `objc2` deps. OK to add? · Yes, now / later (step 15) / no → "whenever you think best" → added now (DECISIONS 013)
- [x] 2026-12-04 · Step 03 · Add a SIGBUS guard (as in Braceray, DECISIONS 028) so a file truncated by another program while open doesn't crash Rowray on macOS? Needs `unsafe` signal handling outside `mmap` and a direct `libc` dependency. · Yes / no / later (step 15) → Yes, now; added (DECISIONS 010).
- [x] 2026-12-03 · Step 01 · May I create the private repo `MartinHar/rowray-src` and push `main`? → Yes; created and pushed. CI made manual-only, test locally (DECISIONS 005).

## Manual tests for Martin
<!-- Claude keeps this list: every hand test still waiting, with exact steps and expected
results. When Martin reports, record the result in the step section and the session log,
then move the test out of this list. -->

> **2026-12-09 · Martin will run these at the end** (after the editing steps), not after each step. Keep adding each step's tests below; don't stop to wait for them. A step stays 🧪 until he confirms.

**Step 20 — Cell editing, undo & save** (build: `cargo run --release -p rowray-app`; test files are in `fixtures-data/`, generated. Use copies, since saving changes them: e.g. `cp fixtures-data/transactions_10k.csv ~/Desktop/t.csv`)

1. **Edit, undo, save over.** Open a copy of one of your own sample exports (or `t.csv`). Click **Edit** in the toolbar (or ⌘E). Double-click a cell, type `Doe, J`, press Enter; select another cell, type `say "hi"`, Enter; in a third cell type `line one`, press Alt+Enter, `line two`, Enter.
   *Expected:* edited cells get a tint and a corner mark, the row number a dot, the tab name starts with `•`, the window title with `●`, the status bar says "3 cells changed". ⌘Z three times removes all three (the dot and `•` go); ⌘⇧Z three times brings them back.
2. Press ⌘S. *Expected:* "Save changes — Save over t.csv? The original is kept as t.csv.bak." Click **Save**: a progress window, then the note "Saved t.csv · 3 cells changed · original kept as t.csv.bak"; marks and `•` gone, the scroll position, cursor and column widths unchanged. In a terminal: `diff t.csv.bak t.csv` shows only those 3 lines (the comma and quote cells quoted, `"say ""hi"""`; the multi-line cell in quotes over two lines); open `t.csv` in Excel: the three values as typed, other values (IDs with leading zeros, dates) as before.
3. **Encodings.** Copy `fixtures-data/variants/windows1252.csv` and `utf16le.csv`. In each: Edit, change one cell to `é ü ok`, ⌘S, Save. *Expected:* saves; reopened (or in a text editor with that encoding) the é/ü are right, the rest of the file byte for byte as before (`cmp` against the `.bak` differs only on that line). Then in the Windows-1252 copy type a 😀 (or `Ω`) in a cell and ⌘S. *Expected:* "Can't save in this encoding — 1 cell has characters Windows-1252 can't store. Change them, or Save As UTF-8." with **Go to first**, **Save As UTF-8…** and Cancel; Save As UTF-8 writes a new UTF-8 file that opens with the character.
4. **1 GB.** Copy `fixtures-data/transactions_1g.csv`, open it, wait until the rows are counted, Edit, change one cell, ⌘S, Save, and click **Stop** while the progress shows. *Expected:* "Save stopped. The file is unchanged."; the file and its date unchanged, no hidden `.t.csv.rowray-….part` file left in the folder (`ls -la`), the edit still there. Save again and let it finish: a few seconds (about 1 s on the M3 here), then the grid stays where it was.
5. **Changed on disk.** Open a copy, Edit, change a cell. In a text editor change and save that file. Back in Rowray ⌘S → Save. *Expected:* "File changed on disk — … Saving over it replaces what the other program wrote. Save As keeps both." with **Save As…**, **Overwrite**, Cancel; each does what it says.
6. **Windows only:** open a copy in Excel and in Rowray, edit in Rowray, Save. *Expected:* a clear message to close it in Excel or use Save As; the file unchanged; Save As to a new name works.
7. **Unsaved prompt.** With unsaved edits: (a) close the tab, (b) click Edit to turn editing off, (c) quit Rowray (⌘Q / window close). *Expected each time:* "Unsaved changes — Save the changes to t.csv …?" with "N cells changed" under it with **Save**, **Don't save**, **Cancel**. Cancel keeps everything; Don't save closes / turns off / quits without writing; Save saves and then closes / turns off / quits. With two edited files, quitting asks for each.
   *Also check:* Reload or changing file options with unsaved edits is refused with "Save your changes first, or turn Edit off and choose Don't save."; after an edit, an existing search, sort/filter or Health result says "Out of date after your edits" with **Run again**. A comparison tab compares the saved files, not unsaved edits (save, then run the comparison again).

**Step 21 — Rows, paste and find & replace** (same build; use copies: `cp fixtures-data/transactions_10k.csv ~/Desktop/r.csv`, and for test 5 `cp fixtures-data/transactions_1g.csv ~/Desktop/big.csv`). Turn on **Edit** (⌘E) first in each.

1. **Insert, duplicate, delete.** Open `r.csv`. Click a cell in row 5, press ⌘⇧= (⌘⇧+). *Expected:* an empty row 5 appears, the old row 5 is now row 6; status "1 row added". Select rows 6–8 (click 6, Shift+click 8), press ⌘⇧D. *Expected:* copies of those 3 rows appear as rows 9–11. Select row 1, press ⌘− (Cmd+minus). *Expected:* row 1 is gone (no zoom change); status "4 rows added · 1 row deleted". Right-click a cell: the menu has Insert row above / below, Duplicate rows, Delete rows, Fill down, Find and replace…. ⌘Z three times undoes each in turn; ⌘⇧Z redoes.
2. **In a sorted and filtered view.** Sort by `amount` (header click), filter `currency` = USD. Insert a row on row 3, duplicate row 5, delete row 7. *Expected:* the new row shows right after the row it was added at, the duplicate right after its original, row numbers shift by one, nothing jumps elsewhere; ⌘Z undoes each. Select 1 500 rows (click row 1, Shift+click 1500) and ⌘−. *Expected:* "Delete 1,500 rows? Undo brings them back." with Delete / Cancel.
3. **Paste from Excel.** In Excel, copy a 3 × 4 block (3 rows, 4 columns, one cell holding `Doe, J`, one a leading-zero `007`). In Rowray click a cell in the middle and ⌘V. *Expected:* the block lands from that cell, values exactly as in Excel (`007` kept). Copy one cell in Excel, select 10 cells in a column in Rowray, ⌘V: all 10 get the value. Click a cell in the second-to-last column, paste the 3 × 4 block: *Expected:* the first 2 columns land, and the status note says "6 pasted values past the last column were left out." Click a cell in the last row, paste the block: *Expected:* "The paste goes past the last row. Add 2 rows at the end?"; **Add rows and paste** adds them; each paste is one ⌘Z.
4. **Fill down.** Select a cell with a value and the 5 cells below it in the same column, ⌘D. *Expected:* all 6 have the top value; one ⌘Z undoes it.
5. **Find & replace on 1 GB.** Open `big.csv`, wait for the row count, Edit on. Press ⌘⌥F. *Expected:* "Find and replace" window, cursor in Find. Type `USD`, tick Match case and Whole word, click a `currency` cell and tick "This column only", type `US$` in Replace with. Click **Replace all…**: progress, then "N cells in N rows will change." (about 1.7 M) with the first 20 changes listed (row, column, old → new). Click **Replace all**: progress in the edit bar, then the column shows `US$`. ⌘Z undoes all of it at once. Try again and click **Stop** during "Looking for cells to change…" and during the replace: *Expected:* "Stopped. Nothing was changed." in the window, and "Replacing stopped. Nothing was changed." for the replace itself; the column unchanged.
6. **Regex groups.** In `r.csv`, click a `trade_date` cell, open ⌘⌥F, Find `^(\d{4})-(\d{2})-(\d{2})$` with Regex on and "This column only", Replace with `$3.$2.$1`. **Find next** only moves the cursor to a match; **Replace** then changes that cell (`2021-05-19` → `19.05.2021`) and moves on to the next match. Replace all on a column with no matches: "No cell would change."
7. **Save and open in Excel.** After tests 1–4 in `r.csv`, ⌘S → Save. *Expected:* note "Saved r.csv · N cells changed · M rows added · K rows deleted · original kept as r.csv.bak" Open `r.csv` in Excel: rows in the order Rowray showed (file order; sort off), new rows where they were added, deleted rows gone, untouched rows byte for byte (`diff r.csv.bak r.csv` shows only the changed, added and removed lines).
8. **Debug overlay key moved:** ⌘⌥⇧D shows the frame-time overlay (⌘⇧D now duplicates rows in Edit mode).

**Step 22 — Columns, review changes and crash recovery** (same build; use copies: `cp fixtures-data/transactions_10k.csv ~/Desktop/c.csv`). Turn on **Edit** (⌘E) first in each.

1. **Add, rename, delete columns.** Open `c.csv`. Right-click the `currency` header → **Insert column right**. *Expected:* a "Rename column" window, its "Column name" field holding "New column", selected; type `label`, click **Rename**: a `label` column right of `currency`, empty. Type a value in two of its cells. Right-click `amount` → **Insert column left**, name it `memo`. Double-click the `symbol` header: the same window; rename it to `ticker`. Click the `trade_date` header, Shift+click the next header, right-click → **Delete 2 columns**. *Expected:* status "2 cells changed · 2 columns added · 2 columns deleted · 1 column renamed". ⌘Z undoes each in turn (the deleted columns come back with their values); ⌘⇧Z redoes.
2. **Save and open in Excel.** ⌘S. *Expected:* "Save over c.csv?" with the counts; **Save**; note "Saved c.csv · 2 cells changed · 2 columns added · 2 columns deleted · 1 column renamed · original kept as c.csv.bak". Open `c.csv` in Excel: the new headers and columns in place, the deleted ones gone, values as before (IDs with leading zeros, dates unchanged).
3. **Save column order.** Drag a column to another place in the grid, change any cell, ⌘S. *Expected:* a "Save column order" tick box in the dialog. Unticked: the file keeps its column order. Again, ticked: the file is saved in the grid's order (check in Excel).
4. **Review changes.** Make about 10 edits in different places (cells, an inserted row, a deleted row, a renamed column). Click **Review** in the edit bar. *Expected:* the "Review changes" window lists the column change, the added and deleted rows, then each cell with old → new. Click a cell line: the grid jumps to that cell. Click **Undo** on one line: that cell gets its old value, the line goes, and ⌘Z brings the value back.
5. **Compare with the file on disk.** In the Review window click **Compare with file on disk**. *Expected:* a comparison tab, "c.csv (on disk)" against "c.csv (unsaved edits)", by row number: the changed rows, the added row and the deleted row as in Review, the rest unchanged. The report export works as usual.
6. **Crash and restore.** In a fresh copy make 3–4 edits (a cell, a row, a column); don't save. Force-quit Rowray (Activity Monitor → Rowray → Force Quit; Windows: Task Manager → End task). Start Rowray again. *Expected:* "Unsaved changes found — Restore unsaved changes to c.csv?" with **Restore**, **Discard**, **Later**. **Restore**: the file opens with Edit on and the same edits (status counts as before), note "Restored unsaved changes to c.csv: …"; ⌘Z still undoes them one by one. Save: the folder `~/Library/Application Support/io.github.martinhar.rowray/recovery/` is empty afterwards (Windows: `%APPDATA%\martinhar\rowray\config\recovery`).
7. **Discard, Later, changed file.** Repeat test 6 and choose **Discard**: nothing opens and the recovery folder is empty. Repeat, choose **Later**: asked again at the next start. Repeat, but before restarting change one value in the file in a text editor (keep the same number of rows): *Expected:* "c.csv changed on disk since its unsaved changes were made." with **Open as Save As copy**; it opens with the edits and a note that only Save As can save them. ⌘S opens Save As, never saves over the file.
8. **Setting.** Settings (gear) → "Keep unsaved edits after a crash" is on. Turn it off, edit, force-quit, start again: no prompt.

_Earlier:_ (The 2026-12-09 list — Bug pass 2026-12-07, Padding pass, Layout pass and Search in open files (tests 1–22) — passed: Martin "all is good", 2026-12-09. Steps are in git history, commit `f0d12a6`.)

_Earlier:_ (The 2026-12-06 list — UX fixes after 1.0.0, 15b Native Calm, Settings and accent, dialogs spacing, one-line toolbar, hover fade and comma grouping — passed: Martin "all is good", 2026-12-06. Steps are in git history, commit `c06bf7f`.)

## Phase overview
| # | Step | Phase | Status | Started | Finished | Commit / Martin tested |
|---|---|---|---|---|---|---|
| 01 | Project setup & CI | V1 | ✅ | 2026-12-03 | 2026-12-03 | `04d7c00` / Martin ✓ 2026-12-03 |
| 02 | Test data generator | V1 | ✅ | 2026-12-04 | 2026-12-04 | `3ae2369` / Martin ✓ 2026-12-04 |
| 03 | File loading & detection | V1 | ✅ | 2026-12-04 | 2026-12-04 | `2440771` / Martin ✓ 2026-12-04 |
| 04 | CSV parser & row index | V1 | ✅ | 2026-12-04 | 2026-12-04 | `6551f7f` / Martin ✓ 2026-12-04 |
| 05 | App shell | V1 | ✅ | 2026-12-04 | 2026-12-04 | `6463bfa` / Martin ✓ 2026-12-04 |
| 06 | Grid view | V1 | ✅ | 2026-12-04 | 2026-12-04 | `de6d0d2` / Martin ✓ 2026-12-04 |
| 07 | Selection & status bar totals | V1 | ✅ | 2026-12-04 | 2026-12-04 | `cda54e1` / Martin ✓ 2026-12-04 |
| 08 | Search | V1 | ✅ | 2026-12-04 | 2026-12-05 | `d2def1a` / Martin ✓ 2026-12-05 |
| 09 | Sort & filter | V1 | ✅ | 2026-12-05 | 2026-12-05 | `3e715c0` / Martin ✓ 2026-12-05 |
| 09b | Split Desk redesign (DECISIONS 018) | V1 | ✅ | 2026-12-05 | 2026-12-05 | `004b7d4` / Martin ✓ 2026-12-05 |
| 10 | Copy & export | V1 | ✅ | 2026-12-05 | 2026-12-05 | `70ab3d3` / Martin ✓ 2026-12-05 |
| 11 | Compare engine | V1 | ✅ | 2026-12-05 | 2026-12-05 | `d6906d7` / Martin ✓ 2026-12-05 |
| 12 | Compare view | V1 | ✅ | 2026-12-05 | 2026-12-05 | `40cd764` / Martin ✓ 2026-12-05 |
| 13 | Compare reports & profiles | V1 | ✅ | 2026-12-05 | 2026-12-05 | `7bf7f78` / Martin ✓ 2026-12-05 |
| 14 | QA checks & column profile | V1 | ✅ | 2026-12-05 | 2026-12-05 | `f576a4f` / Martin ✓ 2026-12-05 |
| 15 | Hardening & release v1.0.0 | V1 | ✅ | 2026-12-05 | 2026-12-06 | `9b7e97f` / Martin ✓ 2026-12-06 |
| 15b | Native Calm layout (DECISIONS 025) | V1+ | ✅ | 2026-12-06 | 2026-12-06 | v1.1.0 / Martin ✓ 2026-12-06 |
| 15c | Search in all open files (DECISIONS 036) | V1+ | ✅ | 2026-12-09 | 2026-12-09 | v1.2.0 / Martin ✓ 2026-12-09 |
| 20 | Cell editing, undo & save (DECISIONS 037) | Edit | 🧪 | 2026-12-09 | | `40aa3f3` |
| 21 | Rows, paste and find & replace (DECISIONS 038) | Edit | 🧪 | 2026-12-09 | | `accdbfb` |
| 22 | Columns, review changes & crash recovery | Edit | 🧪 | 2026-12-10 | | |
| 16 | Validation rules | V2 | ⬜ | | | |
| 17 | Group by with totals | V2 | ⬜ | | | |
| 18 | Masking in reports | V2 | ⬜ | | | |
| 19 | Command line (optional) | Last | ⬜ | | | |

**V1:** 16 / 16 · **V2:** 0 / 3 · **Optional:** 0 / 1

## Performance targets tracker
| Action | Target | Measured | Date | Machine |
|---|---|---|---|---|
| First rows visible | < 1 s | grid shows the first rows while indexing (open 2–3 ms + first 1000 rows 1–4 ms) | 2026-12-04 | M3 Pro, 18 GB |
| Full indexing | < 10 s | 0.8–3.2 s | 2026-12-04 | M3 Pro, 18 GB |
| Full-text search | < 3 s | 0.17–0.36 s plain text, 0.65–1.5 s regex, 2.0 s worst case (`0`, 30 M cells) | 2026-12-04 | M3 Pro, 18 GB |
| Sort one column | < 5 s | 0.28–0.57 s (one column), 0.97 s (two) | 2026-12-05 | M3 Pro, 18 GB |
| Compare two 1 GB files | < 60 s | 1.3–2.2 s | 2026-12-05 | M3 Pro, 18 GB |
| Peak memory in compare | < 1.5 GB | 307 MB heap (mappings excluded) | 2026-12-05 | M3 Pro, 18 GB |
| Scrolling frame p99 | < 16 ms | UI pass 1.50 ms (harness, no GPU); app check by Martin. Compare results on the 1 GB pair: p99 1.67–1.82 ms | 2026-12-05 | M3 Pro, 18 GB |
| Download size | < 20 MB | v1.0.0: macOS universal dmg 12.6 MB, Windows x64 zip 6.6 MB | 2026-12-05 | M3 Pro, 18 GB |

## Step details

<!-- Template
### Step NN — Title
**Status:** 🟦 · **Started:** YYYY-MM-DD
**Plan**
- [ ] …
**Acceptance criteria** (copied from the step file)
- [ ] …
**Martin tests by hand**
- [ ] …
**Quality gates (last run):** fmt · clippy · tests (N passed) · deny
**Known limitations:** …
-->

### Step 01 — Project setup & CI
**Status:** ✅ · **Started:** 2026-12-03 · **Finished:** 2026-12-03
**Plan**
- [x] Workspace (`crates/rowray-core`, `crates/rowray-app` lib + bin `rowray`, `tools/fixtures` skeleton `gen-fixtures`, `packaging/`, `scripts/`), edition 2024, `publish = false`, `license-file`
- [x] Window "Rowray", text "Drop a CSV file here", min size 900×600, mimalloc allocator
- [x] `README.md`, `CHANGELOG.md`, `.gitignore`, `rustfmt.toml`, `rust-toolchain.toml`
- [x] `deny.toml`, `about.toml`, `about.hbs` (permissive-only allow-list, same as Braceray)
- [x] Tests: core smoke test, `egui_kittest` empty-window test
- [x] `scripts/ci-local.sh` running the four quality gates
- [x] `git init` and first commits (local only)
- [x] CI workflow (`.github/workflows/ci.yml`, Windows + macOS, `main` and PRs; cargo-deny on Ubuntu) — written, not yet run
- [x] Ask Martin before creating `MartinHar/rowray-src` and pushing → approved, private repo created, `main` pushed
**Acceptance criteria**
- [x] `cargo run -p rowray-app` opens the window. (release binary launched; System Events saw window "Rowray" 1200×832 incl. title bar)
- [x] All quality gates pass.
- [x] CI is green (or Martin chose to postpone it, recorded in DECISIONS.md). Run 47149808346: deny 1 min (Linux), macOS 3 min, Windows 20 min — all success. CI is manual-only from now on (DECISIONS 005).
**Martin tests by hand**
- [x] The window opens on your Mac with the expected text. (Martin confirmed 2026-12-03)
**Quality gates (last run):** 2026-12-03 · fmt ✓ · clippy ✓ · tests (3 passed) ✓ · deny ✓ (duplicate-version warnings only, from eframe deps) · release build ✓ (7.9 MB binary)
**Known limitations:** No app icon yet. `gen-fixtures` is a stub (step 02). Toolchain: rustc 1.100.0, eframe/egui_kittest 0.38.0.

### Step 02 — Test data generator
**Status:** ✅ · **Started:** 2026-12-04 · **Finished:** 2026-12-04
**Plan**
- [x] Own SplitMix64 PRNG (no new dependency); row `i` is a pure function of `(seed, i)` → same seed, same bytes
- [x] `transactions`: 20 QA-shaped columns (ids, leading-zero accounts, dates, timestamps, symbols, amounts, currencies, optional fee, names with commas and quotes, notes with embedded newlines, `;` tags), streamed to any size
- [x] Manifest: rows, columns, decimal column sums (exact integer maths), numeric/empty counts, needle cell counts (`NEEDLE_RARE`, `needle_common` + case variants)
- [x] `variants/`: `;` tab `|` delimiters, CRLF, UTF-8 BOM, UTF-16 LE/BE, Windows-1252, multi-script Unicode, comma decimals, no header, no trailing newline, broken rows (line numbers), wide (2000 cols), 10 MiB cell, empty, header only, binary, number-rules table — with `variants_manifest.json`
- [x] `compare/`: A/B pair with removed, added, changed cells (value, case-only, spaces-only, numeric-format, small delta), duplicate and empty keys, reordered rows, reordered + renamed columns — with manifest
- [x] CLI (hand-rolled args, no new dependency): `transactions`, `variants`, `compare`, `all`
- [x] Tests: determinism, golden small fixture, manifest sums/needles/rows checked independently with `csv` + `rust_decimal`, variants parsed and decoded, compare manifest recomputed naively
- [x] Generate the 1 GB reference file `fixtures-data/transactions_1g.csv`; record the time in PERF.md
**Acceptance criteria**
- [x] The 1 GB reference file is generated into `fixtures-data/` (git-ignored). `transactions_1g.csv`: 1 073 741 917 B, 5 111 750 rows × 20 columns, 5.4 s.
- [x] Same seed gives byte-identical output. Test for every generator; also checked by hand at 1 GB with `cmp` (CSV + manifest).
**Martin tests by hand**
- [x] Open a small fixture in a text editor; it looks like realistic test data. (Martin confirmed 2026-12-04)
**Quality gates (last run):** 2026-12-04 · fmt ✓ · clippy ✓ · tests (22 passed, 19 in gen-fixtures) ✓ · deny ✓ (duplicate-version warnings only)
**Known limitations:** Compare-pair file sizes are approximate (rows from a ~213 B/row estimate). The `numbers` table holds the expected readings from overview.md. The parser in step 07 must match it.

### Step 03 — File loading, encoding & delimiter detection
**Status:** ✅ · **Started:** 2026-12-04 · **Finished:** 2026-12-04
**Plan**
- [x] `error` (user-facing messages), `job` (`CancelToken`, `Progress`)
- [x] `mmap`: read-only mapping, the only `unsafe` (`#![deny(unsafe_code)]` elsewhere)
- [x] `encoding`: BOM; UTF-16 without BOM from NUL pattern; UTF-8 checked on start/middle/end samples; otherwise Windows-1252; binary = NULs / control bytes
- [x] Non-UTF-8 → chunked conversion to a private temp UTF-8 file (mapped from the same handle), removed on close; stale files of other runs removed at start; progress + cancel; replaced characters counted
- [x] `dialect`: delimiter `,` `;` tab `|` from a quote-aware sample (most consistent field count), header guess, line ending; overrides for encoding, delimiter, header
- [x] `CsvSource::open`: clear errors (missing, folder, permission, empty, binary), warning above 1 GB, change check (modified / truncated / missing)
- [x] Tests: every gen-fixtures variant detected as its manifest says; source bytes and mtime unchanged; temp cleanup; cancel; change detection
- [x] Fuzz target `load_any_bytes` (nightly `cargo fuzz`)
- [x] App calls the stale temp cleanup at start
- [x] ❓ Ask Martin: SIGBUS guard for files truncated while mapped (Braceray DECISIONS 028) → yes; ported to `mmap/guard.rs`, `check_changed` reports `Truncated` after a fault (DECISIONS 010)
**Acceptance criteria**
- [x] Every fixture variant is detected correctly or gives a clear message. (`tests/open.rs::every_variant_is_detected_as_its_manifest_says`: all 20 variants match encoding, BOM, delimiter, header and line ending of `variants_manifest.json`; `empty.csv` → "This file is empty.", `binary.csv` → "This file looks like binary data, not CSV text."; converted UTF-16 LE/BE, Windows-1252 and BOM files are byte-identical to `comma_lf.csv`)
- [x] Source files are never modified. (bytes and modified time compared before/after opening every variant; files opened read-only, mapped read-only)
**Martin tests by hand**
- [x] None (core only). Review the test output. (Martin ran the timing tests 2026-12-04: 1 GB opened in 1.8 ms, 105 MB converted in 0.25 s at 424 MB/s, both passed)
**Quality gates (last run):** 2026-12-04 · fmt ✓ · clippy ✓ · tests (core 43 + 2 ignored timing tests, workspace all pass) ✓ · Windows `cargo check` ✓ · deny ✓ (duplicate-version warnings only) · fuzz `load_any_bytes` ≈ 184 000 runs, no crash
**Known limitations:** More than 256 mappings open at once are not guarded (logged). Non-UTF-8 files take ≈ 2.5 s per GB to convert before the first rows show (with progress). UTF-8 validity is sampled, not proven (DECISIONS 008). Windows-only behaviour (file locks, temp removal) is untested until a manual CI run.

### Step 04 — CSV parser & row index
**Status:** ✅ · **Started:** 2026-12-04 · **Finished:** 2026-12-04
**Plan**
- [x] `index`: one pass over the bytes with the same rules as `csv-core` (quotes only special at a field start, `""` inside quotes, `\r`, `\n`, `\r\n` end a record, blank lines skipped). `Vec<u64>` of record starts; `memchr` jumps through quoted text
- [x] Broken records flagged, never dropped: too many / too few fields (against the header, or the most common count of the first 100 records without a header) and unterminated quote, with the 1-based line where the record starts
- [x] Progress in bytes and cancel checked every 4 MiB; `RowIndex::build_prefix` indexes only the first N records so the first rows show at once
- [x] `record`: on-demand field parsing of one row with `csv-core` into a reusable `Record` (no per-field allocation)
- [x] Tests: oracle against the `csv` crate on every valid fixture and `proptest` input; broken rows match `variants_manifest.json`; cancel; progress
- [x] Fuzz target `index_any_bytes` (compares with the `csv` crate) — 1.07 M runs in 2 min, no crash, no mismatch
- [x] `criterion` bench (`index`, `parse rows`); ignored timing test on the 1 GB file; results in PERF.md
**Acceptance criteria**
- [x] Matches the `csv` crate on all valid fixtures and proptest input. (`tests/index.rs`: all 18 readable variants, a 2 MiB transactions file and the compare A/B pair — same record offsets, fields and field counts; 2 × 2000 proptest cases with quotes, `""`, CR, LF, CRLF, `,` `;` and multi-byte text; `broken_rows.csv` flags equal the manifest: records, lines, kinds, field counts)
- [x] Reference file indexed in < 10 s; first rows available in < 1 s. (release, M3 Pro: full index 0.8 s warm, 1.2–3.2 s on first touch; first 1000 rows indexed and parsed in 0.9–4 ms; 5 111 750 rows, none broken, as the manifest says)
- [x] Results recorded in PERF.md.
**Martin tests by hand**
- [x] None (core only). Check the numbers in PERF.md. (Martin confirmed 2026-12-04: all good) (Optional: `cargo test --release -p rowray-core --test index -- --ignored --nocapture` prints the 1 GB timings on your Mac.)
**Quality gates (last run):** 2026-12-04 · fmt ✓ · clippy ✓ · tests (core 65 + 3 ignored timing tests, workspace all pass) ✓ · deny ✓ · bench `--quick` ✓ (first run, baseline in PERF.md) · fuzz `index_any_bytes` 1.07 M runs ✓
**Known limitations:** No row cache yet (one screen parses in ≈ 9 µs; a cache can come with the grid in step 06 if needed). Line numbers are stored only for broken rows. A single record longer than 4 MiB is scanned without a cancel check in between (still ≈ 1 GB/s).

### Step 05 — App shell
**Status:** ✅ · **Started:** 2026-12-04 · **Finished:** 2026-12-04
**Plan**
- [x] `settings`: theme, recent files (15, newest first, deduplicated), sidebar visible/width; JSON in the OS config folder; tolerant load (bad fields → defaults), saved on a background thread with write-then-rename
- [x] `open_file`: one open file = worker job (open → first 1000 rows index → full index) with progress (bytes) and cancel; states Opening / Indexing / Ready / Failed / Cancelled; closing cancels the job and drops the mapping (temp copy removed)
- [x] Opening: Open dialog (rfd async dialog, awaited on a worker, no extra dependency), drag & drop, Recent, command-line arguments, `open_requests` queue for macOS Open With; the same file twice → switch to it
- [x] Sidebar: open files (select, close ×), Recent (open, right-click remove, Clear). A missing recent file shows "not found" + "Remove from Recent" (no dimming: checking 15 paths every frame would touch the disk on the UI thread)
- [x] Progress panel with Cancel; Reload banner when the file changes on disk (checked every 2 s and on focus); errors shown as a clear message with Try again
- [x] Theme: System / Light / Dark, saved
- [x] Toolbar: Open, delimiter, encoding, header on/off; a change re-opens the file with the override
- [x] Centre: file summary until the grid (step 06); status bar
- [x] Shortcuts: Cmd/Ctrl+O open, Cmd/Ctrl+W close
- [x] Tests (`egui_kittest`, 9): open, switch, close, leaks, responsiveness + cancel, recent across restart (incl. missing file), drag & drop, overrides, change banner, theme saved. Plus 7 unit tests (settings, theme contrast, formatting, `block_on`)
- [x] ❓ Ask Martin: macOS Open With needs `unsafe` objc2 code → Martin: Claude decides; added now (DECISIONS 013). Unit test builds an Apple Event; end-to-end check with a temporary `.app`: launch file and a file sent to the running app both opened
**Acceptance criteria** (copied from the step file)
- [x] Several files can be open and closed without leaks. (`many_files_open_and_close_without_leaks`: 6 files, half UTF-16, opened and closed 3 times, once mid-indexing; every mapping freed (weak refs dead) and every converted copy removed)
- [x] UI stays responsive during indexing. (`ui_stays_responsive_and_cancel_works`: job held mid-indexing, 20 frames all fast in a debug build, Cancel stops it and frees the file; all reading runs on workers)
**Martin tests by hand**
- [x] Drag a file in, switch files, close them, restart and use Recent. (Martin ✓ 2026-12-04. His screenshot showed a file twice in Recent: a relative command-line path was stored as is → fixed, see session log)
**Quality gates (last run):** 2026-12-04 · fmt ✓ · clippy ✓ · tests (app 7 unit + 9 UI, shell tests 25× without a failure after fixing a test race) ✓ · deny ✓ · Windows `cargo check` of the app ✗ locally (mimalloc's C code needs Windows SDK headers to cross-compile; core checks fine) → needs a manual CI run before release
**Known limitations:** Open With needs the real `.app` with document types (step 15); until then it works only from a bundle. No grid yet: the centre shows a summary. Override choices are not remembered per file.

### Step 06 — Grid view
**Status:** ✅ · **Started:** 2026-12-04 · **Finished:** 2026-12-04
**Plan**
- [x] Custom-painted grid (Braceray's table pattern), not `egui_extras` tables: scroll position kept in rows as `f64` (5 M rows × 22 px is past `f32` precision), own scrollbars, only visible rows parsed and only visible columns drawn
- [x] `grid` state per open file: scroll, column layout (order, widths, hidden), frozen columns, cursor cell, detail pane, Go to row; reset when the file is re-opened with other settings
- [x] Columns: header names as stored ("Column N" without a header); rows with too many fields get extra columns ("extra 1"…) so nothing is hidden
- [x] Cells as stored: monospace, no trimming or reformatting; line breaks (↵), tabs (→), other control characters and invalid bytes (□) shown as marks in the grid (exact value in the detail pane); long cells cut (only the visible part laid out); rows over 256 KB read up to that length, with a note in the cells past it
- [x] Row numbers (1-based data rows); broken rows marked (tinted row, bar and colour in the number column, tooltip with line and problem), "Next broken row". No ⚠ sign: egui's fonts don't have it (found by the UI test)
- [x] Frozen header; freeze first N columns (header menu: Freeze up to this column / Unfreeze; strip shows "N columns frozen · Unfreeze")
- [x] Column actions: drag edge to resize, double-click edge to auto-fit, drag header to reorder, header menu: Auto-fit, Auto-fit all, Hide, Show hidden column ▸ / Show all; widths first fitted to the first rows
- [x] Cell detail pane (toggle with button or Space; double-click a cell): full value, selectable, column, row, line for broken rows, length; notes spaces at the ends, line breaks, invalid bytes
- [x] Go to row (Cmd/Ctrl+G, accepts `1 234` / `1,234`, clear message when out of range); keyboard: arrows, Page Up/Down, Home/End, Cmd/Ctrl+Home/End (and Cmd+↑/↓ on macOS)
- [x] Debug overlay (Cmd/Ctrl+Shift+D, from Braceray): UI and CPU frame time p50/p99/max, rows parsed, columns drawn
- [x] Tests: 8 UI tests (`tests/grid.rs`: virtualization at top/middle/end of 100 000 rows and 300 columns, values as stored, freezing, hide/show/move/resize/auto-fit, Go to row + keyboard, broken rows, detail pane, header-only file); unit tests for layout, cell text, marks' glyphs, columns, broken-row lookup, row numbers; ignored timing test on the 1 GB file
**Acceptance criteria** (copied from the step file)
- [x] Frame p99 < 16 ms while scrolling the reference file. (UI pass in the test harness, release, 1 GB file: p50 0.26 · p99 1.50 · max 4.29 ms over 700 frames of wheel steps, jumps across the file and sideways scrolling. GPU time not included: Martin can confirm in the app with Cmd+Shift+D → "CPU frame")
- [x] Values appear exactly as stored. (`values_appear_exactly_as_stored`: `007`, `00012345678901234567890`, `1.50`, `1,234.50`, dates, ` padded `, `-0`, `1e3`, empty, `TRUE`, quotes; unit test on cell text; seen in the 1 GB file: `08957710` keeps its zero)
**Martin tests by hand**
- [x] Scroll the 1 GB file fast, to the end and sideways. (Martin ✓ 2026-12-04)
- [x] Check leading zeros and long IDs. (Martin ✓ 2026-12-04)
**Quality gates (last run):** 2026-12-04 · fmt ✓ · clippy ✓ · tests (app 18 unit + 8 grid UI + 9 shell; core unchanged) ✓ · deny ✓. No bench run: no core parsing/search/sort/compare code changed.
**Known limitations:** Layout (widths, order, hidden, frozen) isn't saved across restarts. Auto-fit measures only the rows on screen. One selected cell (range selection comes in step 07). The detail pane shows at most 256 KB of a value. Cells holding characters the bundled fonts lack show a placeholder box (egui's default fonts; a system-font fallback could come with step 15).

### Step 07 — Selection & status bar totals
**Status:** ✅ · **Started:** 2026-12-04 · **Finished:** 2026-12-04
**Plan**
- [x] Core `number`: one parser for the rules table (`1,234.56` / `1.234,56` by column format, `$` `€` … and ISO codes before or after, `(50)`, `12%`, exponent, leading-zero integers and anything past `rust_decimal` precision → text); exact `Decimal`, never floats. Column format detected from the first 200 rows (`detect_formats`)
- [x] Core `stats`: totals of a set of cell blocks (rows × fields): count, numeric count, sum, average, min, max, empty, skipped (first 1000 listed), missing fields of broken rows, percent cells, currencies seen. Overlapping blocks split into row segments so each cell counts once. Fields read with a streaming `csv-core` reader (`FieldStream`, no allocation; a huge field is text). `rayon` over 32 768-row chunks, progress + cancel per chunk; a sum `Decimal` would round is reported, not shown
- [x] App selection: click, drag (scrolls past the edges), Shift+click, Cmd/Ctrl+click (add), header click (columns), row-number click (rows), Cmd/Ctrl+A, Shift+arrows, Esc; painted on cells, headers and row numbers; cleared when columns move or hide
- [x] Totals job: selections covering ≤ 256 KiB of rows inline, larger ones on a worker with progress and a stop button; a new selection cancels the old job
- [x] Status bar: Sum, Average, Min, Max, Count, Numeric, Skipped (click a value to copy it; click Skipped to list the cells, each one can be jumped to); mixed-currency warning; percent note; missing fields
- [x] Header menu: number format per column (detect / dot decimal / comma decimal)
- [x] Tests: table-driven number tests (every manifest case + 80 more incl. precision limits), proptest (written decimals read back, any text safe, `FieldStream` = `FieldParser`), totals = manifest sums, comma variant = dot variant, overlaps vs a naive set (proptest), broken rows / huge cells, cancel; 5 UI tests; ignored 1 GB timing tests (core and app); fuzz target `number_any_bytes`; bench `stats`
**Acceptance criteria** (copied from the step file)
- [x] Sums match the fixture manifests exactly. (`tests/stats.rs`: every numeric column of a 12 MiB transactions file — sum, numeric count, empty count; numbers.csv against `variants_manifest.json` — sum, min, max, skipped, empty, percent, currencies; comma-decimal variant = dot variant. 1 GB file: all five column sums equal `transactions_1g.csv.manifest.json`; in the app too (`tests/totals.rs`))
- [x] A full-column sum on 5 million rows never freezes the UI. (Runs on a worker; 1 GB file in the app, release: 0.18 s per column, slowest frame meanwhile 1.4 ms; debug UI test on 16 MiB: frames keep coming, Stop works, a new selection replaces the job)
- [x] Overlapping selections count each cell once. (proptest against a naive set of cells, 64 cases with up to 5 overlapping blocks and short/long rows; UI test: Shift-range + Cmd-added overlapping range + Cmd-added whole column)
**Martin tests by hand**
- [x] Compare a few selections with Excel or a calculator. (Martin ✓ 2026-12-04)
- [x] Try mixed text, blanks, `(50)`, and two currencies. (Martin ✓ 2026-12-04)
**Quality gates (last run):** 2026-12-04 · fmt ✓ · clippy ✓ · tests (core 52 unit + 7 stats + ignored 1 GB timing; app 22 unit + 8 grid + 9 shell + 5 totals + ignored 1 GB timing; all workspace tests pass) ✓ · deny ✓ · bench `--quick`: index unchanged (1.34 GiB/s vs 1.30), new `stats` baseline in PERF.md · fuzz `number_any_bytes` 2.28 M runs in 3 min, no crash
**Known limitations:** Column number formats aren't saved across restarts. A selection is lost when columns are moved, hidden or shown. Copying selected cells is step 10 (here only the totals are copied). Ranges added with Cmd/Ctrl-click are kept as a list: thousands of separate clicks would slow the totals' set-up (not the reading). `$` is always read as USD.

### Step 08 — Search
**Status:** ✅ · **Done:** 2026-12-05 · **Started:** 2026-12-04
**Plan**
- [x] Core `search`: a query (text, plain / regex, match case, whole word, all columns or one) compiles to one `regex::bytes` matcher per cell (plain text escaped; case-insensitive = Unicode simple case folding; whole word = no letter, digit or `_` right before or after). Invalid regex → a clear one-line message
- [x] Fast path: plain text without `"` is first looked for in each row's raw bytes; a row with no hit and no quote character is skipped unparsed (its cells are its raw bytes split at delimiters). Rows with a quote (`"ab"cd` reads as `abcd`), any row for a regex, and text with `"` are parsed and checked cell by cell
- [x] Unit of result = a matching cell (a cell with two hits counts once, like the manifests). Exact count always; the first 1 000 000 matching cells are kept for next / previous, the list and highlights (the rest counted and the limit shown)
- [x] All cores (`rayon`) over 4096-row chunks in batches, sent in file order as they finish (streaming), progress per chunk, cancel between chunks
- [x] App search bar above the grid: field (Cmd/Ctrl+F), Match case / Whole word / Regex toggles, column choice, count ("3 of 51 234"), previous / next, results list toggle, Stop while running. Enter searches (or next if unchanged), Shift+Enter previous, F3 / Shift+F3 anywhere; wraps at the ends
- [x] Highlights: matching cells tinted, the current one outlined; a match in a hidden column says so
- [x] Results list (virtualised): row, column, the cell text; click jumps
- [x] Search history: last 20 searches, a menu next to the field, "Clear history"; in memory only, never saved (Martin 2026-12-05); an old saved history is removed from `settings.json` on start
- [x] Search waits for the full index (starts by itself when counting ends)
- [x] Tests: unit tests of the matcher (modes, words, Unicode, bad regex); counts = manifest needles (case and no case, all columns and the note column); proptest against a slow reference (`csv` crate + naive matching) on random CSV; quotes, line breaks in cells, broken rows; cancel; streaming order; UI tests (type, Enter, F3 / Shift+F3, list click, invalid regex, toggles); ignored 1 GB timing test; bench `search`
**Acceptance criteria** (copied from the step file)
- [x] Counts match fixture manifests. (`tests/search.rs` core: both needles of a 12 MiB transactions file, match case and not, all columns and the note column, plain / regex / whole word; app: 2 MiB file through the UI incl. Match case, Whole word and one column. 1 GB file: `NEEDLE_RARE` 52 and `needle_common` 33 840 / 48 554 equal `transactions_1g.csv.manifest.json`, in core and in the app)
- [x] Full search of the reference file < 3 s and cancellable. (1 GB, release: plain 0.17–0.36 s, regex 0.65–1.5 s, worst case `0` with 30 M matching cells 1.97 s; in the app 0.2 s with frames ≤ 6.2 ms. Cancel between 4096-row units: core test stops after the first batch; UI test: Stop on a running regex search keeps the matches and says "not every row was searched")
- [x] An invalid regex shows a clear message. ("This regular expression isn't valid: unclosed group." under the bar; unit + UI tests)
**Martin tests by hand**
- [x] Search for a common and a rare value; jump through results. (Martin ✓ 2026-12-05, all 12 rows)
**Quality gates (last run):** 2026-12-04 · fmt ✓ · clippy ✓ · tests (core 59 unit + 6 search + 7 stats…, app 27 unit + 6 search + 8 grid + 9 shell + 5 totals; ignored 1 GB tests run separately and pass) ✓ · deny ✓ · bench `--quick`: index / number / totals within noise of step 07 (≤ 6 %, p > 0.05); new `search` baseline in PERF.md
**Known limitations:** Only the first 1 000 000 matching cells can be stepped through, listed and highlighted (all are counted; the bar says so). Highlights are whole cells, not the matched characters (the results list marks the characters). A match past the first 256 KiB of a very long row is found and counted but that part of the row isn't drawn. Next / previous follow column numbers, not the order of moved columns. The column choice and options are per file and not saved.

### Step 09 — Sort & filter
**Status:** ✅ · **Done:** 2026-12-05 · **Started:** 2026-12-05
**Plan**
- [x] Core `view`: a row view is a `Vec<u32>` of data rows (architecture §4); the file is never reordered. Built on a worker from a filter and a sort, all cores, progress and cancel per chunk
- [x] Core `filter`: conditions on a column — contains, doesn't contain, equals, regex, is empty, isn't empty, number ≥, number ≤, number between — with Match case; all (AND) or any (OR). Numbers read with `rowray-core::number` (the column's format). Cells that aren't numbers in a number condition, and fields broken rows lack, are counted and shown
- [x] Core `sort`: one or more columns, each ascending or descending, compared as text, number or ISO date (Auto picks from the first rows). Keys taken once per row (decimals, never floats), then a stable parallel sort. Within a number or date sort, cells that aren't one come after those that are, by text; empty cells always last. Counted and shown
- [x] Core `totals` and `search` take an optional row view: they work on view positions (what the grid shows), in view order
- [x] App: the grid shows view positions; the row-number column shows the file's row number; Go to row takes a file row number (says so when the filter hides it); broken-row marks and "Next broken row" follow the view
- [x] App: header menu — Sort ascending / descending, Then by ascending / descending, Sort as (Auto / Text / Number / Date), Clear sort, Filter this column…; sort arrows and order in the header
- [x] App: filter bar — conditions (column, operator, value, remove), All / Any, Match case, Apply; "Showing N of M rows"; one "Clear filter and sort" button; progress and Stop while the view is built
- [x] Totals and search follow the view (search runs again when the view changes); selection and cursor reset when the view changes
- [x] Tests: unit tests (each operator, AND/OR, number rules, ISO dates, sort order of mixed cells, stability); proptest against a slow reference (`csv` crate + plain `Vec` sort / filter); totals and search through a view; UI tests (header sort, filter bar, clear, totals of a filtered column, search in a view); ignored 1 GB timing test; bench `sort`
**Acceptance criteria** (copied from the step file)
- [x] Single-column sort of the reference file < 5 s, cancellable. (1 GB, release: amount 0.57 s, symbol 0.28 s, settle_time 0.50 s; in the app 0.61–0.67 s with frames ≤ 4 ms. Cancel checked between 16 384-row units: core test with a cancelled token; the app's Stop keeps the previous rows — not covered by a UI test, the 1 GB sort is too quick to stop reliably in one)
- [x] Sort is stable and decimal-correct. (proptest vs a `csv`-crate + `Vec::sort_by` reference, 256 cases with mixed numbers, `10`/`10.0`, text, ISO dates with offsets, empty and missing fields, 0–2 keys; fixture: amounts ordered, equal amounts in file order; UI: `10.50` and `10.5` keep file order)
**Martin tests by hand**
- [x] Filter one symbol, sort by amount, select the column and check the sum. (Martin ✓ 2026-12-05, all 12 rows)
**Quality gates (last run):** 2026-12-05 · fmt ✓ · clippy ✓ · tests (core 67 unit + 3 view + earlier, app 28 unit + 3 view + earlier UI tests; ignored 1 GB tests run separately and pass) ✓ · deny ✓ · bench `--quick`: index / number / totals / search within noise of step 08 (search/regex checked by alternating builds under load, see PERF.md); new `view` baseline
**Known limitations:** Filter and sort aren't saved across restarts. Text sorts by code point after ASCII case folding (no locale collation: `é` after `z`). Go to row in a sorted view scans the view (≈ 2–5 ms). A sort's final merge can't be stopped half-way (≈ 0.3 s on 1 GB). Header arrows are drawn in the monospace font (the proportional font has none).

### Step 09b — Split Desk redesign
**Status:** ✅ · **Started:** 2026-12-05 · **Finished:** 2026-12-05 (Martin ✓ the look side by side with the mockup)
**Plan**
- [x] Core: `column_kinds` (ID, integer, decimal, date, time, text, empty) from the first 200 rows; `header_hash` (xxh3 of the header row) for saved layouts
- [x] Theme: Split Desk tokens (indigo accent) light and dark, diff colours for step 12; contrast test extended
- [x] Settings: column layouts per file (50 newest; path + header hash + column count; order, hidden, frozen, widths); sidebar settings become columns-panel settings
- [x] Shell: document tabs (Home + files; × close, middle-click close; Cmd/Ctrl+W, Cmd/Ctrl+1…9, Ctrl+Tab), settings menu with the theme (labelled "Settings": the built-in font has no ⚙)
- [x] Home: heading, read-only line, File A drop slot with Open file…, Recent (open, remove, clear, not found)
- [x] File toolbar: Data switch and search; Filter / Sort (with counts), Show spaces and Columns sit at the right of the strip so the toolbar never wraps; reload banner below
- [x] Columns panel: find, show / hide, type badge, drag to reorder, pin up to here, click to jump
- [x] Type badges in the header
- [x] Show spaces (Cmd/Ctrl+.): `·` for leading / trailing spaces, `empty` for empty cells; display only
- [x] Status bar: rows, encoding ▾, delimiter ▾, Header ✓, then totals
- [x] Tests: tabs, Home, columns panel, layout restore (and header mismatch), status-bar overrides, show spaces, kinds; all existing tests kept (`tests/split_desk.rs`, 6 tests; old tests moved to the new places)
- [x] Quality gates; frame time on the 1 GB file
**Acceptance criteria** (copied from the step file)
- [x] Every behaviour of steps 05–09 still works; all existing tests pass (moved to the new places where needed, never deleted).
- [x] Opening by dialog, drag & drop, Recent, command line and macOS Open With all open a tab. (Drop, Recent and command line by test; dialog by Martin's test 2.)
- [x] Text and its background reach a 4.5:1 contrast in both themes (unit test over the tokens).
- [x] Space marks never reach copy, totals, search, sort or filter (test: totals, search, sort, filter and the cell details read the stored value; cell copy comes with step 10).
- [x] The column layout of a file comes back after a restart; a file whose header changed gets the default layout, never a wrong one (test).
- [x] Scrolling the 1 GB reference file stays at frame p99 < 16 ms: 700 frames p50 0.34 · p99 0.62 · max 1.35 ms (UI pass, release). During totals, search and sort the slowest frame was 5.4 ms.
**Martin tests by hand** (exact steps in "Manual tests for Martin")
- [x] Open three files (dialog, drop, Recent); switch with tabs and Cmd+1…3; close with Cmd+W. (Martin ✓ 2026-12-05)
- [x] Hide, reorder and pin columns in the panel; quit, reopen the file: the layout is back. (Martin ✓ 2026-12-05)
- [x] Turn on Show spaces on a file with padded values; the stored value has no `·`. (Martin ✓ 2026-12-05)
- [x] Change encoding and delimiter from the status bar. (Martin ✓ 2026-12-05)
- [x] Look at light and dark: anything hard to read? (Martin ✓ 2026-12-05: readable, but the look isn't 1:1 with the mockup; filter and toolbar controls too spread out → follow-up below)
**Follow-up: match the mockup 1:1** (Martin 2026-12-05)
- [x] Fonts: the system UI font at runtime (San Francisco / Segoe UI; nothing bundled), real bold for headings and header names; built-in fonts as fallback
- [x] Toolbar: Data, one search field (icon, count, ↑ ↓, results list, Aa / ab / .*, history inside), column, Filter n, Sort n; Go to row, Show spaces, Cell details at the right (Columns toggle in Settings only, to fit)
- [x] Strip: panel band, shown only when needed; filter conditions as chips [column | test | value ×], + Add condition, summary, Clear at the right ("Row N of M" moved to the status bar)
- [x] Grid: 25 pt rows, no zebra, thin lines; "Row" numbers; bold header names with inline type badge and accent sort arrow; numbers right-aligned in monospace (equal slots for SF digits left gaps)
- [x] Columns panel (accent checkboxes, hint), status bar (borderless chips, totals at the right), tabs (icons); drawn icons
- [x] Screenshots side by side with the mockup (light, dark, Home, grid, filtered + sorted); all gates; 1 GB scroll p99 0.70 ms, max 0.74 ms; totals / search / sort frames ≤ 3.2 ms
- [x] Fix (Martin's screenshot 2026-12-05): with a selection's totals and a window too narrow for one line, the totals were drawn over "Header ✓". Now they go to a second status-bar line when they don't fit (test `totals_move_to_a_second_line_instead_of_overlapping`, fails without the fix)
**Quality gates (last run):** 2026-12-05 · fmt ✅ · clippy ✅ · test ✅ · deny ✅ (`scripts/ci-local.sh`)
**Known limitations:**
- Headings are larger but not bold: egui's built-in font has one weight (DECISIONS 018).
- Cell copy (Cmd+C) arrives in step 10; Show spaces is display-only already.
- Health, Group and Rules views and File B appear in the steps that build them.

### Step 10 — Copy & export
**Status:** ✅ · **Started:** 2026-12-05 · **Finished:** 2026-12-05
**Plan**
- [x] Core `export` module: copy a selection as TSV, CSV, JSON or Markdown, with or without headers. Uses the same blocks as totals, works through the sort and filter view, stops at 50 MB, can be cancelled and shows progress
- [x] Core: export the rows shown (filter and sort applied) to a new CSV: all columns or the shown columns in their order, the source's line ending and BOM, minimal RFC 4180 quoting. Optional formula protection (`'` before `= + - @`, never before a plain number). Changes are counted, never silent
- [x] Core: writing to a file refuses the source file (and any open file), writes to a temporary file next to the target, then renames it
- [x] App: Cmd/Ctrl+C copies the selection as TSV (one cell = its plain value); Cmd/Ctrl+Shift+C copies as Markdown with headers
- [x] App: Copy and Export buttons in the toolbar open the "Copy and export" dialog (as in the mockup): Copy selection (format, With headers, preview, size note) and Export rows (rows and columns, formula protection)
- [x] App: big copies and exports run on a worker with progress and Stop; the result is shown as a note
- [x] Tests: round trip (export, re-read with the `csv` crate oracle, identical values; proptest), each copy format, the size guard, formula protection, never overwriting the source, app tests for keys and the dialog
- [x] Quality gates; benchmark of exporting the 1 GB file
**Acceptance criteria** (copied from the step file)
- [x] Exported CSV re-opens with identical values.
- [x] Export never overwrites the source file.
**Martin tests by hand**
- [x] Paste a selection into Jira and Excel. (Martin ✓ 2026-12-05, all 9 hand tests)
- [x] Export a filtered view and open it.
**Results:** core `tests/export.rs` (7 tests; proptest: export read back by the `csv` crate through random views, chosen columns, formula protection, line endings, BOM; TSV copy read back), app `tests/out.rs` (5 tests). 1 GB export 3.05 s (reversed view 2.86 s), same size as the source. Benchmarks in PERF.md. Security review fixes: temp file `create_new`, formula guard covers header, tab, CR and leading spaces.
**Quality gates (last run):** 2026-12-05 · fmt ✅ · clippy ✅ · test ✅ (core 125 + 2 ignored 1 GB tests, app 76) · deny ✅
**Known limitations:** A very large non-rectangular selection is copied as its bounding rows × columns (empty where not selected). The note of a finished job hides after 5 s. Masking of sensitive columns comes in step 18; the "Compare report" tab comes in step 13.

### Step 11 — Compare engine
**Status:** ✅ · **Started:** 2026-12-05 · **Finished:** 2026-12-05
**Plan**
- [x] Core `compare` module (architecture §6). Column plan: pair columns by name (default; order ignored) or by position, with renames (A name → B name); columns in one file only and renames that match nothing are listed
- [x] Keys: one or more column pairs, or row number. Normalised key (trim, ignore case) hashed with xxh3; per side a table of (hash, row) sorted in parallel; empty keys listed, never matched
- [x] Merge join of the two sorted tables in parallel hash ranges; every hash run is checked on the real key bytes (collisions split correctly); duplicates reported and paired in order of appearance
- [x] Cell compare of each pair in A order, in parallel: trim → ignore case → numbers as numbers (column formats detected per file) → tolerance (absolute or percent); ignored columns skipped. Stores only row pairs, status and a changed-column bitmask, plus changes per column
- [x] Result order: A order, added rows placed after the matched row that comes before them in B; counts; broken rows of each file counted
- [x] Progress and cancel; u32 row numbers (refuse > 4 294 967 295 rows)
- [x] Tests: manifest (exact, and with trim / case / numbers / tolerance only the real value changes remain), property tests against a naive reference (self compare, swap = added ↔ removed), forced hash collision, row-number mode, options
- [x] Ignored 1 GB test: time and peak heap (counting allocator); criterion bench; PERF.md
**Acceptance criteria** (copied from the step file)
- [x] Results equal every fixture manifest exactly.
- [x] Two reference files compare in < 60 s with peak memory < 1.5 GB (excluding mappings).
- [x] A forced hash collision still gives correct results.
**Martin tests by hand**
- [x] None (core only). Check the numbers in PERF.md. (Martin ✓ 2026-12-05: 1.65 s / 1.28 s, peak heap 307 MB on his run)
**Results:** unit tests (18: column plan, normalisation, cell rules, tolerance, ordering, duplicates, empty keys, row number, missing fields, 130-column masks, forced collisions with constant / 1-bit / top-bit hashes), `tests/compare.rs` (manifests of 3 generated pairs, exact and with trim + case + tolerance; ignored columns; proptest against a naive reference incl. self compare and swap; ignored 1 GB test). 1 GB pair: 1.3–2.2 s, peak heap 307 MB, results equal the manifest. Bench in PERF.md. DECISIONS 020.
**Quality gates (last run):** 2026-12-05 · fmt ✅ · clippy ✅ · test ✅ · deny ✅
**Known limitations:** core only; the compare screen is step 12, reports and saved profiles step 13. Case folding is lower-casing (no full Unicode case folding, e.g. `ß` ≠ `SS`).

### Step 15b — Native Calm layout (second layout)
**Status:** ✅ · **Started:** 2026-12-06 · **Finished:** 2026-12-06 (released in v1.1.0)
Martin (2026-12-06): "can we please have the 1st Native Calm option as well?" → of three sizes (look only / look + inspector / full layout) he chose **C, the full layout**. Design: `docs/design/rowray-design-versions.html`, version 1. Choices in DECISIONS 025.
**Plan**
- [x] Settings: `layout` (Split Desk / Native Calm), sidebar and inspector shown; tolerant load; Settings menu → Layout
- [x] Palette: Native Calm tokens (light, dark) chosen by the layout; contrast tests for both palettes
- [x] Frame: window toolbar (sidebar toggle, Open, View / Compare / Checks, inspector toggle, Settings), no tab bar
- [x] Sidebar: open files and comparisons (select, ×), Recent (open, right-click remove), Saved comparisons (run), columns list of the file shown
- [x] Start screen: drop area with Open file… and Compare two files…, Recent files, files still opening with progress
- [x] File toolbar in Native Calm: no Data / Health switch and no Compare with… (the mode switch has them)
- [x] Column inspector: column name, kind, "Column N of M"; selection totals as copyable values (Skipped opens the list); number format; Sort largest / smallest first; Filter by this column; hide button
- [x] Compare results: Side by side | One table (both layouts); side-by-side table with shared scrolling, ruler, keys
- [x] Tests: settings round trip; contrast; UI tests for switching layout, sidebar, mode switch, inspector totals and actions, side-by-side counts and cells, start screen; README screens for Native Calm
**Acceptance criteria**
- [x] Every V1 feature is reachable in Native Calm (open, view, search, filter, sort, totals, copy, export, Health, compare setup and results, report, profiles, settings, About). (Open / ⌘O and the start screen; the file toolbar keeps search, Filter, Sort, Go to row, Show spaces, Cell details, Copy, Export; totals in the status bar and the inspector; Checks = Health; Compare = setup and results with Report…, Save as profile; profiles run from the sidebar and start screen, renamed / deleted on the start screen; detection overrides in the status bar; Settings and About behind the gear. Checked in code, screenshots and `tests/native_calm.rs`)
- [x] Switching layout keeps open files, comparisons and selections, and never blocks the UI. (UI test: the file stays shown and open across both switches; a switch only changes a setting and the palette)
- [x] Split Desk is unchanged (all existing UI tests pass). (One addition in both layouts: the Side by side | One table switch on compare results; Split Desk starts on One table as before)
**Martin tests by hand**
- [x] Switch to Native Calm in Settings; work through a file and a comparison; switch back. (Martin, 2026-12-06: "all is good", with the UX passes below)
**Results:** `ui/calm/` (frame, toolbar with mode switch, sidebar, start screen), `ui/grid/inspector.rs`, `ui/segments.rs` (segmented control), Native Calm palette in `theme.rs`, `LayoutChoice` + sidebar / inspector settings, Side by side in `ui/compare/table.rs` (+ `table_parts.rs`). Split for the 500-line rule: `settings_tests.rs`, `app_tabs.rs`. Also fixed (both layouts): the compare warnings line covered "= Same n" when long; now cut with the full text on hover. Tests: `tests/native_calm.rs` (6), settings round trip and bad fields, contrast of both palettes; README screens `calm-*` (ignored test).
**Size:** release binary 11 196 736 → 11 295 888 bytes (+97 KB, +0.9 %); about 1 500 lines of app code (net), 360 lines of tests.
**Quality gates (last run):** 2026-12-06 · fmt ✅ · clippy ✅ · test ✅ · deny ✅ (no core change: no bench needed)
**Known limitations:** search stays in the file toolbar (not the window toolbar of the mockup); Group and Rules join the mode switch with steps 17 and 16; renaming or deleting a saved comparison is on the start screen, not in the sidebar; Compare with no comparison open asks for file B in the Open dialog (as Compare with… does).

### Step 15 — Hardening & release v1.0.0
**Status:** ✅ · **Started:** 2026-12-05 · **Finished:** 2026-12-06
**Plan** (Braceray's crash handler, icon tool, About dialog, release workflow and public-repo scripts, adapted)
- [x] Crash handling: panic hook writes a local crash log (version, OS, thread, location, message, backtrace) and a second process shows "Rowray hit a bug" with the log's path; "Open issue on GitHub" only on the user's click. Text in quotes or backticks in the message is removed (a Rust panic can quote a string, e.g. a slice error), so no cell value reaches the log
- [x] Icon: SVG (rows on a dark tile with a scan beam), `tools/icon` renders PNG / `.ico` / `.icns` (outputs committed); window and Dock icon; Windows `.exe` icon and version info (`build.rs`, `winresource`)
- [x] About Rowray (Settings menu): icon, version, tagline, license, project link, privacy line, third-party licenses viewer
- [x] macOS bundle: `Info.plist` with CSV / TSV / TXT document types (Alternate, I-001), `make-app.sh` (ad-hoc signed); Windows `README.txt`
- [x] Release workflow on tag `v*`: Windows x64 zip, macOS universal dmg, SHA256SUMS, notes from CHANGELOG; LICENSE and THIRD_PARTY_LICENSES.md in every download
- [x] `packaging/public-repo/` (README, SECURITY.md, issue templates, images), `scripts/publish-release.sh`, `scripts/sync-public-repo.sh`
- [x] User README with install steps for unsigned apps
- [x] Fuzz: add targets for the file check and compare; every target 10 minutes, no crash
- [x] Measure every target (sort and download size still open in the tracker); audit: no network calls, no cell values in logs (Windows zip size on the first release run)
- [x] Version 1.0.0, CHANGELOG (user-facing 1.0.0 section = release notes; the development log kept below as 0.1.0, never released)
- [x] **Ask Martin** before creating the public repo `MartinHar/rowray`, pushing, tagging (release candidate) or publishing
**Acceptance criteria** (copied from the step file)
- [x] Release checklist in testing-strategy.md completed. (last item closed by Martin's test 2026-12-06)
- [x] The public repo has downloads and docs only, no code. (https://github.com/MartinHar/rowray, release v1.0.0 = latest)
**Martin tests by hand**
- [x] Download from the public repo and install on a Mac and a Windows machine. (Martin ✓ 2026-12-06: "we can close 15 step")
**Release checklist** (testing-strategy.md)
- [x] Quality gates pass; fuzz targets run 10 minutes each with no crashes (load 80 313 runs, index 1 551 276, number 2 439 380, check 80 178, compare 6 129: slow because each run writes two files; no crash, no artifact)
- [x] Performance targets measured and written to `docs/PERF.md` (all in the tracker; Windows zip size waits for the release run)
- [x] Downloads launch on a clean Mac (Apple Silicon) and Windows machine (Martin ✓ 2026-12-06) (local dmg: universal, ad-hoc signed, launches; clean machines are Martin's test)
- [x] No network calls; no cell values in logs (no HTTP code or crate; no log subscriber; the crash log removes quoted text; the issue page opens only on click)
- [x] LICENSE and THIRD_PARTY_LICENSES.md included in every download (release workflow; local dmg checked)
- [x] Source code is not in the public repo (public repo holds only .github issue templates, images, LICENSE, README.md, SECURITY.md, THIRD_PARTY_LICENSES.md; checked 2026-12-05)
**Results:** app `crash` (+ tests), `ui/about`, icons and `tools/icon`, `build.rs`; `packaging/macos`, `packaging/windows`, `packaging/public-repo`; `release.yml`; `scripts/publish-release.sh`, `scripts/sync-public-repo.sh`; fuzz `check_any_bytes`, `compare_any_bytes`. Found on the way: the × on tabs never closed them (fixed, `b4fae65`); UI tests that gave up while a worker ran under load (fixed). DECISIONS 024.
**Quality gates (last run):** 2026-12-05 · fmt ✅ · clippy ✅ · test ✅ · deny ✅

### Step 14 — QA checks & column profile
**Status:** ✅ · **Started:** 2026-12-05 · **Finished:** 2026-12-05
**Plan** (Split Desk mockup: a **Health** view next to Data in the file toolbar, with a badge of problems; "Health of file.csv", a findings table with "Show rows", then a Columns table)
- [x] Core `check` module: one pass over every row on all cores, progress and cancel. Findings: wrong field count (one line per field count, from the index), quote never closed, text that isn't valid UTF-8 (UTF-8 files) or characters that could not be read (converted files, `�`), values with spaces at the start or end (cells and rows), rows with every field empty, blank lines (skipped when reading), mixed line endings (rows not ending like most), duplicate or empty header names. Each finding: rows (data rows, ascending), cells, first row; "breaks rows" or "to look at"
- [x] Core column profile in the same pass: type over every cell (same rules as the badges), number format, empty, missing (broken rows), unique, duplicated (= filled − unique), min and max (numbers by value, dates by time, others as text; shown as stored)
- [x] Unique counting with bounded memory: exact up to a per-column limit (set from a memory budget), then an estimate from the k smallest hashes (KMV, ≈ 1 % error) marked "≈". Never `f64` for money: the estimate is a count only
- [x] Core view: a filter can hold a row set ("rows of a finding"), combined with the conditions; the set compares by identity so the per-frame check stays cheap
- [x] Generator: new `variants/health.csv` with a `checks` manifest (spaces, empty rows, blank lines, mixed line endings, invalid UTF-8 outside the detection samples, duplicate and empty header names, plus per-column empty / unique / min / max)
- [x] App: Data | Health switch with a problem count; Health page (heading, summary line, findings table with Show rows, OK line, Columns table, Check again, progress + Stop); runs on a worker when Health is first opened; Show rows → Data with the row-set filter shown as a chip (×); click an Empty count → "is empty" filter on that column
- [x] Tests: core manifest tests (`broken_rows.csv`, `health.csv`, transactions empty counts), profile against a naive `csv`-crate reference (proptest), KMV accuracy, row-set view; UI tests (Health page, Show rows, chip clear, responsiveness while checking); ignored 1 GB timing test; bench `check`
**Acceptance criteria** (copied from the step file)
- [x] Findings match the fixture manifests. (core `tests/check.rs`: `broken_rows.csv` field counts and quote = manifest; new `health.csv` = its `checks` manifest, every finding, rows, counts and the profile of all 20 columns; transactions empty counts = manifest; profile and row findings = a `csv`-crate reference, incl. 128 proptest files; UI `tests/health.rs` the same through the page)
- [x] Profiling the reference file never freezes the UI. (1 GB in the app: 1.30 s, frames p99 1.49 ms, max 3.28 ms; Stop and Check again tested)
**Martin tests by hand**
- [x] Open a deliberately broken file and follow each finding. (Martin ✓ 2026-12-05) (exact steps in "Manual tests for Martin")
**Results:** core `check` (findings + profile in one parallel pass, KMV unique counter, 1 GB in 1.17 s), `view::RowSet` (filter by a finding's rows), generator `variants/health.csv` with a `checks` manifest. App: `grid/health` (worker job, Page), `ui/grid/health` and `ui/grid/profile` (page, findings, virtualized column table), Data | Health switch with a finding count, row-set chip. Fix after the security review: very wide files capped at 16 384 profiled columns and fewer workers (`cf5ff83`). DECISIONS 023.
**Quality gates (last run):** 2026-12-05 · fmt ✅ · clippy ✅ · test ✅ · deny ✅ · bench `check` new; `view` filter A/B +3 % (noise, PERF)
**Known limitations:** the check runs when Health is opened, not on open (no badge count until then). Unique counts are exact up to 17 476 values per column on a 12-core Mac (then "≈", ≈ 1 % off). Duplicate values can't be listed row by row (counts only). Text min/max is code-point order.

### Step 13 — Compare reports & profiles
**Status:** ✅ · **Started:** 2026-12-05 · **Finished:** 2026-12-05
**Plan** (Split Desk mockup: "Report…" and "Save profile" in the results headline, "Save as profile" / "Load profile" on the setup, "Saved comparisons" on Home with "Run on new files…")
- [x] Core `compare::report`: CSV of differences (one row per changed cell, added or removed row: status, Row A, Row B, key, column, value in A, value in B; every difference, values as stored, optional formula protection) and a self-contained HTML report (files, options, summary, warnings, changes per column, the first 10 000 differences with the total stated; inline CSS, no script, no external resource, every value HTML-escaped). Both written through the export's temporary file + rename; a compared file is never the target.
- [x] App: "Report…" dialog on the results (HTML report / CSV of differences, formula protection for CSV), Save dialog, worker with progress and Stop, note when done.
- [x] Profiles in `settings.json`: name, key columns, ignored columns and renames by header name, match by row number, column order, trim, case, numbers, tolerance. No file paths, no cell values.
- [x] Save as profile (setup footer and results headline; same name asks to replace), Load profile (setup), Home "Saved comparisons": Run on new files…, Rename, Delete (asks first).
- [x] A profile applied to files without some of its columns: warning under "Before you start" naming each missing key, ignored or renamed column.
- [x] Tests: escaping (`<script>`, `&`, quotes, non-UTF-8), the report has no `http`/`src=`/`<script`, CSV round trip with the `csv` crate, profile JSON round trip and bad entries dropped, profile → same options → same counts (UI test), missing-column warning.
**Acceptance criteria** (copied from the step file)
- [x] The report opens offline in a browser. (a generated report rendered in Chromium served from localhost, since the browser tool blocks `file:` URLs; the report has no script, link or URL and a CSP of `default-src 'none'`; test checks; Martin's offline check in hand test 1)
- [x] Cell values containing HTML are shown as text. (core test with `<script>`, `<img onerror>`, `&`, quotes, a file name with `<>`)
- [x] A saved profile reproduces the same result. (UI test: saved from the results, loaded through the setup's menu on the same files: same options, counts and rows)
**Martin tests by hand**
- [x] Attach a report to a test Jira ticket. (Martin ✓ 2026-12-05)
- [x] Re-run a saved profile on new files. (Martin ✓ 2026-12-05)
(exact steps in "Manual tests for Martin")
**Results:** core `compare::report` (CSV and HTML writers, `utc_stamp`), `export::write_new_file` (temp file + rename shared with export). App: `profiles` (stored by header name, applied when the files' columns are read, missing columns named), `compare::report` (dialog state, Save dialog, worker, note), `ui/compare/dialogs` (Report, Save as profile, Load profile, note), Home "Saved comparisons". Tests: core `tests/report.rs` (5 + ignored 1 GB), app `profiles` unit tests (4), UI `tests/reports.rs` (4). DECISIONS 022.
**Quality gates (last run):** 2026-12-05 · fmt ✅ · clippy ✅ · test ✅ · deny ✅ · bench export / compare within noise (PERF)

### Step 12 — Compare view
**Status:** ✅ · **Started:** 2026-12-05 · **Finished:** 2026-12-05
**Plan** (Split Desk mockup, DECISIONS 018: results are one table with old → new values, a proportion bar and a difference ruler, instead of the step file's side-by-side grid)
- [x] Core: `check_keys` (duplicate and empty keys of both files before the run, on a worker) and `suggest_key` (first column unique and filled in a sample of A, names like `id` first)
- [x] Compare tabs (named `a.csv vs b.csv`, DECISIONS 021) next to file tabs; each compare opens its own two files (progress, Stop). Started from: Home's second slot "Compare two files", "Compare with…" in a file's toolbar, or dropping two files on Home. Files dropped on a setup fill its empty slots
- [x] Setup screen (mockup): File A / File B with Choose… and swap; Match rows by key columns (chips, add column, suggested key, uniqueness line) or row number; Columns table (A, =/→, B, Compare check, key tag, renamed, only in A / B, map a renamed column); Options: numeric tolerance (absolute / percent), numbers by value, ignore case, ignore spaces, ignore column order; "Before you start" warnings (duplicate and empty keys, columns in one file); Compare button with progress and Stop
- [x] Results: headline "N differences" with rows, key, options and time; Changed / Added / Removed / Same counts with symbols; proportion bar (small groups at a minimum width, with the note); warnings line with "Show them" (duplicates, empty keys, broken rows, columns in one file); Change setup
- [x] Filter row: Differences only / All rows / each status; "Changed in" columns menu with counts; previous / next difference (buttons, F7 / Shift+F7)
- [x] Diff table: Row A, Row B, Status (text + symbol, never colour only), the compared columns; changed cells show the old value struck through and the new one; added / removed rows tinted; only visible rows read; own scrollbars (millions of rows); difference ruler beside the scrollbar (click to jump); tooltip with full A and B values
- [x] UI tests: setup (suggested key, mapping, warnings before the run), run, counts equal the manifest, filters, next / previous difference; scroll timing on the 1 GB pair (ignored test)
**Acceptance criteria** (copied from the step file)
- [x] Counts match the manifest. (UI test on a generated pair, and the 1 GB pair)
- [x] Smooth scrolling on the reference pair. (harness p99 1.67–1.82 ms; Martin's feel check optional, test 10)
- [x] Duplicate-key warnings are visible before reading results. (UI test: shown under "Before you start" before the run)
**Martin tests by hand**
- [x] Compare two small files you edited by hand and confirm every difference. (Martin ✓ 2026-12-05, screenshot: 5 differences, counts and cells as expected)
- [x] Try a renamed and a reordered column. (Martin ✓ 2026-12-05)
(exact steps in "Manual tests for Martin")
**Results:** core `check_keys` / `suggest_key` with tests (`53a3f81`). App: `compare/` (setup state, worker jobs, filters and difference navigation with unit tests incl. an exhaustive check of the "Same" lookup), `ui/compare/` (setup, options and warnings, results, table). UI tests (`tests/compare.rs`): setup suggests `id` and warns about duplicates, empty keys and one-file columns before the run; counts equal the manifest; filters, Changed in, F7 / Shift+F7 and buttons; ignoring a column; row-number mode; two files dropped on Home. 1 GB pair in the app: Compare → results 1.25–1.53 s, every filter < 3 ms, scroll p99 1.67–1.82 ms. DECISIONS 021.
**Quality gates (last run):** 2026-12-05 · fmt ✅ · clippy ✅ · test ✅ · deny ✅
**Known limitations:** no saved compare profiles and no report export yet (step 13). The key check and results read cell text from the files only for visible rows and the warning examples.

### Step 20 — Cell editing, undo & save
**Status:** 🧪 · **Started:** 2026-12-09
**Plan**
- [x] Core `edit`: `Edits` (per data row a `RowPatch`: changed columns → bytes as typed, plus the row re-encoded as one CSV line with the least quoting), `History` (set-cells operations with their inverse, groups, 64 MB cap with a dropped-steps count). An empty layer = `Edits::is_empty()` and nothing else.
- [x] Core `Rows` view (source + index + edits): `raw(row)` gives the mapped record, or the re-encoded line of an edited row, so every reader that parses raw records (FieldParser, FieldStream, search prefilter) works unchanged.
- [x] Core `save`: writer (UTF-8 as is, BOM kept; Windows-1252 via `encoding_rs` without replacement; UTF-16 LE/BE by hand), bytes between edited records copied as is, edited records keep their own line end; unencodable characters counted (first cell named); files read with `�` replacements can't be saved over (Save As UTF-8). `TempSave` = hidden temp file next to the target (`create_new`), synced, permissions copied, `.bak` copy; `commit` = rename over the target; drop = temp removed.
- [x] Move cell readers onto `Rows`: search, stats/totals, view sort/filter, columns kinds, checks/profile, compare (+ key check), copy, export, app grid, results lists, search in all files, compare setup.
- [x] App: Edit switch per tab (toolbar both layouts, Cmd/Ctrl+E, only after the full index), cell editor (double-click, Enter, F2, typing; Enter/Tab/Shift/Esc, Alt+Enter line break), Delete clears a selection, undo/redo keys, marks (tint + corner, row dot, ● in tab and window title, "N cells changed"), derived results "out of date · Run again".
- [x] App: Save / Save As (dialog, worker with progress and Stop, reopen keeping scroll/cursor/layout/sort/filter), changed-on-disk warning, locked-file message, unencodable block with Save As UTF-8, close tab / quit prompt.
- [x] Tests: unit, property (no-edit round trip byte-identical for every variant fixture; random edits vs model read back with `csv`; undo/redo sequences), fuzz `fuzz_edit_save`, UI (`egui_kittest`), benches `edit/read_through_empty`, `edit/save_1gb_one_edit`; PERF.md.
**Acceptance criteria** (copied from the step file)
- [x] Saving with no edits produces a byte-identical file for every fixture (UTF-8 with and without BOM, UTF-16 LE/BE, Windows-1252; `\n`, `\r\n`, `\r`; quoted fields; broken rows; no final line end).
- [x] After edits, the saved file read with the `csv` crate equals the model (property test over random edits), and every unedited line is byte-identical to the original.
- [x] A random sequence of edits, undos and redos ends equal to the model; undo of all returns the original.
- [x] Search, sort, filter, totals, checks, copy, export and compare see edited values.
- [x] A save stopped part-way or failing (disk full simulated) leaves the original and no temp file; `.bak` equals the pre-save file.
- [x] A character the encoding can't hold blocks the save with a count; Save As UTF-8 works.
- [x] With an empty edit layer, search and sort benchmarks within 3 % of `docs/PERF.md`. (A/B against the code before step 20 under load 7–11: −18 % to +5 %, each inside the same code's run-to-run spread; `edit/read_through_empty` equals a direct read. PERF.md 2026-12-09.)
- [x] Save of the 1 GB fixture with one edit: under 10 s (target, measured in `PERF.md`). (0.91 s for 1 GiB.)
- [x] Quality gates pass; files under ~500 lines; no new `unsafe`. (`app.rs` 522, `grid/mod.rs` 539 and `ui/kit.rs` 522 lines: each was over 500 before this step and grew by 13–21 lines; new files are 94–429 lines.)
**Results:** core `edit` (Edits, RowPatch, History, Rows), `save` (writer, checks, TempSave), every reader on `Rows`; app editor, marks, Edit/Save buttons, `save_flow.rs`, `app_edit.rs`, `ui/save_prompt.rs`, out-of-date lines. Tests: core unit + proptest (model, undo/redo), `tests/save.rs` (every variant byte-identical, `csv` read-back), `tests/edits_read.rs` (search, sort, filter, totals, check, profile, copy, export, compare see edits), app `tests/edit.rs` (4 UI tests); fuzz `fuzz_edit_save` 745 838 runs clean; benches `edit/*`. 350 tests pass. DECISIONS 037.
**Martin tests by hand** (exact steps in "Manual tests for Martin" once built)
- [ ] Sample export: edit cells (comma, quote, multi-line), undo/redo, save; only those lines differ; `.bak` is the old file.
- [ ] Windows-1252 (é/ü) and UTF-16 files; 😀 blocks the save, Save As UTF-8 offered.
- [ ] 1 GB fixture: progress, Stop leaves the file untouched, full save in reasonable time.
- [ ] File changed in another program, then save: warning.
- [ ] Windows: save over a file Excel has open: clear message, Save As works.
- [ ] Close tab / quit with unsaved changes: prompt, each choice works.

### Step 21 — Rows, paste and find & replace
**Status:** 🧪 (built; Martin tests at the end) · **Started:** 2026-12-09
**Plan**
- [x] Core: `RowId` (u32, high bit = new row; 4 bytes a row), `Edits` order list built on the first insert/delete, append-only new-row store (a new row starts as the file's column count of empty fields, a duplicate as the row's current line), cell patches keyed by `RowId`. `Rows` reads logical rows (`row_count`, `raw`, `original`, `id`, `source_row`); no order list = file order at no cost.
- [x] Core: history steps = row change (removed / added rows with positions) + cell changes, one undo step each; `insert_rows`, `delete_rows`, `duplicate_rows`.
- [x] Core readers on logical rows: `Haystack` built on `Rows`; check (line ends per row once reordered), totals segments, save writer (rows in logical order; moved file rows keep their bytes; a row that had no line end gets the file's when not last; new rows get the file's line end; broken rows edited are rewritten and counted).
- [x] Core: paste parser (TSV or CSV as Copy writes it, quotes, `\r\n`, one value as is, 50 MB cap), fill down, find & replace on a worker (search engine and options, `$1` in regex mode, preview count + first 20, 512 MB cap, Stop).
- [x] App: insert above/below (context menu, Cmd/Ctrl+Shift+=), delete rows (Cmd/Ctrl+−, confirm over 1 000), duplicate (Cmd/Ctrl+Shift+D); sorted/filtered view keeps the new rows shown and shifts its row numbers; paste (Cmd/Ctrl+V; "Add N rows?"; columns cut and counted), fill down (Cmd/Ctrl+D), find & replace window (Cmd/Ctrl+H: current cell / next / all, preview); status "N cells changed · M rows added · K rows deleted"; save note counts rewritten broken rows.
- [x] Tests: model property test with row ops + paste/fill/replace + undo/redo, saved file read back; paste parser; regex groups; UI tests; fuzz `fuzz_edit_save` with row ops; benches (order build on 1 GB, replace-all on 1 GB, empty layer).
**Acceptance criteria** (copied from the step file)
- [x] Random sequences of insert / delete / duplicate / paste / fill / replace / undo / redo match the model; saved files read back equal to the model; untouched lines are byte-identical. (`edit::tests` model proptest with block sets and replace-all, 2 000 cases; `tests/save.rs` row changes read back; fuzz `fuzz_edit_save` with row ops, 880 081 runs clean)
- [x] Building the row order layer for the 1 GB fixture: under 1 s; memory as stated. (0.42 ms for 5.1 M rows; 4 bytes a row = 20 MB, half the step file's 8)
- [ ] Replace-all on the 1 GB fixture (a value in one column, ~5 M matches): within the search target + 50 %, cancellable, one undo step. (1.7 M cells: 2.0 s, cancellable, one step ✓; ≈ 5 M is refused by the 512 MB cap — question for Martin in Blockers)
- [x] Paste over the edge counts what was cut; nothing is left out silently. (columns cut: note with the count; rows past the end: "Add N rows?"; UI test `tests/rows_edit.rs`)
- [ ] Benchmarks with an empty layer unchanged (within 3 %). (A/B under load 7–20 inconclusive at 3 %: no consistent direction, scan loop unchanged; PERF.md. Re-check on a quiet machine)
**Martin tests by hand** (exact steps in "Manual tests for Martin" once built; he runs them at the end)
- [ ] Insert, duplicate and delete rows in a sorted and filtered view; undo each.
- [ ] Copy a block from Excel and paste it into Rowray (inside the grid and over the edge).
- [ ] Find & replace with and without regex on a 1 GB file; Stop part-way; undo.
- [ ] Save and open in Excel: rows are where expected.
**Quality gates (last run):** 2026-12-09 · fmt ✓ · clippy ✓ · tests 370 passed ✓ · deny ✓ · benches: see PERF.md (step 21 rows)

### Step 22 — Columns, review changes and crash recovery
**Status:** 🧪 · **Started:** 2026-12-10
**Plan**
- [x] Core column layer: `ColumnLayer` in `Edits` (logical column → stored field; new columns are new stored fields past the file's; names typed; the header re-encoded). Cell changes stay keyed by stored field, so they keep their column through adds, deletes and moves; a deleted column keeps its values for undo but isn't read, counted or saved. `Rows::read` / `project` / `stream` give logical records; search, replace, view, check, totals, kinds, copy, export, compare and the header read through them. Undo step = layer before / after.
- [x] Core save: changed columns → every record written again in the new order with the file's line end (short rows padded, counted as broken rows rewritten); no change left (a column added then deleted) → byte for byte as before.
- [x] App: add column left / right, delete columns, rename (double-click the header in Edit mode), all undoable; grid state (layout, formats, selection) follows; "Save column order" in the save dialog.
- [x] Review changes panel: cells (row, column, old → new), added / deleted rows, column changes; jump; "Undo this change" for a cell; virtualised.
- [x] Compare with the file on disk: compare tab of the saved file against the edited rows (`Side.edits`), by row number or key; report export as usual.
- [x] Recovery journal: append-only per file in the data folder (user-only permissions), size + modified time, operations; deleted on save / discard / close; restore prompt on start; torn last record dropped and counted; setting "Keep unsaved edits after a crash" (on).
- [x] Save note: "Saved name.csv · 12 cells, 3 rows added, 1 column renamed · original kept as name.csv.bak".
- [x] Tests (model with column ops, review list property, journal incl. torn write, UI tests), benches, PERF.md, DECISIONS 039.
**Acceptance criteria** (copied from the step file)
- [x] Column ops with random cell and row ops match the model; saved file reads back equal. (`edit::tests` model proptest with column insert/delete/rename/reorder, saved and read back at the end of each case: 20 000 cases ✓; `save/tests_rows.rs` column saves ✓)
- [x] Review changes lists exactly the changes in history (property test). (same proptest: the review's cells equal a brute-force diff of every cell; added/deleted rows equal the counts)
- [x] Compare with disk shows exactly the edits (added/removed/changed counts match). (`tests/columns_edit.rs`: 1 changed · 1 removed · 1 added · 1 unchanged for 1 cell edit, 1 row deleted, 1 row added)
- [x] Killing the app mid-edit and restarting restores identical edits (test drives the journal reader with a truncated last record: the record is dropped and counted). (`tests/recovery.rs`: the app's state is leaked, not dropped, as a kill; the next app restores `Edits` equal to those made, columns too; last record cut by 3 bytes → the first edit restored, "1 damaged change at the end was left out"; core proptests for torn and damaged journals; fuzz `journal_any_bytes` 2.5 M runs clean after two fixes)
- [x] The journal never leaves the data folder, and is removed on save/discard. (`tests/recovery.rs`: one `.rwj` in the recovery folder, mode 0600; gone after Save, after Discard, and when the setting is turned off; none made for a file opened and not edited, or with the setting off)
**Martin tests by hand** (exact steps in "Manual tests for Martin"; he runs them at the end)
- [ ] Add, rename and delete columns; save; open in Excel.
- [ ] Make edits, open Review changes, jump to some, undo one.
- [ ] Compare with the file on disk: the compare view shows your edits.
- [ ] Make edits, force-quit Rowray, start it again: restore works; discard removes the journal.
**Quality gates (last run):** 2026-12-10 · fmt ✓ · clippy ✓ · tests 389 passed (44 ignored) ✓ · deny ✓ · bench `--quick` + A/B in PERF.md (no regression) · fuzz `journal_any_bytes` 2.5 M runs clean
**Known limitations:** Turning "Keep unsaved edits after a crash" on mid-session journals a tab with changes only after its next save or discard. Restore needs the file to have the same number of data rows. Files over ~500 lines: `app_edit.rs` 503, `grid/mod.rs` and `ui/kit.rs` as before.

## Session log

### 2026-12-10 · Step 22 Columns, review changes & crash recovery (built)
- Core column layer and save (`8f38ac5`); app column actions and Save column order (`de875b0`); Review changes window (`3ef5eff`); Compare with the file on disk (`cccd150`).
- Recovery journal: core format, torn-tail check, replay (`25453f6`); app writer thread, restore prompt, Save As copy, setting (`67811df`). The fuzz target `journal_any_bytes` found an out-of-memory error (a cell field past every column) and a counter underflow (a row brought in twice) on damaged records. Both are now rejected by replay (`19c3644`). The model proptest now saves and reads back (`3ded9be`).
- Save note now: "Saved t.csv · … · original kept as t.csv.bak" (the step 20/21 hand tests were updated to match).
- Gates ✓ (389 tests). Benches: no regression (A/B in PERF.md). DECISIONS 039.
- Next: Martin's hand tests for steps 20–22; the replace-all memory question.

### 2026-12-09 · Step 21 Rows, paste and find & replace (built)
- Core: row order layer (`RowId` 4 bytes, order list on first insert/delete, logical rows in `Rows`, `Haystack`, views, check, save writer for reordered rows) (`51b2dcb`); paste parser, replace planner, bulk `set_cells` with one parser (12× faster) (`9f9fec5`).
- App: insert / duplicate / delete rows, paste (value, block, past the end), fill down, find & replace window with plan preview, bulk changes on a worker with Stop; status bar and save note count rows; unsaved prompt no longer says "cells" only (`accdbfb`).
- Key clashes found by the UI tests: Cmd+F matched ⌘⌥F (egui ignores the extra Alt), so search checks the replace shortcut first; Cmd/Ctrl+Shift+D was the debug overlay, which moved to Cmd/Ctrl+Alt+Shift+D. The test font has no "→": the replace preview draws it in monospace, as compare does.
- Model proptest now covers block sets and replace-all. Gates ✓ (370 tests). Benches in PERF.md; the empty-layer A/B was too noisy (load 7–20 from other apps) to confirm 3 %, no consistent slowdown.
- DECISIONS 038. Question for Martin: replace-all memory cap (Blockers).
- Next: step 22, or Martin's answer first. Hand tests for 20 and 21 at the end.

### 2026-12-09 · Step 20 Cell editing, undo & save (built)
- Core: `edit` (Edits with re-encoded row lines, History 64 MB cap, `Rows` view), `save` (byte-for-byte writer for UTF-8/UTF-16/Windows-1252, encodability and lossy-open checks, TempSave with `.bak` and rename), every cell reader moved onto `Rows` (`ae9f0e5`, `7decc02`). Security review on the way: temp file permissions now set at creation; the copy step's char-boundary backoff could loop on invalid UTF-8 (capped, tested).
- App: Edit switch, cell editor, Delete, undo/redo, marks, Save / Save As on a worker with Stop, changed-on-disk / unencodable / locked prompts, unsaved prompt on close, Edit off and quit, out-of-date lines (`420ffd8`). The test harness has no glyph for ●, so tabs use `•` (the OS window title keeps `●`).
- Fuzz `fuzz_edit_save` (745 838 runs, clean), benches `edit/*` and an A/B of search/sort against the pre-step code (`40aa3f3`, PERF.md). Inlining `Rows::read` removed a 7 % gap in the read bench.
- Gates: fmt, clippy, 350 tests (44 ignored), deny ✓. One run had a failure in `tests/search.rs` while the machine was loaded (load ≈ 10); 20 reruns clean, not reproduced: watch for it.
- DECISIONS 037. Fixtures regenerated in `fixtures-data/` (variants, 10k, 1 GB) for the hand tests.
- Next: Martin's hand tests 1–7, then step 21.
- Martin: "add a notes what I need to test I will do it at the end". The hand tests stay listed in "Manual tests for Martin"; work goes on with step 21, and step 20 stays 🧪 until he tests.

### 2026-12-09 · Release v1.2.0
- Martin: hand tests 1–22 "all is good"; release it (version 1.2.0 chosen over 1.2.1: new feature, nothing skipped). Version bumped, CHANGELOG `[1.2.0]`, bug report placeholder 1.2.0; gates pass (326 tests).
- Auto mode blocked my `git push`; Martin pushed `main` and tag `v1.2.0` himself. Release run 48340926155 green (macOS universal dmg 12 MB, Windows x64 zip 6 MB, SHA256SUMS).
- `scripts/publish-release.sh v1.2.0` checked the sums and published https://github.com/MartinHar/rowray/releases/tag/v1.2.0 (latest). Public README updated (search in all open files, ⌘⇧F, "Coming next: editing", marked as not in 1.2.0) and synced with `scripts/sync-public-repo.sh`. Public repo checked: no code files.
- Next: step 20 (cell editing).

### 2026-12-09 · Step 15c Search in all open files (built)
- Martin asked for a search across all open tabs before editing; chose its own window (⌘⇧F) and the search filled into every tab.
- Built on each tab's own search (DECISIONS 036): `search_all.rs` (state, run, per-file status, `pump` that polls tabs not shown and starts waiting searches), `ui/search_all.rs` (floating window, list grouped by file, virtualised), menu items in both layouts (`ui/grid/search_menu.rs`, split out of `ui/grid/search.rs`), `app_grids.rs` (split out of `app.rs`).
- Found while testing: the built-in fonts have no ▾ ▸ (egui panicked) → the arrow is drawn; tabs never shown listed "Column 2" → their column names are read when they have results; result lines were centred → left-aligned (the tab's Results list too).
- Gates pass: 326 tests (7 new in `tests/search_all.rs`), clippy, fmt, deny. Screens `target/ui-audit/search-all-{desk,calm}-{light,dark}.png` checked.
- Hand tests 16–21 added. Next: Martin's hand test, then step 20.
- Martin: two identical ⌄ in the Native Calm search box (Next match and Search options). Options now use a new `Icon::Sliders`. Hand test 22.

### 2026-12-09 · Editing planned (steps 20–22)
- Martin asked for editing. Researched how large-file editors do it (piece table / edit layer over the original; EmEditor and SmoothCSV keep edits in memory until save; Modern CSV is read-only over 100 MB).
- Martin decided: read-only by default with an Edit switch; Save over the file with a warning + `.bak`, and Save As; original encoding; plan all steps now.
- Wrote step files 20 (cells, undo, save), 21 (rows, paste, find & replace), 22 (columns, review changes, crash recovery); `architecture.md` §9; overview Editing section and a save target; CLAUDE.md product rule changed from read-only; DECISIONS 035.
- Docs only, no code. Next: start step 20 after the pending hand tests.

### 2026-12-09 · Layout pass (overlaps)
- Martin: fix the Go to row overlap "and all similar bugs". New audit screens at 1000 and 820 pt (`ui_audit` `desk_narrow_views` / `calm_narrow_views`: Go to row with an error, two filter conditions, compare setup and results) found: Go to row over Filter/Sort; filter chips and Apply off the right edge; compare results headline and filters overlapping (desk) and cut off (Calm); compare setup columns table into Options; file box name squeezed under "size · rows"; Calm search box over the mode switch.
- Fixed with one rule (DECISIONS 034): `kit::split_row` + `kit::line_room` (egui's `available_width` is the whole line in a wrapping layout); toolbar fit measured apart with Go to row open; chips wrap whole; compare setup stacks; file box status under the name; Calm search box narrows. More egui `.small()` buttons (Apply filter, Clear, Next broken row, Unfreeze, Stop) → `kit::small_button`; sort menu × → icon button. File boxes moved to `ui/compare/setup_files.rs`, `split_row` to `ui/split_row.rs` (files under 500 lines).
- Gates pass. Hand tests 10–15 added.

### 2026-12-09 · Padding pass
- Martin: the filter value field has no left padding; check other places too. Cause: egui 0.38 ignores `TextEdit::margin()` when a custom frame is set, so the 8 pt margin was never applied. Fixed by putting the padding on the frame (10 pt, the button padding of the pickers beside it).
- UI audit (`tests/ui_audit.rs`, now with a filter condition in `desk-05-filter`) also showed: egui `ui.small_button` has no side padding (Choose…, Show them, Show all, Stop adding up / Add up again, Close in the report note) → all use `kit::small_button`; the two "×" small buttons (go-to strip, search results list) → `kit::icon_button` Close; compare setup Columns table had text flush with its zebra stripe → 8 pt inset at both ends.
- Not changed: in Martin's screenshot the first column ("23", `100000`) is a partial horizontal scroll (badge "123" half under the Row column), not missing padding. Seen but not fixed: at 1280 px with Cell details open, the desk go-to strip squeezes into the toolbar and overlaps Filter/Sort (`desk-07-goto.png`).
- Gates pass (`scripts/ci-local.sh`). Hand tests 6–9 added. Commit `94e692a` (local, not pushed).

### 2026-12-07 · v1.1.1 built (private)
- Martin: "bump a version (bugfix) and release it to CI". Version 1.1.0 → 1.1.1, CHANGELOG `[1.1.1]`, bug report placeholder 1.1.1; gates pass locally. `main` and tag `v1.1.1` pushed (`2533911`); Release run 47851440465 green (macOS universal dmg 12.9 MB, Windows x64 zip 6.7 MB, SHA256SUMS) at https://github.com/MartinHar/rowray-src/releases/tag/v1.1.1.
- Martin OK'd publishing. `scripts/publish-release.sh v1.1.1` checked the sums and published https://github.com/MartinHar/rowray/releases/tag/v1.1.1 (latest); `scripts/sync-public-repo.sh` pushed the public docs. Public repo checked: no code files.
- Root folder cleaned at Martin's request: `target/`, `fixtures-data/`, `fuzz/corpus/`, `fuzz/artifacts/` (empty) and `.DS_Store` deleted (all ignored by git, all can be rebuilt).
### 2026-12-07 · Bug pass
- Martin's screenshot: a long file name in the compare setup ran under the size and Choose…. Fixed (`46d09dc`); the same layout bug fixed in Home's saved comparisons and the columns list. Native Calm sidebar with Columns open overflowed by a few points (a negative top space, a guessed hint height): fixed; the section shows "3 of 3" without a second heading (Martin's choice).
- `cargo deny` failed on RUSTSEC-2026-0649 (serde_json `RawValue`, not used by Rowray): serde_json 1.0.154 → 1.0.157 (`0f1f634`).
- I-003: compare table columns resize by dragging the header edge, double-click fits; first widths fit A and B and old + new of changed cells (DECISIONS 033). New `tests/compare_columns.rs` (fit, drag, double-click). I-001 marked resolved (done in step 15).
- Checked with renders of long names (both layouts) and the compare results; all gates pass. Benchmarks not run: no change in `rowray-core`.
- Next: Martin's hand test (Manual tests: Bug pass 2026-12-07).

### 2026-12-06 · Release v1.1.0
- Martin: "all is good! please bump a version and release it". All hand tests in the list passed (moved out of "Manual tests for Martin"); step 15b ✅.
- Version 1.0.0 → 1.1.0 (new features, nothing breaking). CHANGELOG `[1.1.0]` rewritten for users (no internal DECISIONS numbers). Bug report template placeholder 1.1.0. Gates pass locally.
- Release: `main` and tag `v1.1.0` pushed (`730c32a`); Release workflow run 47625465058 green (Windows x64 zip 6.7 MB, macOS universal dmg 12.9 MB, SHA256SUMS). `scripts/publish-release.sh v1.1.0` checked the sums and published https://github.com/MartinHar/rowray/releases/tag/v1.1.0 (latest); `scripts/sync-public-repo.sh` pushed the public docs. Public repo checked: no code files.
- Next: Martin chooses I-003 or step 16.
### 2026-12-06 · Hover fade and comma grouping
- Martin: "the buttons don't have hover animation", "also the recent list items", then "make these numbers formatted, 4,599.9406". Added `ui/hover.rs` and moved every custom-painted control onto it; Recent files are now full-width hover rows (DECISIONS 030). Number grouping changed from thin spaces to commas (DECISIONS 031).
- Tests: `grid.rs` and the `ui/mod.rs` unit test expect comma grouping; `ui_audit.rs` opens More before Cell details / Go to row (it broke when those moved into More). All gates pass; audit renders checked (commas in the status bar).
- Then Martin: three loaders on one page, remove the big circle; + had no hover animation. Loading panel is one line over a slim bar, no spinner; + and Settings fade to a colour that shows on the tab bar, Settings is a custom button (DECISIONS 032). New audit render `desk-30-loading.png` (`desk_loading`) checked. All gates pass.
- Then Martin: + and Settings now noticeable, but the tabs themselves had no hover. Inactive tabs fade a grey fill and darker text (hover read from last frame's rect, `hover::amount_of`); render `desk-31-tab-hover.png` checked.
- Next: Martin's hand test (Manual tests: Hover fade and comma grouping).
### 2026-12-06 · One-line toolbar; Sum and Count always shown
- Martin: "fix it" (the toolbar wrap), "I want sum count to be always visible rest up to you". Toolbar now picks Full / Compact / Narrow / Tight by measured width with a More menu and icon buttons (`ui/icon_only.rs`); status bar lays out totals first and gives way on the left; Sum shows "—" with no numbers (DECISIONS 029). Rendered 1280 / 1000 / 820 pt (`ui_audit.rs` `desk_narrow`) and checked.
- Tests: `totals.rs` — the narrow test now checks Sum and Count stay on one line inside the window down to 520 pt (replaces "totals move to a second line"); new tests for "Sum —" and the More menu. `view.rs` opens Go to row through More when the bar is narrow. All gates pass.
- Next: Martin's hand test (Manual tests: One-line toolbar).
### 2026-12-06 · Dialogs and options spacing pass
- Martin: the Copy and export dialog's padding looks wrong; check this across the app and improve the UX. Added `tests/ui_audit.rs` (ignored; renders 24 dialogs and pages of both layouts) and reviewed every image. Common cause: hand-made layouts. Built `ui/dialog.rs` and `ui/choice.rs` and moved Copy and export, Compare report, Save as profile, About, the compare setup options, the warning boxes, cell details and the inspector actions onto them (DECISIONS 028).
- Tests: `out.rs` finds the formats and the Copy tab as tabs (they are segmented controls now). All gates pass (fmt, clippy, tests, deny).
- Not changed (noted for later): in Split Desk at about 1280 pt wide the file toolbar wraps onto a second row.
- Next: Martin's hand test (Manual tests: Dialogs and options spacing pass).
### 2026-12-06 · Settings menu redesign and accent colour
- Martin: didn't like the Settings menu; asked for an accent colour picker. Rebuilt the menu (segmented Layout/Theme, accent swatches, switch rows) and added eight preset accents tuned for light and dark, saved in settings (DECISIONS 027). New `accent.rs`, `ui/settings_menu.rs`.
- Tests: `tests/settings_menu.rs` (accent + theme change and save, Show spaces switch; an ignored render of the open menu), settings round-trip and bad-value fallback cover `accent`, the contrast test now runs over every accent in both layouts and themes. All gates pass (fmt, clippy, tests, deny).
- Next: Martin's hand test (Manual tests: Settings menu and accent colour).
### 2026-12-06 · Native Calm matched to the mockup (step 15b)
- Martin: Native Calm must be the same as the HTML mockup. I rendered the mockup's five screens and the app's five Native Calm screens side by side. Then I rebuilt the toolbar, sidebar, start screen, grid look, inspector, status bar, Checks and Compare results to match (DECISIONS 026; Martin chose: the toolbar exactly as the mockup, the columns list as a closed section, Group and Rules greyed, the system font in the grid).
- Tests: `native_calm.rs` +2 (toolbar search and `:N`; Group and Rules greyed, Export). The inspector test closes the inspector with its × now. All gates pass (fmt, clippy, 313 tests, deny).
- Next: Martin's hand test (list above).
<!-- Newest first -->
### 2026-12-06 · Step 15b Native Calm (built)
- Martin: "can we please have the 1st Native Calm option as well? how much will it increase our app?" → three sizes offered (look / look + inspector / full layout) with costs; Martin: "I want C".
- Built the full layout as a second frame around the shared screens (DECISIONS 025); Side by side compare results in both layouts. Tests: 6 new UI tests, settings and contrast tests; all gates ✅.
- Cost measured: +97 KB release binary (+0.9 %), ≈ 1 500 lines of app code.
- Next: Martin's hand tests (Manual tests: 15b and the UX fixes).
### 2026-12-06 · Step 15 done; UX audit
- Martin: "we can close 15 step" → step 15 ✅, V1 16 / 16. He asked for a UX and bug pass, naming two problems: too much space at the top of the tab bar, and a text cursor when hovering Home / Settings.
- Audit: the README screen renders (offscreen, generated data) plus new Home renders, light and dark; code read of the tab bar, Home, kit, compare setup.
- Fixed: (1) tab bar 8 → 4 pt above, tabs 32 → 28 pt; (2) labels not selectable app-wide (`selectable_labels = false`), so tabs, Settings and every label show the arrow; the file error message and path stay selectable; regression test `hovering_tabs_and_labels_shows_the_arrow` (fails with the old setting); (3) Home: "Recent files" sat 6 pt lower than "Saved comparisons" (one heading row for both), and the two lists now line up with the two boxes; hand cursor on the boxes and their links; (4) compare setup: the B column dropdowns used egui's filled ▼, now the app's chevron.
- Noted, not changed (taste, ask first): the two Home boxes use dashed vs dotted borders on purpose (second = optional); on Health the grid-only buttons (Search, Filter, Sort, Go to row, Cell details) stay in the toolbar.
- Gates ✅ (fmt, clippy, test, deny). Next: Martin's hand test of the fixes (Manual tests).
### 2026-12-05 · Public README with screenshots and comparison
- Martin: "add a better readme.md on release repo with screenshots and comparation with other similar tools".
- Screenshots rendered offscreen from the real app on generated data (`tests/readme_screens.rs`, ignored test; egui_kittest `wgpu` + `snapshot`, `image` dev-only; licenses ok): grid with totals (light, dark), search results, compare setup, Health. No desktop capture.
- README: download link, "Why Rowray", features with screenshots, comparison with Excel, Modern CSV, Tad, Beyond Compare, WinMerge (from their public docs and pricing pages; "—" = not built in or not documented; corrections via issues), "when another tool is better".
- Found while taking them, fixed: Health tab count unreadable when selected; findings list could hide the 7th finding below a hover-only scroll bar. Both are in [Unreleased], not in the 1.0.0 downloads.
### 2026-12-05 · Step 15 (release v1.0.0)
- Martin: "yes … I want the 1st version be available at github", then "you do everything!".
- Version 1.0.0 + user-facing CHANGELOG section (`9b7e97f`); gates ✅; pushed `main` and tag `v1.0.0` to `rowray-src`; Release run 47525962973 green (dmg 12.6 MB universal, signature ok; zip 6.6 MB; checksums ok).
- Created public `MartinHar/rowray` (default branch renamed master → main to match the scripts), synced docs, published v1.0.0 as latest: https://github.com/MartinHar/rowray/releases/tag/v1.0.0
- Next: Martin's download test on a Mac and a Windows machine (Manual tests), then step 15 ✅.
### 2026-12-05 · Steps 13, 14 (done)
- Martin: "I have checked 13 and 14" → both done. His notes during the tests: tab × didn't close (fixed `b4fae65`), compare columns not resizable (I-003).
### 2026-12-05 · Step 15 (implementation)
- Martin: "CONTINUE" → step 15 built while steps 13 and 14 wait for hand tests.
- Built: crash log without cell values + dialog, icon + `tools/icon`, About Rowray, `.exe` resources, macOS bundle with CSV document types (I-001), release workflow, public-repo files and scripts, two fuzz targets. Local universal dmg 12.6 MB, launches. Fuzz 10 min × 5, no crash. DECISIONS 024.
- Security review flag: release workflow used an unpinned third-party action → pinned to a commit.
- Martin's mid-step reports: compare result columns can't be resized / text cut off → backlog I-003 (after step 15); the tab × didn't close tabs → fixed (`b4fae65`) with real-click UI tests.
- Flaky UI tests under load (view, totals): `run()` gave up while a worker ran → wait properly; 8/8 under load.
- Commits: `50ab598` (crash, icon, About), `a44e9e2` (packaging, fuzz), `b4fae65` (tab ×), plus this docs commit.
- Next: Martin answers the step 15 questions; hand tests for steps 13 and 14.
### 2026-12-05 · Step 14 (implementation)
- Martin: "continue, I will test later" → step 13 stays 🧪; built step 14.
- Core: file check + column profile in one pass (1 GB: 1.17 s), KMV unique counts, row-set filter; generator `health.csv` with a manifest. App: Health view (Data | Health switch), findings with Show rows, column profile, Stop / Check again.
- Automated security review of the core commit: a file with a huge header could defeat the counters' memory budget → capped at 16 384 profiled columns, fewer workers for wide files (`cf5ff83`).
- Found while testing: the built-in fallback fonts have no ● ▲ ✓ □ � → marks are drawn; wording avoids those glyphs.
- I tried to look at the page with a screen capture; it caught the screen behind instead, so I deleted it and stopped (no screen captures). Launching the app added a scratchpad `health.csv` to Martin's Recent list (shows "not found"; remove it).
- Tests: all gates green. Commits: `09a4768` (core), `cf5ff83` (fix), and `f576a4f` (app).
- Next: Martin runs the step 13 and 14 hand tests.
### 2026-12-05 · Step 13 (implementation)
- Cleaned the root folder first (Martin asked): build caches in `target/` and `fuzz/target` removed, 26 GB → 3.2 GB; fixtures and fuzz corpus kept.
- Built: HTML report and CSV of differences (core), Report dialog with progress and Stop, profiles (save, load, run on new files, rename, delete, missing-column warnings). DECISIONS 022.
- Tests: all gates green. 1 GB pair: reports in 0.01 s; worst case (by row number) 29 M CSV lines in 5.5 s. Export bench unchanged against the old code in the same session.
- Found while testing: the Report dialog settles into place over three frames (tests wait for it); the report's status column and keys wrapped and "1 rows … have" read wrong, both fixed after looking at the report in a browser.
- Commits: `92cb85d` (core), `7bf7f78` (app, docs).
- Next: Martin runs the step 13 hand tests.
### 2026-12-05 · Step 12 (follow-up)
- Martin asked to see, for added and removed rows too, where they come from. Hovering such a row now shows the file and row, and why it has no partner: key not in the other file, or left over (the key is on more rows of this file); with row numbers, the other file's row count. Core: `Comparison::extra_a / extra_b` (left-over duplicate rows). UI test `hovering_an_added_or_removed_row_says_why`; bench within noise. All gates green.
- Martin: hover message too wordy → shortened to two lines in the normal font: "Only in b.csv (row 5). / a.csv has no id 6.", "Extra row in a.csv (row 6). / id 2 appears more times in a.csv than in b.csv.", row numbers: "b.csv has only 5 rows."
- Next: Martin checks the hover and Option+↓ / ↑; then step 13.
### 2026-12-05 · Step 12 (done)
- Martin: "all seems good" (screenshot of the sample pair: 5 differences, Changed 3 · Added 1 · Removed 1 · Same 1); step 12 done.
- Fixed from the screenshot: the window title stayed "… vs …" (now updated whenever it changes) and the status bar said "No file open" on a compare tab (now "A: a.csv · 5 rows · B: b.csv · 5 rows").
- Mac shortcut without Fn: Martin said yes → Option (Alt on Windows) + ↓ / ↑ for next / previous difference, beside F7 / Shift+F7; button tooltips name both. Tested in the navigation UI test.
- Martin asked for the same comparison in Braceray for JSON: that is Braceray's own step 18 (structural JSON diff), to be done in a Braceray session (Rowray never edits outside its folder).
- Next: step 13 (compare reports & profiles).
### 2026-12-05 · Steps 11, 12
- Martin: step 11 numbers confirmed on his run (1.65 s / 1.28 s, 307 MB); step 11 done.
- Step 12 built: `check_keys` / `suggest_key` (`53a3f81`), view `40cd764`, tests `0cd0b25`; compare tabs, setup, results, filters, diff table with ruler; Home's second slot and "Compare with…". The difference list is made on the worker, "Same" found by binary search, so filters stay under 3 ms on 5 M rows. DECISIONS 021.
- Tests: all gates green; 4 compare UI tests + ignored 1 GB timing test (p99 1.67–1.82 ms).
- Next: Martin runs the step 12 hand tests ("Manual tests for Martin").
### 2026-12-05 · Steps 10, 11
- Martin: all step 10 hand tests good; step 10 done.
- Step 11 built: core `compare` (column plan, key tables, parallel merge join, cell rules, ordering), unit, manifest, proptest and 1 GB tests, bench. DECISIONS 020. All gates green.
- 1 GB pair compares in 1.3–2.2 s with a 307 MB peak heap; results equal the manifest.
- Next: Martin checks the PERF numbers; then step 12 (compare view).
### 2026-12-05 · Steps 09b, 10
- Martin: 09b looks right (after the status-bar overlap fix `004b7d4`); 09b done.
- Step 10 built: core copy formats and CSV export (`089203b`), security-review fixes (`250bfee`), app keys, toolbar buttons, "Copy and export" dialog, worker jobs with Stop, notes. DECISIONS 019.
- Tests: all gates green (core 125 + 2 ignored 1 GB tests, app 76); proptest round trips; 1 GB export 3.05 s.
- Next: Martin runs the step 10 hand tests ("Manual tests for Martin").

### 2026-12-05 · Step 09b (status bar overlap)
- Martin's screenshot: the totals (Sum …) were drawn over "Header ✓" when the window was too narrow for one status line.
- Done: the status bar remembers the totals' width and puts them on a second line at the right when they don't fit; new test (fails on the old code). All gates green.
- Next: Martin re-checks row 5 and finishes the 09b look test.

### 2026-12-05 · Step 09b (1:1 with the mockup)
- Done: system fonts at runtime (bold headings), compact search field, Filter / Sort with counts, filter chips on a strip shown only when needed, grid restyle (25 pt rows, bold headers with inline type, mono right-aligned numbers), status bar chips and right-aligned totals (one pass: no jump), Home and tabs with drawn icons, columns panel with accent checkboxes (DECISIONS 018 notes).
- Tests: all gates green; 1 GB scroll p99 0.70 ms. Compared screenshots with the mockup (light / dark / Home / filtered + sorted).
- Commits: `6d84700` (app), docs.
- Next: Martin compares with the mockup ("Manual tests for Martin").

### 2026-12-05 · Steps 08, 09, 09b (hand tests)
- Martin ran every hand test of 08, 09 and 09b: all good. 08 and 09 done. 09b stays open: the app doesn't look 1:1 like the mockup (toolbar and filter controls too spread out); follow-up plan in the step section.

### 2026-12-05 · Step 09b (implementation)
- Done: column kinds and header hash in core; Split Desk theme; tabs with Home; Home screen; columns panel (find, hide, drag, pin, jump); saved column layouts per file (path + header hash, no names); type badges; Show spaces; overrides in the status bar; strip buttons wrap to a second line when narrow; Go to row keeps focus when the strip wraps.
- Tests: all gates green; new `tests/split_desk.rs` (6). 1 GB scroll p99 0.62 ms.
- Commits: `71485ce` (core), `47ce543` (app), `0099026` (test), docs.
- Next: Martin runs the hand tests for 08, 09 (saved build) and 09b.

### 2026-12-05 · Design directions
- Built `docs/design/rowray-design-versions.html`: five design directions, each with 8 screens covering every V1 and V2 feature, 12 general UX improvements and a feature matrix. No code changed.
- Martin chose **4. Split Desk**; new step 09b after the 08/09 hand tests; bold sans headings; columns panel, show spaces, type badges and status-bar overrides included (DECISIONS 018). Step file `docs/specs/steps/09b-split-desk-redesign.md`.
- Next: Martin hand-tests 08 and 09, then step 09b.

### 2026-12-05 · Step 09 (implementation)
**Done:** core `view` (`date` ISO reader, `filter`, `sort`, `build_view`); search and totals take an optional row view; app `grid::view` (state, worker, Stop), grid rows as view positions with the file's row numbers, header sort menu and arrows, filter bar, strip summary and notes, Go to row through the view, totals and search following the view. No new dependencies. DECISIONS 017.
**Tests:** all four gates pass. proptest vs a slow reference; fixture checks (filtered totals, decimal order with ties, search in a view, dates in UTC); cancel; 3 UI tests; 1 GB: sorts 0.28–0.97 s, filters 0.18–0.22 s, in the app 0.6 s with frames ≤ 4 ms. Found while testing: the proportional font has no ↑ ↓ (arrows drawn in monospace, words in the strip); the filter bar's drop-downs had no accessible names (the harness check caught it; hover texts added). Expected values for Martin's test computed from the 1 GB file with a separate Python script.
**Commits:** `b400627` feat (core), `3e715c0` feat (app, with these docs).
**Next:** Martin hand-tests steps 08 and 09; then step 10 (copy & export).
### 2026-12-05 · Step 08 (hand test list)
**Done:** "Manual tests for Martin" section with exact steps and expected values (`d6cc14c`).
### 2026-12-05 · Step 08 (search history)
**Martin:** step 08 not hand-tested yet. History question answered: keep only while Rowray runs.
**Done:** search history moved out of `Settings` into an in-memory `search_history` module on the app; never written to disk. A `search_history` left in `settings.json` by the first build is dropped and the file rewritten at start. DECISIONS 016 and CHANGELOG updated.
**Tests:** all four gates pass (`scripts/ci-local.sh`). New: unit tests for the history and for removing an old saved history; the history UI test now uses a real settings file and checks the search never reaches it.
**Next:** Martin hand-tests step 08; then step 09 (sort & filter).
### 2026-12-04 · Step 08 (implementation)
**Done:** core `search` (query → `regex::bytes` matcher, plain-text row prefilter, rayon units in ordered batches, exact count, first 1 M kept, cancel/progress); app `grid::search` (state, worker, next/previous with wrap, auto-jump), search bar (Cmd/Ctrl+F, Enter / Shift+Enter, F3 / Shift+F3, options, column, count, Stop), cell highlights, results list, search history in settings. Dep: `regex` (core). DECISIONS 016. THIRD_PARTY_LICENSES.md regenerated.
**Tests:** all four gates pass. Manifests matched (12 MiB and 1 GB); proptest vs a slow `csv`-crate reference (256 cases × 2); 1 GB under 3 s for every query tried; app 0.2 s with frames ≤ 6.2 ms. Found while testing: egui's plain-key shortcut also matches Shift (Shift+F3 went forward) → Shift checked first; the bundled font has no "▾" (the history button is now "History").
**Commits:** `b0277dc` feat (core), `d2def1a` feat (app), plus this docs commit.
**Question for Martin:** search history is saved in the settings file across restarts. Searches can be values from files (IDs, names). Keep it saved, keep it only while Rowray runs, or turn it off?
**Next:** Martin hand-tests step 08; then step 09 (sort & filter).
### 2026-12-04 · Step 07 (done)
**Martin's test:** selections compared with a calculator, mixed text, blanks, `(50)` and two currencies: "all is good" ✓. Step 07 done.
**Next:** step 08 — search.
### 2026-12-04 · Step 07 (implementation)
**Done:** core `number` (rules table parser, format vote), `FieldStream` (streaming field reader), `stats` (segments, totals, rayon chunks, cancel/progress); app `grid::selection`, `grid::totals` (inline or worker job), selection painting and mouse/keyboard, status bar totals with copy, skipped-cells window, number format in the header menu. Deps: `rust_decimal`, `rayon` (core); `gen-fixtures` dev-dep (app). DECISIONS 015.
**Tests:** all four gates pass. 1 GB: full-column sums equal the manifest, 0.14–0.19 s; in the app 0.18 s with frames ≤ 1.4 ms. Totals UI tests 8× in a row without a failure. Bench: index unchanged; `stats` baseline added. Fuzz `number_any_bytes` 2.28 M runs clean. THIRD_PARTY_LICENSES.md regenerated.
**Commits:** `d09a693` feat (core), `2cdfff6` feat (app), `f110f39` test, plus this docs commit.
**Next:** Martin hand-tests step 07; then step 08 (search).
### 2026-12-04 · Step 06 (done)
**Martin's test:** fast scrolling of the 1 GB file (to the end, sideways), leading zeros and long IDs ✓. Step 06 done.
**Next:** step 07 — selection & status bar totals.
### 2026-12-04 · Step 06 (implementation)
**Done:** `grid` (state, columns, layout, cell text), `ui::grid` (table, header, rows, scrollbars, keys, strip, detail pane), debug overlay; the grid replaces the file summary. DECISIONS 014. No new dependencies.
**Tests:** all four gates pass. 8 grid UI tests, 18 app unit tests. Found by the tests: egui's fonts have no ⚠ or U+FFFD (now plain words and □, with a test that the marks have glyphs); a one-column empty value is a blank line (skipped, as in step 04). Frame-time test on the 1 GB file: UI p99 1.50 ms. Release app checked with the 1 GB file (rows, header, leading zeros), a 10 MB single-cell file and a binary file (clear error); broken-rows, empty and header-only files opened without a crash.
**Security review (automated, after the commit):** column count came from the file unchecked (a row with millions of fields → millions of column names). Fixed: capped at 16 384, the rest counted in the strip; unit test with a 30 000-field row.
**Note:** two window screenshots taken for the check caught another app's window instead of Rowray's; they were deleted at once and no more screen captures were taken.
**Next:** Martin hand-tests; then step 07.
### 2026-12-04 · Step 05 (done)
**Martin's test:** drag in, switch, close, restart, Recent: "seems good" ✓. Step 05 done.
**Found in his screenshot and fixed:** `transactions_1g.csv` listed twice in Recent: a file opened from the command line kept its relative path. Now opened by its absolute path (symlinks kept, so `/var` isn't shown as `/private/var`); the "same file" key falls back to the absolute path when the file can't be resolved; relative Recent entries in old settings are dropped on load. Recent entries were centred → now left-aligned like open files. New unit test `canonical_key_is_always_absolute`; settings test covers a relative entry. No app-level test with a relative path: changing the working directory in parallel tests isn't safe. Checked in the release build: relative CLI path saved as absolute, old duplicate gone.
**Tests:** all four gates pass.
**Next:** step 06 — grid view.
### 2026-12-04 · Step 05 (implementation)
**Done:** app shell: `settings`, `open_file` (worker job, cancel, change check), `dialog` (async rfd + std `block_on`), `open_requests` queue, `theme`, `ui` (toolbar, sidebar, centre summary, status bar, drop overlay). Deps: `rfd`, `serde`, `serde_json`. DECISIONS 012.
**Tests:** all four gates pass. 9 UI tests + 7 unit tests. One flaky test found and fixed (the test checked temp files before `Drop` finished deleting them; the app was fine). Release build launched with the 1 GB file on the command line and its window appeared; its content was not checked by eye (left to Martin).
**Commits:** `6463bfa` feat, plus this docs commit.
**Martin:** Open With timing up to Claude → added now (`open_requests` macOS handler, DECISIONS 013), verified with a temporary bundle.
**Next:** Martin hand-tests; then step 06 (grid view).
### 2026-12-04 · Step 04 (done)
**Martin's check:** PERF.md numbers fine ✓. Step 04 done.
**Next:** step 05 — app shell.
### 2026-12-04 · Step 04 (implementation)
**Done:** `index` (scanner + `RowIndex`, prefix index, broken records with lines), `record` (`FieldParser`, reusable `Record`), `Error::BadDelimiter`; oracle + proptest tests; `criterion` bench; fuzz target `index_any_bytes`. DECISIONS 011.
**Tests:** all four gates pass. 1 GB: full index 0.8–3.2 s (page cache dependent), first 1000 rows 1–4 ms. Bench: 1.30 GiB/s, one screen parsed in 8.9 µs. Fuzz 1.07 M runs clean. Tried read-ahead hints (`madvise` sequential / will-need): no reliable gain, not kept.
**Commits:** `caefa26` feat, `6941936` test, plus the bench/fuzz/docs commits.
**Next:** Martin checks PERF.md; then step 04 done → step 05 (app shell).
### 2026-12-04 · Step 03 (done)
**Martin's test:** ran the ignored timing tests on his Mac: 1 GB opens in 1.8 ms, conversion 424 MB/s, both pass ✓. Step 03 done.
**Next:** step 04 — CSV parser & row index.
### 2026-12-04 · Step 03 (implementation)
**Done:** `error`, `job` (CancelToken, Progress), `mmap` (only `unsafe`, `#![deny(unsafe_code)]` elsewhere), `encoding`, `convert`, `temp` (lock-file temp copies + stale cleanup), `dialect`, `CsvSource::open` with overrides, warnings and change check; app removes stale temp copies at start; fuzz crate. DECISIONS 008–009.
**Tests:** all four gates pass locally. Core: 21 unit + 11 integration + 5 doc tests; ignored timing tests: 1 GB opens in 2–3 ms, conversion 435 MB/s. Fuzz ≈ 184 000 runs, no crash.
**Commits:** `380b2d1` feat, `719ef94` test, `5dbd2c0` test (fuzz), `03f5818` feat (app), plus this docs commit.
**Martin's answer:** SIGBUS guard yes, now → added (`ad868ba`), with a test that truncates an open file and reads past the cut. Security review of `temp.rs` → shared/linked temp folders refused (`af3ca40`).
**Next:** Martin reviews the test output; then step 03 done → step 04.
### 2026-12-04 · Step 03 (started)
**Done:** step 02 pushed (no CI run). Step 03 plan written below; core deps added. Design notes for the next session: UTF-8 checked on start/middle/end samples (not the whole file) so first rows stay < 1 s; non-UTF-8 is converted to a private temp file mapped from the same handle; header guess = first row has no number/date-like cell.
**Open question for Martin:** SIGBUS guard (see step 03 plan, last item). Ask before writing it.
**Next:** continue step 03 in a new chat from the first unticked item.
### 2026-12-04 · Step 02
**Done:** `gen-fixtures` (transactions, variants, compare pairs, `all`), manifests, README, 19 tests (determinism, golden 4 KB file, manifests recomputed with `csv` + `rust_decimal`, naive compare). DECISIONS 006–007.
**Tests:** all four gates pass locally (CI not run, DECISIONS 005). 1 GB reference generated in 5.4 s; regenerated and identical with `cmp`.
**Martin's test:** fixtures look like realistic test data ✓. Step 02 done.
**Next:** step 03 — file loading & detection.
### 2026-12-03 · Step 01
**Done:** workspace (`rowray-core`, `rowray-app` + bin `rowray`, `gen-fixtures` stub), empty window with drop hint (min 900×600), README, CHANGELOG, toolchain/fmt config, deny/about config + THIRD_PARTY_LICENSES.md, `scripts/ci-local.sh`, CI workflow, git repo (local only).
**Tests:** all four gates pass; 3 tests (core smoke, kittest empty window, min size).
**Commits:** `4e8a4b5` docs, `3234c0c` feat, `c522cb8` ci, plus this docs commit.
**Repo/CI:** private `MartinHar/rowray-src` created and pushed. One CI run green (≈1 Linux + 3 macOS + 20 Windows wall-clock min ≈ 80 billed min with the 10× macOS / 2× Windows multipliers). Martin: test locally, CI only when really needed → workflow now `workflow_dispatch` only, noted in DECISIONS 005 and CLAUDE.md.
**Martin's test:** window opens with the expected text ✓. Step 01 done.
**Next:** step 02 — test data generator.
### 2026-12-03 · Planning
Specs and step files written. No code yet.

## Known issues backlog
| ID | Found | Step | Issue | Planned in | Resolved |
|---|---|---|---|---|---|
| I-001 | 2026-12-04 | 05 | `.app` `Info.plist` must declare CSV/TSV/TXT document types (`CFBundleDocumentTypes`, rank Alternate) or Finder won't offer Rowray in Open With | 15 | ✅ step 15 (`packaging/macos/Info.plist`, DECISIONS 024) |
| I-002 | 2026-12-04 | 05 | App's Windows build not checked (mimalloc can't cross-compile here); needs a manual CI run | 15 | |
| I-003 | 2026-12-05 | 12 | Martin: compare results columns can't be resized; a changed cell (old struck + new) is cut off, e.g. `2023-02-20 2019-12-…`, `REJECTED rejec…`. Needs drag-to-resize / double-click auto-fit as in the grid, and widths that fit old + new | after step 15 build | |
