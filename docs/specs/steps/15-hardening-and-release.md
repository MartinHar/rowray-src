# Step 15 — Hardening & release v1.0.0

**Phase:** V1 · **Depends on:** 01–14

## Goal
Meet the targets and ship downloads.

## Tasks
1. Measure every target on the reference file; fix misses.
2. Fuzz all targets; crash log with no cell values.
3. App icon, About dialog with license and third-party licenses.
4. Release workflow on tag `v*`: Windows zip, macOS universal dmg (ad-hoc signed), SHA256SUMS.
5. `packaging/public-repo/` (README, SECURITY.md, images) plus `scripts/publish-release.sh` and `scripts/sync-public-repo.sh`, adapted from Braceray.
6. User README with install steps for unsigned apps.
7. **Ask Martin** before creating the public repo `MartinHar/rowray`, tagging or publishing.

## Acceptance criteria
- [ ] Release checklist in testing-strategy.md completed.
- [ ] The public repo has downloads and docs only, no code.

## Tests
Full test suite and a release-candidate tag.

## Martin tests by hand
- [ ] Download from the public repo and install on a Mac and a Windows machine.
