//! Saved column layouts (step 09b): a file's column order, hidden and pinned columns and
//! widths come back when the same file (path and header) is opened again. Only the header's
//! hash is saved, never its names.

use std::path::Path;

use crate::grid::ColumnLayout;
use crate::open_file::OpenFile;
use crate::settings::{MAX_LAYOUT_COLUMNS, SavedLayout, Settings};

/// Puts each file's saved layout back once its columns are read, and records a layout the
/// user changed (not while `dragging`). Returns whether the settings changed.
pub(crate) fn sync(files: &mut [OpenFile], settings: &mut Settings, dragging: bool) -> bool {
    let mut changed = false;
    for file in files {
        let g = &mut file.grid;
        let Some(columns) = g.columns().cloned() else {
            continue;
        };
        let Some(hash) = g.header_hash else {
            continue;
        };
        let n = columns.expected();
        if !g.layout_loaded {
            g.layout_loaded = true;
            if let Some(saved) = settings.layout(&file.path, hash, n)
                && let Some(mut l) = ColumnLayout::from_parts(
                    &saved.order,
                    &saved.hidden,
                    saved.frozen,
                    &saved.widths,
                )
            {
                l.ensure_len(columns.len());
                g.layout = l;
                g.cursor = None;
                g.selection.clear();
            }
            g.layout_saved = Some(g.layout.clone());
            continue;
        }
        // Not while columns are changed and unsaved: the layout no longer fits the file's
        // header it is kept for.
        if dragging
            || !g.layout.is_fitted()
            || g.layout_saved.as_ref() == Some(&g.layout)
            || g.edit.edits().columns().is_some()
        {
            continue;
        }
        g.layout_saved = Some(g.layout.clone());
        if let Some(saved) = saved_layout(&g.layout, &file.path, hash, n) {
            changed |= settings.put_layout(saved);
        }
    }
    changed
}

/// The part of `layout` to save: the header's `n` columns (extra columns that only broken
/// rows have are left out). `None` if the file has too many columns to keep.
fn saved_layout(layout: &ColumnLayout, path: &Path, header: u64, n: usize) -> Option<SavedLayout> {
    if n == 0 || n > MAX_LAYOUT_COLUMNS || layout.len() < n {
        return None;
    }
    let order: Vec<usize> = layout
        .order()
        .iter()
        .copied()
        .filter(|&id| id < n)
        .collect();
    let hidden: Vec<usize> = layout.hidden().into_iter().filter(|&id| id < n).collect();
    // Frozen columns are counted among visible ones; an extra column can't be frozen
    // before a header column moves past it, so the count only shrinks.
    let visible_header = layout
        .visible()
        .iter()
        .take(layout.frozen())
        .filter(|&&id| id < n)
        .count();
    Some(SavedLayout {
        path: path.to_path_buf(),
        header,
        order,
        hidden,
        frozen: visible_header,
        widths: layout.widths()[..n].to_vec(),
    })
}
