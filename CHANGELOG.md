# Changelog

All notable changes to Rowray. Versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]
### Fixed
- A file opened from the command line with a relative path is saved in Recent as a full path,
  so it no longer shows twice and still opens when Rowray is started from another folder.
  Relative entries left in old settings are dropped. Recent entries are aligned left.

### Added
- App shell: open files with the Open dialog (Cmd/Ctrl+O), drag & drop, the Recent list or the
  command line, and on macOS from Finder (Open With / double-click, once Rowray is packaged as an app); several files open at once in the sidebar (close with × or Cmd/Ctrl+W). Each file
  opens and indexes on a worker with a progress bar and Cancel; the first rows' summary shows at
  once. A "changed on disk" banner offers Reload. Delimiter, encoding and header overrides in the
  toolbar. Light, dark and system theme; theme, recent files and sidebar saved in the OS config
  folder. Until the grid arrives (step 06), the centre shows a file summary: size, encoding,
  delimiter, header, line ending, rows, columns, broken rows and column names.
- Row index and field parsing (`rowray-core`): one pass records where every row starts, so any
  row is read on demand (quoted line breaks, `""` and `\r`, `\n`, `\r\n` handled as the `csv`
  crate does; empty lines skipped). Rows with too many or too few fields, and a quote never
  closed, are flagged with their line number and kept. Progress and cancel; the first rows are
  available in milliseconds. The 1 GB reference file indexes in about 1–3 s.
- `index_any_bytes` fuzz target and `criterion` benches (`cargo bench -p rowray-core`).
- File loading (`rowray-core`): read-only memory mapping; UTF-8 (with or without BOM), UTF-16 LE/BE
  (with or without BOM) and Windows-1252 detection; non-UTF-8 files read through a private temp
  UTF-8 copy with progress and cancel, removed on close and at the next start after a crash;
  delimiter (`,` `;` tab `|`), header and line-ending detection with overrides; clear messages for
  missing, folder, permission, empty, binary and UTF-32 files; warning above 1.1 GB and for
  replaced characters; change detection (modified, truncated, missing). On macOS, a file cut short by
  another program while open no longer crashes Rowray (reads past the cut see zeros, the file is
  reported as truncated).
- `load_any_bytes` fuzz target.
- `gen-fixtures`: deterministic synthetic CSV data (`transactions` up to 1 GB, `variants/` for
  delimiter, encoding, header and broken-row detection, `compare/` pairs, number-rules table), each
  with a JSON manifest of exact expected rows, sums, needle counts and differences.
- Cargo workspace: `rowray-core`, `rowray-app` (binary `rowray`), `gen-fixtures` skeleton.
- Empty Rowray window with the "Drop a CSV file here" hint, minimum size 900×600.
- Quality gates: rustfmt, clippy, tests (core smoke test, `egui_kittest` window test), cargo-deny
  license and advisory checks, `cargo about` third-party license list.
- CI on Windows and macOS for `main` and pull requests.
