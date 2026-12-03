# Decisions

Short entries, newest last.

## 001 · 2026-12-03 · Planning · QA-focused viewer and comparer
**Decision (Martin):** V1 views and compares; no editing. Files up to 1 GB are enough.

## 002 · 2026-12-03 · Planning · Command line last
**Decision (Martin):** Not a priority; build at the very end if possible (step 19).

## 003 · 2026-12-03 · Planning · Repositories and license
**Decision (Martin):** Separate code repo, releases in a public repo, as for Braceray. Freeware, not MIT.

## 004 · 2026-12-03 · Planning · Proposed defaults (Martin can change)
Rust + egui; no index cache (re-indexing 1 GB should be fast enough); number rules in `overview.md`, including leading-zero integers treated as text.

## 005 · 2026-12-03 · Step 01 · CI is manual, test locally
**Decision (Martin):** Test and build locally (`scripts/ci-local.sh`). CI on GitHub runs only by hand (`workflow_dispatch`), and only when really needed, e.g. a Windows-only check or a release. It does not run on push or pull requests. One baseline run was made at step 01.
