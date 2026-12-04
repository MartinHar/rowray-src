# Changelog

All notable changes to Rowray. Versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]
### Added
- `gen-fixtures`: deterministic synthetic CSV data (`transactions` up to 1 GB, `variants/` for
  delimiter, encoding, header and broken-row detection, `compare/` pairs, number-rules table), each
  with a JSON manifest of exact expected rows, sums, needle counts and differences.
- Cargo workspace: `rowray-core`, `rowray-app` (binary `rowray`), `gen-fixtures` skeleton.
- Empty Rowray window with the "Drop a CSV file here" hint, minimum size 900×600.
- Quality gates: rustfmt, clippy, tests (core smoke test, `egui_kittest` window test), cargo-deny
  license and advisory checks, `cargo about` third-party license list.
- CI on Windows and macOS for `main` and pull requests.
