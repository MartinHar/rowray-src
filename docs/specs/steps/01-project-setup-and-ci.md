# Step 01 — Project setup & CI

**Phase:** V1 · **Depends on:** nothing

## Goal
An empty, correctly structured Rust workspace that opens a Rowray window, with quality gates locally and in CI.

## Tasks
1. Create the workspace in `architecture.md` §1 with skeleton crates.
2. Window titled "Rowray", text "Drop a CSV file here", minimum size 900×600.
3. Add `README.md`, `CHANGELOG.md`, `.gitignore` (target, fixtures-data, .DS_Store), `rustfmt.toml`, `rust-toolchain.toml`.
4. `deny.toml` and `about.toml` with the license rules in `CLAUDE.md`. `LICENSE` is already in the folder; keep its text.
5. `git init`. **Ask Martin** before creating the private repo `MartinHar/rowray-src` and pushing.
6. CI on Windows and macOS: fmt, clippy, tests, release build, cargo-deny. Private repos have limited free Actions minutes, so run CI on `main` and pull requests only, and tell Martin the minutes used.

## Acceptance criteria
- [ ] `cargo run -p rowray-app` opens the window.
- [ ] All quality gates pass.
- [ ] CI is green (or Martin chose to postpone it, recorded in DECISIONS.md).

## Tests
A core smoke test and one `egui_kittest` test for the empty window.

## Martin tests by hand
- [ ] The window opens on your Mac with the expected text.
