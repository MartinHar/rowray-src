# Rowray — build progress

> **Claude Code maintains this file.** Read it at the start of every session and update it while you work (rules in `CLAUDE.md`).

## Legend
`⬜ Not started` · `🟦 In progress` · `🧪 Waiting for Martin's test` · `✅ Done` · `⛔ Blocked` · `⚠️ Done with known issues`

## Current status
| Field | Value |
|---|---|
| **Current step** | 03 — File loading & detection |
| **Status** | 🟦 In progress |
| **Current sub-task** | Plan written; deps added (`memmap2`, `encoding_rs`, `thiserror`; dev `gen-fixtures`); no code yet |
| **Next action** | Resume step 03 from its first unticked plan item (`error`, `job`) |
| **Last updated** | 2026-12-04 |
| **Latest version** | none |
| **CI on `main`** | ✅ green 2026-12-03 (run 47149808346); manual-only from now on (DECISIONS 005) |

## Blockers / questions for Martin
<!-- - [ ] YYYY-MM-DD · Step NN · question or blocker · what you need from me -->
- [x] 2026-12-03 · Step 01 · May I create the private repo `MartinHar/rowray-src` and push `main`? → Yes; created and pushed. CI made manual-only, test locally (DECISIONS 005).

## Phase overview
| # | Step | Phase | Status | Started | Finished | Commit / Martin tested |
|---|---|---|---|---|---|---|
| 01 | Project setup & CI | V1 | ✅ | 2026-12-03 | 2026-12-03 | `04d7c00` / Martin ✓ 2026-12-03 |
| 02 | Test data generator | V1 | ✅ | 2026-12-04 | 2026-12-04 | `3ae2369` / Martin ✓ 2026-12-04 |
| 03 | File loading & detection | V1 | 🟦 | 2026-12-04 | | |
| 04 | CSV parser & row index | V1 | ⬜ | | | |
| 05 | App shell | V1 | ⬜ | | | |
| 06 | Grid view | V1 | ⬜ | | | |
| 07 | Selection & status bar totals | V1 | ⬜ | | | |
| 08 | Search | V1 | ⬜ | | | |
| 09 | Sort & filter | V1 | ⬜ | | | |
| 10 | Copy & export | V1 | ⬜ | | | |
| 11 | Compare engine | V1 | ⬜ | | | |
| 12 | Compare view | V1 | ⬜ | | | |
| 13 | Compare reports & profiles | V1 | ⬜ | | | |
| 14 | QA checks & column profile | V1 | ⬜ | | | |
| 15 | Hardening & release v1.0.0 | V1 | ⬜ | | | |
| 16 | Validation rules | V2 | ⬜ | | | |
| 17 | Group by with totals | V2 | ⬜ | | | |
| 18 | Masking in reports | V2 | ⬜ | | | |
| 19 | Command line (optional) | Last | ⬜ | | | |

**V1:** 2 / 15 · **V2:** 0 / 3 · **Optional:** 0 / 1

## Performance targets tracker
| Action | Target | Measured | Date | Machine |
|---|---|---|---|---|
| First rows visible | < 1 s | | | |
| Full indexing | < 10 s | | | |
| Full-text search | < 3 s | | | |
| Sort one column | < 5 s | | | |
| Compare two 1 GB files | < 60 s | | | |
| Peak memory in compare | < 1.5 GB | | | |
| Scrolling frame p99 | < 16 ms | | | |
| Download size | < 20 MB | | | |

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
**Status:** 🟦 · **Started:** 2026-12-04
**Plan**
- [ ] `error` (user-facing messages), `job` (`CancelToken`, `Progress`)
- [ ] `mmap`: read-only mapping, the only `unsafe` (`#![deny(unsafe_code)]` elsewhere)
- [ ] `encoding`: BOM; UTF-16 without BOM from NUL pattern; UTF-8 checked on start/middle/end samples; otherwise Windows-1252; binary = NULs / control bytes
- [ ] Non-UTF-8 → chunked conversion to a private temp UTF-8 file (mapped from the same handle), removed on close; stale files of other runs removed at start; progress + cancel; replaced characters counted
- [ ] `dialect`: delimiter `,` `;` tab `|` from a quote-aware sample (most consistent field count), header guess, line ending; overrides for encoding, delimiter, header
- [ ] `CsvSource::open`: clear errors (missing, folder, permission, empty, binary), warning above 1 GB, change check (modified / truncated / missing)
- [ ] Tests: every gen-fixtures variant detected as its manifest says; source bytes and mtime unchanged; temp cleanup; cancel; change detection
- [ ] Fuzz target `load_any_bytes` (nightly `cargo fuzz`)
- [ ] App calls the stale temp cleanup at start
- [ ] ❓ Ask Martin: SIGBUS guard for files truncated while mapped (Braceray DECISIONS 028) — needs `unsafe` signal handling + direct `libc`
**Acceptance criteria**
- [ ] Every fixture variant is detected correctly or gives a clear message.
- [ ] Source files are never modified.
**Martin tests by hand**
- [ ] None (core only). Review the test output.
**Quality gates (last run):** —
**Known limitations:** —

## Session log
<!-- Newest first -->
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
