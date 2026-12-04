# gen-fixtures

Deterministic synthetic CSV test data for Rowray, with manifests of the expected answers.
Big files are **never committed**: anyone can recreate them byte for byte. Synthetic data only.

```sh
cargo build --release -p gen-fixtures
target/release/gen-fixtures all --out fixtures-data            # whole catalogue (~3.2 GB, ~15 s)
target/release/gen-fixtures all --out fixtures-data --max-size 1m   # small set
target/release/gen-fixtures transactions --size 1g --out fixtures-data/transactions_1g.csv
target/release/gen-fixtures variants --out fixtures-data/variants
target/release/gen-fixtures compare --rows 2000 --changes 100 --out fixtures-data/compare/small
target/release/gen-fixtures compare --size 1g --changes 2000 --out fixtures-data/compare/1g
```
Options: `--seed N` (default 42), `-q`. Sizes: `500`, `10k`, `100m`, `1g` (binary units).
`fixtures-data/` is git-ignored.

## Catalogue (`all`)
| Path | What |
|---|---|
| `transactions_{10k,1m,100m,1g}.csv` | Main data; `transactions_1g.csv` is the **1 GB reference file** (~5.1 M rows × 20 columns) |
| `*.manifest.json` | Rows, columns, exact decimal sums of `quantity` `price` `amount` `fee` `fx_rate` with numeric / empty counts, rows with embedded newlines, physical lines, needle cell counts |
| `variants/` | Delimiters `;` tab `|`, CRLF, UTF-8 BOM, UTF-16 LE/BE, Windows-1252, multi-script Unicode, comma decimals, no header, no trailing newline, broken rows, 2000 columns, 10 MiB cell, header only, empty, binary, number-rules table — see `variants_manifest.json` |
| `compare/small`, `compare/1g` | `a.csv`, `b.csv`, `compare_manifest.json` |

## Columns
`id` (unique key) · `txn_ref` · `account` (8 digits, often a leading zero: an ID, not a number) ·
`trade_date` · `settle_time` · `symbol` · `side` · `quantity` · `price` (4 dp) · `amount` (2 dp,
some negative) · `currency` · `fee` (10 % empty) · `fx_rate` (6 dp) · `status` · `country` · `email` ·
`customer_name` (some `Last, First`, some with `"quotes"`, accents) · `note` (free text; some commas,
quotes and line breaks inside quotes) · `tags` (`;` separated) · `active` (`true` / `false` / empty).

Needles in `note`: `NEEDLE_RARE` in row `i` when `i % 100000 == 7`; `needle_common` in about 1 % of
notes, a third of them as `Needle_Common` / `NEEDLE_COMMON` (counted in `cells_case_insensitive`).

## Compare pairs
B is A with removed rows, added rows (ids from 900000001), one changed cell in some rows
(`value`, `case_only`, `space_only`, `numeric_format` such as `12.30` → `12.300`, `small_delta` = 0.01),
duplicate keys on each side (paired in order of appearance: the extra copy is removed / added with
`occurrence` 2), one empty key on each side, swapped neighbouring rows, reordered columns, and
`amount` → `total_amount`, `customer_name` → `customer`.

## Guarantees
- **Deterministic.** Own SplitMix64 PRNG; row `i` is a pure function of `(seed, i)`. Tests check that
  two runs give identical bytes; a 4 KB golden copy lives in `tests/golden/`
  (`GEN_FIXTURES_BLESS=1 cargo test -p gen-fixtures golden` rewrites it — only on purpose).
- **Exact.** Sums use integer minor units, never floats. Tests recompute every manifest independently
  with the `csv` crate and `rust_decimal`.
- **Streaming.** Output goes through an 8 MiB buffer; memory stays under ~50 MB at any size.
