# Rowray — testing strategy

| Layer | How |
|---|---|
| Parser and index | Unit tests, `proptest`, and an oracle test against the `csv` crate |
| Numbers | Table-driven tests covering every row of the rules table, including precision limits |
| Search, sort, filter | Compared with a simple slow implementation on small files |
| Compare | Generated file pairs with a manifest of the exact expected added / removed / changed cells |
| Robustness | `cargo-fuzz` on loader, parser and number parser |
| UI | `egui_kittest` |
| Performance | `criterion` benches and a `bench-big` command on the 1 GB reference file |
| Manual | Each step's "Martin tests by hand" list |

Use only synthetic data in tests, fixtures and screenshots. Never commit real company or customer data.

## Release checklist
- [ ] Quality gates pass; fuzz targets run 10 minutes each with no crashes
- [ ] Performance targets measured and written to `docs/PERF.md`
- [ ] Downloads launch on a clean Mac (Apple Silicon) and Windows machine
- [ ] No network calls; no cell values in logs
- [ ] LICENSE and THIRD_PARTY_LICENSES.md included in every download
- [ ] Source code is not in the public repo
