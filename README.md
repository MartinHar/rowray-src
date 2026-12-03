# Rowray (source)

A fast, read-only viewer and comparer for CSV files up to 1 GB, for QA work. Windows and macOS.
Rust + egui. Freeware, all rights reserved (see `LICENSE`). This is the **private** source repo;
downloads and the user README live in the public repo `MartinHar/rowray`.

## Layout
| Path | What |
|---|---|
| `crates/rowray-core` | Loading, parsing, row index, search, sort, stats, compare, checks (no UI) |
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
