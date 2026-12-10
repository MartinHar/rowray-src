//! Tests of [`crate::settings`].

use super::*;

#[test]
fn round_trip() {
    let mut s = Settings {
        theme: ThemeChoice::Dark,
        accent: AccentChoice::Green,
        window_layout: LayoutChoice::NativeCalm,
        sidebar_visible: false,
        inspector_visible: false,
        columns_visible: false,
        columns_width: 300.0,
        show_spaces: true,
        ..Settings::default()
    };
    assert!(s.to_json().contains("\"native_calm\""));
    assert!(s.to_json().contains("\"accent\": \"green\""));
    s.add_recent(Path::new("/a.csv"));
    assert!(s.put_layout(layout("/a.csv", 3)));
    assert_eq!(Settings::from_json(&s.to_json()), s);
}

#[test]
fn old_search_history_is_removed_from_the_file() {
    let dir = std::env::temp_dir().join(format!(
        "rowray-settings-history-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let path = dir.join("settings.json");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        &path,
        r#"{"theme":"dark","search_history":["ACC-0001234","needle"]}"#,
    )
    .unwrap();
    let store = SettingsStore::new(Some(path.clone()));
    let s = store.load();
    assert_eq!(s.theme, ThemeChoice::Dark);
    store.flush();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("search_history") && !text.contains("ACC-0001234"));
    assert!(text.contains("dark"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn bad_fields_fall_back_one_by_one() {
    let s = Settings::from_json(
        r#"{"theme":"purple","recent_files":["/a.csv",3,"","rel/x.csv","/a.csv","/b.csv"],
            "columns_visible":"yes","columns_width":99999,"show_spaces":1,
            "layout":"spreadsheet","accent":"teal","sidebar_visible":0,"inspector_visible":false}"#,
    );
    assert_eq!(s.theme, ThemeChoice::System);
    assert_eq!(s.window_layout, LayoutChoice::SplitDesk);
    assert_eq!(s.accent, AccentChoice::Default);
    assert!(s.sidebar_visible && !s.inspector_visible);
    assert_eq!(
        s.recent_files,
        vec![PathBuf::from("/a.csv"), PathBuf::from("/b.csv")]
    );
    assert!(s.columns_visible && !s.show_spaces);
    assert_eq!(s.columns_width, *COLUMNS_WIDTH.end());
    assert_eq!(Settings::from_json("not json"), Settings::default());
    assert_eq!(Settings::from_json(""), Settings::default());
}

fn layout(path: &str, n: usize) -> SavedLayout {
    SavedLayout {
        path: PathBuf::from(path),
        header: 42,
        order: (0..n).rev().collect(),
        hidden: vec![0],
        frozen: 1,
        widths: vec![80.0; n],
    }
}

#[test]
fn layouts_are_checked_matched_and_capped() {
    let mut s = Settings::default();
    assert!(s.put_layout(layout("/a.csv", 3)));
    assert!(s.layout(Path::new("/a.csv"), 42, 3).is_some());
    // Another header hash or column count, or another file: no layout.
    assert!(s.layout(Path::new("/a.csv"), 43, 3).is_none());
    assert!(s.layout(Path::new("/a.csv"), 42, 4).is_none());
    assert!(s.layout(Path::new("/b.csv"), 42, 3).is_none());
    // Bad layouts are refused.
    let mut bad = layout("/a.csv", 3);
    bad.order = vec![0, 0, 1];
    assert!(!s.put_layout(bad));
    let mut bad = layout("/a.csv", 3);
    bad.hidden = vec![0, 1, 2];
    assert!(!s.put_layout(bad));
    assert!(!s.put_layout(layout("rel.csv", 3)));
    assert!(!s.put_layout(layout("/wide.csv", MAX_LAYOUT_COLUMNS + 1)));
    // Newest first, one per file, capped.
    for i in 0..(MAX_LAYOUTS + 5) {
        assert!(s.put_layout(layout(&format!("/f{i}.csv"), 2)));
    }
    assert!(s.put_layout(layout("/f3.csv", 4)));
    assert_eq!(s.layouts.len(), MAX_LAYOUTS);
    assert_eq!(s.layouts[0].path, PathBuf::from("/f3.csv"));
    assert_eq!(
        s.layouts
            .iter()
            .filter(|l| l.path.ends_with("f3.csv"))
            .count(),
        1
    );
    // Loading drops broken entries one by one.
    let json = r#"{"layouts":[{"path":"/x.csv","header":1,"order":[1,0],"hidden":[],"frozen":0,"widths":[50,60]},
        {"path":"/y.csv","header":1,"order":[0,5],"hidden":[],"frozen":0,"widths":[50,60]},
        {"nonsense":true}]}"#;
    let s = Settings::from_json(json);
    assert_eq!(s.layouts.len(), 1);
    assert_eq!(s.layouts[0].order, vec![1, 0]);
}

#[test]
fn recent_is_newest_first_unique_and_capped() {
    let mut s = Settings::default();
    for i in 0..20 {
        s.add_recent(Path::new(&format!("/f{i}.csv")));
    }
    s.add_recent(Path::new("/f10.csv"));
    assert_eq!(s.recent_files.len(), MAX_RECENT);
    assert_eq!(s.recent_files[0], PathBuf::from("/f10.csv"));
    assert_eq!(s.recent_files[1], PathBuf::from("/f19.csv"));
    assert_eq!(
        s.recent_files
            .iter()
            .filter(|p| p.ends_with("f10.csv"))
            .count(),
        1
    );
    s.remove_recent(Path::new("/f10.csv"));
    assert_eq!(s.recent_files[0], PathBuf::from("/f19.csv"));
}

#[test]
fn store_saves_and_loads() {
    let dir = std::env::temp_dir().join(format!(
        "rowray-settings-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let path = dir.join("nested/settings.json");
    let store = SettingsStore::new(Some(path.clone()));
    assert_eq!(store.load(), Settings::default());
    let s = Settings {
        theme: ThemeChoice::Light,
        ..Settings::default()
    };
    store.save(&s);
    store.flush();
    assert_eq!(SettingsStore::new(Some(path)).load(), s);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn keep_unsaved_edits_is_on_by_default_and_read_back() {
    assert!(Settings::default().keep_unsaved_edits);
    assert!(Settings::from_json("{}").keep_unsaved_edits);
    assert!(!Settings::from_json(r#"{"keep_unsaved_edits": false}"#).keep_unsaved_edits);
    assert!(Settings::from_json(r#"{"keep_unsaved_edits": "no"}"#).keep_unsaved_edits);
}
