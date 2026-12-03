# Step 02 — Test data generator

**Phase:** V1 · **Depends on:** 01

## Goal
Create synthetic CSV files, with known answers, from 1 KB to 1 GB.

## Tasks
1. `gen-fixtures` with a seed; same seed gives identical bytes.
2. QA-shaped data: ids, dates, symbols, amounts, currencies, text with commas, quotes and newlines.
3. Variants: other delimiters, encodings, BOM, CRLF, broken rows, very wide, very long cell, empty file, header only.
4. Compare pairs with a manifest listing added, removed, changed cells, duplicate keys, reordered and renamed columns.
5. Manifest holds expected row counts, column sums (decimal) and search needle counts.

## Acceptance criteria
- [ ] The 1 GB reference file is generated into `fixtures-data/` (git-ignored).
- [ ] Same seed gives byte-identical output.

## Tests
Golden test on a small fixture; manifest sums verified independently.

## Martin tests by hand
- [ ] Open a small fixture in a text editor; it looks like realistic test data.
