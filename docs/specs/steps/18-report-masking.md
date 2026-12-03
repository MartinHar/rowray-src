# Step 18 — Masking in exported reports

**Phase:** V2 · **Depends on:** 13

## Goal
Share reports without exposing sensitive values.

## Tasks
1. Mark columns as masked (full, or last 4 characters), saved in profiles.
2. Apply to CSV and HTML exports; show in the report that masking was used.
3. Suggest masking for columns that look like card numbers or emails; never mask silently.

## Acceptance criteria
- [ ] No masked value appears anywhere in the exported file, including key columns.

## Tests
Search exported files for original values.

## Martin tests by hand
- [ ] Export a masked report and search it for a known value.
