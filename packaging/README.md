# Packaging

| Path | What |
|---|---|
| `macos/Info.plist` | Bundle info for `Rowray.app` (id `io.github.martinhar.rowray`, macOS 11+, CSV / TSV / text in Finder's Open With, rank Alternate) |
| `macos/make-app.sh` | Builds `Rowray.app` from a binary and ad-hoc signs it |
| `windows/README.txt` | Goes into the Windows zip next to `Rowray.exe` |
| `public-repo/` | Everything in the public repo `MartinHar/rowray` except LICENSE and THIRD_PARTY_LICENSES.md (copied from the root): README, SECURITY.md, issue templates, images. No code |

The release workflow (`.github/workflows/release.yml`) runs on a tag `v*` and builds
`Rowray-<version>-windows-x64.zip`, `Rowray-<version>-macos-universal.dmg` and
`SHA256SUMS.txt` as a release of the private repo. Then:

```
scripts/publish-release.sh v1.1.1   # copy the release to the public repo
scripts/sync-public-repo.sh         # update the public README and docs
```

The `.exe` icon and version info come from `crates/rowray-app/build.rs` (only when built on
Windows). Icons: edit `crates/rowray-app/assets/icon/*.svg`, run `cargo run -p rowray-icon`,
commit the outputs.
