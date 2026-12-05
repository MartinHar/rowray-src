# Step 09b — Split Desk redesign

**Phase:** V1 · **Depends on:** 09 (Martin has hand-tested 08 and 09)

## Goal
Give everything built so far (steps 05–09) the **Split Desk** look and layout chosen by Martin
(design file `docs/design/rowray-design-versions.html`, version 4; DECISIONS 018). Later steps
(10–18) are built straight in this style. No feature is lost; nothing new is computed.

## Layout
```
┌ Home │ transactions_1g.csv × │ customers.csv × │ +                         ⚙ ┐  document tabs
├ [Data] │ 🔍 Search          │ Filter 1 │ Sort 1 │                             ┤  file toolbar
├ Columns ─────┬ filter strip: symbol = AAPL · Showing 231 503 of 5 111 750 ────┤
│ 🔍 find      │                                                               │
│ ☑ id      ID │                     grid                                      │
│ ☑ amount 1.0 │                                                               │
│ ☐ note    Aa │                                                               │
├──────────────┴───────────────────────────────────────────────────────────────┤
│ 5 111 750 rows · UTF-8 ▾ · Comma ▾ · Header ✓          Sum … Count … Skipped │  status bar
└──────────────────────────────────────────────────────────────────────────────┘
```

## Tasks
1. **Theme.** Split Desk tokens for light and dark (indigo accent `#4338ca` in light, a lighter
   indigo in dark), plus the diff colours (added / removed / changed) that step 12 will use.
   Headings in the built-in sans, bold and larger (no new font, DECISIONS 018).
2. **Document tabs** across the top: a fixed **Home** tab, then one tab per open file (name,
   progress while indexing, × to close). They replace the sidebar's list of open files.
   Cmd/Ctrl+W closes the tab, Cmd/Ctrl+1…9 and Ctrl+Tab switch tabs. Settings (theme) move to a
   ⚙ button at the right end of the tab bar.
3. **Home screen**: heading, the line "Files are only read, never changed. Up to 1 GB each.",
   a large drop slot **File A** with "Open file…", and **Recent files** (open, remove, clear,
   "not found"). The second slot (**File B**, compare) and **Saved comparisons** are added in
   steps 12 and 13; until then Home shows no dead controls. Dropping a file anywhere still opens it.
4. **File toolbar** (under the tabs): a view switch that has only **Data** for now (Health,
   Group and Rules appear in steps 14, 17 and 16), the search field, **Filter** and **Sort**
   buttons showing how many conditions / keys are active (they open the existing filter bar and
   sort menu). Copy / Export (step 10) and "Compare with…" (step 12) are added later.
5. **Columns panel** (left, collapsible, replaces the sidebar): find a column by name, show /
   hide with a checkbox, type badge, drag to reorder, "Pin up to here" (frozen columns), jump to
   a column on click. Saved per file (see DECISIONS 018).
6. **Column type badges** in the header and the columns panel: `ID`, `123`, `1.0`, `date`,
   `time`, `Aa`, from the same first-rows sample that sort Auto and the number format already use.
   Leading-zero integers (`007`) show `ID`.
7. **Show spaces** (Cmd/Ctrl+.; also in the View menu of the file toolbar): leading and trailing
   spaces show as `·`, tabs as `→`, non-breaking spaces as `⍽`; empty cells show `empty` in
   grey italics. Display only: copy, totals, search, sort and filter see the stored value.
8. **Status bar**: row count, then **encoding ▾**, **delimiter ▾** and **Header ✓** buttons
   (the overrides that are in the toolbar today, same behaviour), selection totals on the right.
9. **Progress and banners** keep working in the new layout: indexing progress with Cancel on
   the file's page and in its tab; the reload banner under the file toolbar.
10. Update the UI tests for the new places; keep every existing behaviour test.

## Acceptance criteria
- [ ] Every behaviour of steps 05–09 still works; all existing tests pass (moved to the new
      places where needed, never deleted).
- [ ] Opening by dialog, drag & drop, Recent, command line and macOS Open With all open a tab.
- [ ] Text and its background reach a 4.5:1 contrast in both themes (unit test over the tokens).
- [ ] Space marks never reach copy, totals, search, sort or filter (test).
- [ ] The column layout of a file comes back after a restart; a file whose header changed gets
      the default layout, never a wrong one (test).
- [ ] Scrolling the 1 GB reference file stays at frame p99 < 16 ms (debug overlay).

## Tests
`egui_kittest`: tabs (open, switch, close, shortcuts), Home (recent, open), columns panel
(hide, show, reorder, pin, find), status-bar overrides, show spaces. Unit tests: contrast, type
badges, layout save / restore and header mismatch.

## Martin tests by hand
- [ ] Open three files (dialog, drop, Recent); switch with tabs and Cmd+1…3; close with Cmd+W.
- [ ] Hide, reorder and pin columns in the panel; quit, reopen the file: the layout is back.
- [ ] Turn on Show spaces on a file with padded values; copy a cell and paste it: no `·`.
- [ ] Change encoding and delimiter from the status bar.
- [ ] Look at light and dark: anything hard to read?
