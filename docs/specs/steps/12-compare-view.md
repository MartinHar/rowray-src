# Step 12 — Compare view

**Phase:** V1 · **Depends on:** 06, 11

## Goal
Set up a comparison and read the differences at a glance.

## Tasks
1. Setup screen: pick two files, keys (suggest a unique column), mapping, options.
2. Summary counts for added, removed, changed, unchanged and warnings.
3. Side-by-side grid with synced scrolling; changed cells highlighted, with old and new values.
4. Filter by status and by changed column; next / previous difference.
5. Colour is never the only signal.

## Acceptance criteria
- [ ] Counts match the manifest.
- [ ] Smooth scrolling on the reference pair.
- [ ] Duplicate-key warnings are visible before reading results.

## Tests
UI tests for setup, filtering and navigation.

## Martin tests by hand
- [ ] Compare two small files you edited by hand and confirm every difference.
- [ ] Try a renamed and a reordered column.
