# Step 03 — File loading, encoding & delimiter detection

**Phase:** V1 · **Depends on:** 02

## Goal
Open any CSV safely and detect how to read it.

## Tasks
1. Read-only memory mapping and change detection.
2. Encoding detection and conversion (architecture.md §2).
3. Delimiter and header detection with overrides.
4. Clear errors for binary, unreadable or empty files; warning above 1 GB.

## Acceptance criteria
- [ ] Every fixture variant is detected correctly or gives a clear message.
- [ ] Source files are never modified.

## Tests
Unit tests per variant; fuzz target for the loader.

## Martin tests by hand
- [ ] None (core only). Review the test output.
