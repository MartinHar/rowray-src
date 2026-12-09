# CLAUDE.md — Rowray project rules

You are building **Rowray**, a view, compare and edit desktop app for CSV files up to 1 GB, for Windows and macOS, aimed at QA work. The owner is Martin, a QA Lead.
Specs live in `docs/specs/`. Always read `docs/specs/overview.md` and `docs/specs/architecture.md` before working on a step.

## Stack (fixed — do not change without asking)
- **Rust** (latest stable), **egui / eframe**. No webview, no Electron, no Tauri.
- Core crates: `memmap2`, `memchr`, `csv-core`, `rayon`, `regex` (bytes API), `rust_decimal`, `encoding_rs`, `xxhash-rust` (xxh3), `mimalloc`, `rfd`, `arboard`, `serde` + `serde_json` (settings and profiles), `thiserror`, `anyhow` (app crate only), `tracing`.
- Test crates: `criterion`, `proptest`, `egui_kittest`, `cargo-fuzz`, and `csv` (dev-only, as the parsing oracle).
- Add dependencies with `cargo add`. Never copy version numbers from memory.
- Braceray (`../braceray`, same owner) may be read as a reference for patterns (jobs, cancel tokens, theme, release scripts). Never edit anything outside this folder.

## License and repositories
- **Freeware, all rights reserved** (same terms as Braceray). Never call Rowray "open source" or "MIT".
- Code: **private** repo `MartinHar/rowray-src`. Public repo `MartinHar/rowray`: downloads, user README, LICENSE, issues. **Never push code to the public repo.**
- Crates are `publish = false` with `license-file`. Dependencies must be permissive (MIT, Apache-2.0, BSD, ISC, Zlib, Unlicense, BSL-1.0, Unicode, CC0, egui font licenses). **No GPL / LGPL / AGPL / MPL / SSPL.**
- Ask before creating a GitHub repo, pushing, tagging or publishing a release.

## Product rules
- **Read-only unless the user saves.** Files open read-only; edits live in the edit layer (architecture §9) until Save. The mapped file is never written. Save writes a temp file and renames it over the original only after a warning, keeping `name.bak`; Save As writes a new file. Unchanged rows are saved byte for byte, in the file's own encoding.
- **Values are shown exactly as stored** and saved exactly as typed. No reformatting of dates, long IDs or leading zeros.
- **Money-safe maths.** Totals and numeric comparison use decimals, never `f32`/`f64`.
- **No silent skipping.** Any cell or row left out of a total or comparison is counted and shown.
- **No telemetry, no network calls.** Files may contain sensitive data: don't log cell values.

## Performance rules
1. Memory-map files; never load a whole file into a `String`.
2. Never build a `Vec<Vec<String>>` of the whole file. Use the row offset index.
3. The UI thread never blocks: work over 4 ms runs on a worker.
4. Every long operation shows progress and can be cancelled.
5. Only visible rows and columns are parsed and drawn.

## Code rules
- `rowray-core` has no UI dependencies and is fully unit-testable.
- `unsafe` only for memory mapping, with a `// SAFETY:` comment. Ask before adding it anywhere else.
- No `unwrap()`/`expect()` outside tests except true invariants (comment why). Bad input gives a clear message, never a crash.
- Keep files under about 500 lines.

## Quality gates — before every commit
```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```
Run the gates **locally** (`scripts/ci-local.sh`). GitHub CI is manual-only: don't trigger CI runs or builds unless really needed, and ask first (DECISIONS 005).
For steps touching parsing, search, sort or compare also run `cargo bench -p rowray-core -- --quick` and compare with `docs/PERF.md`. Explain or fix any slowdown over 10 %.

## Workflow for each step
1. Read `docs/PROGRESS.md`, then the step file. Write a short plan before coding.
2. Implement in small commits (`feat:`, `fix:`, `perf:`, `test:`, `docs:`, `ci:`).
3. Write the tests in the step, run all quality gates. Never disable a test or lint to pass.
4. Update `docs/PROGRESS.md` and `CHANGELOG.md`.
5. **Stop and ask Martin** to do the step's "Martin tests by hand" list. Mark the step done only after he confirms.

## Progress tracking — `docs/PROGRESS.md` (mandatory)
- Session start: read it; resume a 🟦 step from its first unticked item.
- Step start: update *Current status* and the phase table; add a step section with plan and acceptance criteria as checkboxes.
- During: tick items as they are verified; record blockers and questions.
- Waiting for Martin's test: status 🧪.
- Session end: add a session log entry (done, test results, commits, next action).
- Never tick something you did not verify. Never delete log or backlog history.

## When unsure
Ask on product questions. On technical choices, pick the simplest option that meets the targets and note it in `docs/DECISIONS.md`.
