# Step 14 — QA checks & column profile

**Phase:** V1 · **Depends on:** 09

## Goal
Spot bad data quickly.

## Tasks
1. File check: broken rows, wrong field count, unterminated quotes, encoding problems.
2. Column profile: empty, unique, duplicate counts, min, max, detected type.
3. Click a finding to filter to those rows.
4. Memory-bounded unique counting, stating when a number is approximate.

## Acceptance criteria
- [ ] Findings match the fixture manifests.
- [ ] Profiling the reference file never freezes the UI.

## Tests
Manifest tests and UI tests.

## Martin tests by hand
- [ ] Open a deliberately broken file and follow each finding.
