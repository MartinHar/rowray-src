# Step 15c — Search in all open files

**Phase:** V1+ · **Depends on:** 08, 15b · **Design:** DECISIONS 036

## Goal
Search every open file tab at once and see the matches grouped by file.

## Tasks
1. Cmd/Ctrl+Shift+F, and "Search in open files…" in the search menus of both layouts, open
   a floating window (not modal, both layouts): field, Match case / Whole word / Regex,
   Search / Stop, a summary, the matches grouped by file.
2. The query runs in every open file tab as that tab's own search (highlights, count,
   next / previous when the tab is shown), each on its own worker. Tabs not shown take
   their results every frame. Files still counting rows are searched once counted.
3. A click on a match shows its tab and moves the grid to the cell; the window stays open.
   A file's header folds its matches.
4. Nothing is left out silently: files that couldn't be opened, files opened later or
   searched for something else, comparison tabs (not searched), filtered tabs (rows the
   filter shows only), and capped lists are named.

## Acceptance criteria
- [x] Counts per file equal the matches in each file; each tab holds the search as its own.
- [x] A click shows the file and puts the cursor on the cell.
- [x] An invalid regex starts nothing and says why.
- [x] A file still counting rows is searched once counted.
- [x] Not opened files and comparison tabs are named as not searched.
- [x] Both layouts' menus open the window with the shown tab's search.

## Tests
`crates/rowray-app/tests/search_all.rs` (7 UI tests + `audit_screens`, ignored, renders
`target/ui-audit/search-all-*.png`).

## Martin tests by hand
See `docs/PROGRESS.md` → Manual tests → Search in open files.
