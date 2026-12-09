# Fuzzing

Standalone crate (needs nightly and `cargo install cargo-fuzz`), not part of the workspace.

| Target | What it checks |
|---|---|
| `load_any_bytes` | Encoding detection, conversion (detected and forced encodings) and dialect detection on any bytes: no panic, converted text is valid UTF-8. |
| `index_any_bytes` | Row index (full and prefix) and field parsing on any bytes with every delimiter: no panic, same records and fields as the `csv` crate. |
| `number_any_bytes` | Number parser and streaming field reader: no panic, a number prints and reads back as the same value, the stream gives the same fields as the record parser. |
| `check_any_bytes` | File check and column profile: no panic, finding rows ascending and in range, one profile per expected column. |
| `compare_any_bytes` | Two files cut from one input, options from the first byte: no panic, every row of each file matched, only in one file, or with an empty key. |
| `fuzz_edit_save` | Any bytes plus random cell edits, saved and indexed again: same row count, each edited cell reads back as typed, every other row and the header byte for byte. |

```sh
cd fuzz
cargo +nightly fuzz run load_any_bytes -- -max_total_time=300
cargo +nightly fuzz run index_any_bytes -- -max_total_time=300
```

Seed corpus: copy `fixtures-data/variants/*` into `fuzz/corpus/load_any_bytes/` (small files only).
Crashes land in `fuzz/artifacts/`; add each one as a regression test in `rowray-core`.
