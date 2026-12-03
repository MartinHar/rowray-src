# Step 08 — Search

**Phase:** V1 · **Depends on:** 07

## Goal
Find anything fast.

## Tasks
1. Global and per-column search: plain, match case, whole word, regex.
2. Streaming results with exact match count.
3. Next / previous with Enter, F3 and Shift+F3; highlight matches.
4. Results list; click to jump.
5. Search history.

## Acceptance criteria
- [ ] Counts match fixture manifests.
- [ ] Full search of the reference file < 3 s and cancellable.
- [ ] An invalid regex shows a clear message.

## Tests
Compare with a slow reference search; UI tests.

## Martin tests by hand
- [ ] Search for a common and a rare value; jump through results.
