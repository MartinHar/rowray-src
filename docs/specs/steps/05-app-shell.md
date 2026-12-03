# Step 05 — App shell

**Phase:** V1 · **Depends on:** 04

## Goal
The window around the data.

## Tasks
1. Open by dialog, drag & drop, recent files, command-line argument and macOS Open With.
2. Sidebar with open and recent files.
3. Progress with cancel; reload banner.
4. Light / dark / system theme; saved settings.
5. Delimiter, encoding and header override controls.

## Acceptance criteria
- [ ] Several files can be open and closed without leaks.
- [ ] UI stays responsive during indexing.

## Tests
`egui_kittest` for open, switch, close, recent.

## Martin tests by hand
- [ ] Drag a file in, switch files, close them, restart and use Recent.
