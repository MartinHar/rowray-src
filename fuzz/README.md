# Fuzzing

Standalone crate (needs nightly and `cargo install cargo-fuzz`), not part of the workspace.

| Target | What it checks |
|---|---|
| `load_any_bytes` | Encoding detection, conversion (detected and forced encodings) and dialect detection on any bytes: no panic, converted text is valid UTF-8. |

```sh
cd fuzz
cargo +nightly fuzz run load_any_bytes -- -max_total_time=300
```

Seed corpus: copy `fixtures-data/variants/*` into `fuzz/corpus/load_any_bytes/` (small files only).
Crashes land in `fuzz/artifacts/`; add each one as a regression test in `rowray-core`.
