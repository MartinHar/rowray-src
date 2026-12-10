# Rowray (source)

A fast viewer, comparer and safe editor for CSV files up to 1 GB, for QA work. Windows and macOS.
Files open read-only; editing is opt-in per tab (edit layer over the mapped file, save with
`.bak`, crash-recovery journal): steps 20–22 in `docs/specs/steps/`, DECISIONS 035–039.
Rust + egui. Freeware, all rights reserved (see `LICENSE`). This is the **private** source repo;
downloads and the user README live in the public repo `MartinHar/rowray`.

## Layout
| Path | What |
|---|---|
| `crates/rowray-core` | Loading, parsing, row index, search, sort, stats, compare, checks, edit layer, save, journal (no UI) |
| `crates/rowray-app` | egui app (lib + binary `rowray`) |
| `tools/fixtures` | Test data generator `gen-fixtures` |
| `packaging/` | macOS and Windows packaging, public-repo files |
| `scripts/` | Local CI and release scripts |
| `docs/` | Specs, progress, decisions, performance |

## Build and run
```
cargo run -p rowray-app            # debug
cargo run -p rowray-app --release  # fast
```

## Quality gates
```
scripts/ci-local.sh
```
runs `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` and `cargo deny check`.
GitHub CI is manual-only (`gh workflow run CI`) and used only when really needed.

## Third-party licenses
Regenerate `THIRD_PARTY_LICENSES.md` when dependencies change:
```
cargo about generate -m crates/rowray-app/Cargo.toml about.hbs -o THIRD_PARTY_LICENSES.md
perl -pi -e 's/\r$//' THIRD_PARTY_LICENSES.md
```

## Release
1. Set the version in the root `Cargo.toml`, move the CHANGELOG's `[Unreleased]` to `[x.y.z]`.
2. Push a tag `vx.y.z` (or `vx.y.z-rc.N` for a release candidate): `.github/workflows/release.yml`
   builds `Rowray-<version>-windows-x64.zip`, `Rowray-<version>-macos-universal.dmg` and
   `SHA256SUMS.txt` as a release of this repo.
3. `scripts/publish-release.sh vx.y.z` copies it to the public repo; `scripts/sync-public-repo.sh`
   updates the public README and docs from `packaging/public-repo/` (no code ever goes there).

Fuzzing (nightly): `cd fuzz && cargo +nightly fuzz run <target> -- -max_total_time=600` for
`load_any_bytes`, `index_any_bytes`, `number_any_bytes`, `check_any_bytes`, `compare_any_bytes`, `fuzz_edit_save`,
`journal_any_bytes`.
