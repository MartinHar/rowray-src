//! Saved comparison profiles (step 13): how rows are matched, which columns are compared
//! and the options, kept by name in `settings.json` (architecture.md §7). Columns are named
//! by their header, so a profile works on new files with the same columns. A profile holds
//! no file paths and no cell values.

use serde::{Deserialize, Serialize};

use crate::compare::Setup;
use rowray_core::compare::Rename;

/// Profiles kept at most.
pub const MAX_PROFILES: usize = 100;
/// Longest profile name, in characters.
pub const MAX_NAME: usize = 80;
/// Most columns a profile names in one list (keys, ignored, renames).
const MAX_LIST: usize = 1_000;

/// A column renamed between the files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenamedColumn {
    /// Header in file A.
    pub a: String,
    /// Header in file B.
    pub b: String,
}

/// One saved comparison setup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    /// Match rows by row number (else by `keys`).
    pub by_row: bool,
    /// Key columns (headers of file A), in order.
    pub keys: Vec<String>,
    /// Pair columns by name in any order (else by position).
    pub ignore_order: bool,
    pub renames: Vec<RenamedColumn>,
    /// Columns not compared (headers of file A).
    pub ignored: Vec<String>,
    pub trim: bool,
    pub ignore_case: bool,
    pub numbers: bool,
    /// Numeric tolerance as typed, when on.
    pub tolerance: Option<String>,
    pub tolerance_percent: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Profile::from_setup("", &Setup::default())
    }
}

impl Profile {
    /// The profile of `setup`, named `name`.
    pub fn from_setup(name: &str, s: &Setup) -> Self {
        let names = |fields: &[usize]| {
            fields
                .iter()
                .filter_map(|&f| s.names_a.get(f).cloned())
                .collect()
        };
        Profile {
            name: name.trim().to_owned(),
            by_row: s.by_row,
            keys: names(&s.keys),
            ignore_order: s.ignore_order,
            renames: s
                .renames
                .iter()
                .map(|r| RenamedColumn {
                    a: r.a.clone(),
                    b: r.b.clone(),
                })
                .collect(),
            ignored: names(&s.ignored),
            trim: s.trim,
            ignore_case: s.ignore_case,
            numbers: s.numbers,
            tolerance: s.tolerance_on.then(|| s.tolerance.clone()),
            tolerance_percent: s.tolerance_percent,
        }
    }

    /// Puts the profile's choices into `s` (whose column names are those of the files).
    /// Returns a line for each column the profile names that the files don't have.
    pub fn apply(&self, s: &mut Setup, file_a: &str, file_b: &str) -> Vec<String> {
        let mut missing = Vec::new();
        let field = |name: &str, taken: &[usize]| {
            (0..s.names_a.len()).find(|f| s.names_a[*f] == name && !taken.contains(f))
        };
        let mut keys = Vec::new();
        for k in &self.keys {
            match field(k, &keys) {
                Some(f) => keys.push(f),
                None if !self.by_row => missing.push(format!(
                    "Key column “{k}” is not in {file_a}. Choose another key."
                )),
                None => {}
            }
        }
        let mut ignored = Vec::new();
        for c in &self.ignored {
            match field(c, &ignored) {
                Some(f) => ignored.push(f),
                None => missing.push(format!("Column “{c}” (not compared) is not in {file_a}.")),
            }
        }
        for r in &self.renames {
            if !s.names_a.contains(&r.a) {
                missing.push(format!("Renamed column “{}” is not in {file_a}.", r.a));
            }
            if !s.names_b.contains(&r.b) {
                missing.push(format!("Renamed column “{}” is not in {file_b}.", r.b));
            }
        }
        s.by_row = self.by_row;
        s.keys = keys;
        s.ignore_order = self.ignore_order;
        s.renames = self
            .renames
            .iter()
            .map(|r| Rename {
                a: r.a.clone(),
                b: r.b.clone(),
            })
            .collect();
        s.ignored = ignored;
        s.trim = self.trim;
        s.ignore_case = self.ignore_case;
        s.numbers = self.numbers;
        s.tolerance_on = self.tolerance.is_some();
        if let Some(t) = &self.tolerance {
            s.tolerance = t.clone();
        }
        s.tolerance_percent = self.tolerance_percent;
        missing
    }

    /// A short line: `key id · tolerance 0.01 · ignores memo`.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if self.by_row {
            parts.push("by row number".to_owned());
        } else {
            parts.push(format!("key {}", self.keys.join(", ")));
        }
        if let Some(t) = &self.tolerance {
            let unit = if self.tolerance_percent { " %" } else { "" };
            parts.push(format!(
                "tolerance {}{unit}",
                t.trim().trim_end_matches('%').trim()
            ));
        } else if self.numbers {
            parts.push("numbers by value".to_owned());
        }
        let mut ignore: Vec<String> = Vec::new();
        if self.trim {
            ignore.push("spaces".to_owned());
        }
        if self.ignore_case {
            ignore.push("case".to_owned());
        }
        ignore.extend(self.ignored.iter().cloned());
        if !ignore.is_empty() {
            parts.push(format!("ignores {}", ignore.join(", ")));
        }
        parts.join(" · ")
    }

    /// `true` if the profile can be kept (anything else is dropped on load).
    pub fn is_valid(&self) -> bool {
        valid_name(&self.name).is_ok()
            && self.keys.len() <= MAX_LIST
            && self.ignored.len() <= MAX_LIST
            && self.renames.len() <= MAX_LIST
    }
}

/// Profiles read from settings JSON: unusable entries and repeated names are dropped, at
/// most [`MAX_PROFILES`] kept.
pub fn from_json(v: &serde_json::Value) -> Vec<Profile> {
    let mut out: Vec<Profile> = Vec::new();
    for item in v.as_array().map(Vec::as_slice).unwrap_or_default() {
        if let Ok(mut p) = serde_json::from_value::<Profile>(item.clone())
            && p.is_valid()
        {
            p.name = p.name.trim().to_owned();
            if !out.iter().any(|x| x.name == p.name) && out.len() < MAX_PROFILES {
                out.push(p);
            }
        }
    }
    out
}

/// `Ok` with the trimmed name, or why it can't be used.
pub fn valid_name(name: &str) -> Result<&str, &'static str> {
    let name = name.trim();
    if name.is_empty() {
        Err("Type a name for the profile.")
    } else if name.chars().count() > MAX_NAME {
        Err("Use a shorter name (80 characters at most).")
    } else if name.chars().any(char::is_control) {
        Err("Use a name on one line.")
    } else {
        Ok(name)
    }
}

/// A change to the saved profiles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileEdit {
    /// Keep `profile` (replacing one of the same name).
    Save(Profile),
    /// Rename `from` to `to`.
    Rename { from: String, to: String },
    /// Delete the profile of this name.
    Delete(String),
}

/// Applies `edit` to `profiles`. Profiles are kept newest first, at most
/// [`MAX_PROFILES`].
///
/// # Errors
/// A message when a name is unusable or already taken (rename), or the profile is gone.
pub fn edit(profiles: &mut Vec<Profile>, edit: ProfileEdit) -> Result<(), String> {
    match edit {
        ProfileEdit::Save(mut p) => {
            p.name = valid_name(&p.name)?.to_owned();
            profiles.retain(|x| x.name != p.name);
            profiles.insert(0, p);
            profiles.truncate(MAX_PROFILES);
        }
        ProfileEdit::Rename { from, to } => {
            let to = valid_name(&to)?.to_owned();
            if to != from && profiles.iter().any(|p| p.name == to) {
                return Err(format!("A profile named “{to}” exists already."));
            }
            let p = profiles
                .iter_mut()
                .find(|p| p.name == from)
                .ok_or("That profile is no longer there.")?;
            p.name = to;
        }
        ProfileEdit::Delete(name) => profiles.retain(|p| p.name != name),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Setup {
        Setup {
            names_a: ["id", "amount", "memo"].map(String::from).to_vec(),
            names_b: ["id", "total", "memo"].map(String::from).to_vec(),
            keys: vec![0],
            ignored: vec![2],
            renames: vec![Rename {
                a: "amount".into(),
                b: "total".into(),
            }],
            trim: true,
            tolerance_on: true,
            tolerance: "0.5".into(),
            ..Setup::default()
        }
    }

    #[test]
    fn a_profile_gives_back_the_same_options() {
        let s = setup();
        let p = Profile::from_setup("  Orders daily  ", &s);
        assert_eq!(p.name, "Orders daily");
        assert_eq!(p.keys, ["id"]);
        assert_eq!(p.ignored, ["memo"]);
        assert_eq!(p.summary(), "key id · tolerance 0.5 · ignores spaces, memo");
        // Through JSON, onto files whose columns are in another order.
        let p: Profile = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        let mut other = Setup {
            names_a: ["memo", "id", "amount"].map(String::from).to_vec(),
            names_b: s.names_b.clone(),
            ..Setup::default()
        };
        assert!(p.apply(&mut other, "a.csv", "b.csv").is_empty());
        assert_eq!(other.keys, [1]);
        assert_eq!(other.ignored, [0]);
        let (mut want, got) = (s.options().unwrap(), other.options().unwrap());
        // The same columns are paired (by name), whatever their order.
        let pairs = |o: &rowray_core::compare::CompareOptions, s: &Setup| {
            let mut v: Vec<(String, String)> = o
                .columns
                .pairs
                .iter()
                .map(|p| (s.names_a[p.a].clone(), s.names_b[p.b].clone()))
                .collect();
            v.sort();
            v
        };
        assert_eq!(pairs(&want, &s), pairs(&got, &other));
        // Key, ignored column and every option are the same too.
        want.columns = got.columns.clone();
        want.key = got.key.clone();
        want.ignored = got.ignored.clone();
        assert_eq!(want, got);
    }

    #[test]
    fn missing_columns_are_named() {
        let p = Profile::from_setup("x", &setup());
        let mut s = Setup {
            names_a: ["ref", "amount"].map(String::from).to_vec(),
            names_b: ["ref", "amount"].map(String::from).to_vec(),
            ..Setup::default()
        };
        let missing = p.apply(&mut s, "a.csv", "b.csv");
        assert_eq!(
            missing,
            [
                "Key column “id” is not in a.csv. Choose another key.",
                "Column “memo” (not compared) is not in a.csv.",
                "Renamed column “total” is not in b.csv.",
            ]
        );
        assert!(s.keys.is_empty());
        assert!(s.options().is_err());
    }

    #[test]
    fn save_rename_and_delete() {
        let mut list = Vec::new();
        let p = |n: &str| Profile::from_setup(n, &setup());
        edit(&mut list, ProfileEdit::Save(p("one"))).unwrap();
        edit(&mut list, ProfileEdit::Save(p("two"))).unwrap();
        // Same name replaces, newest first.
        edit(&mut list, ProfileEdit::Save(p("one "))).unwrap();
        let names: Vec<_> = list.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["one", "two"]);
        assert!(edit(&mut list, ProfileEdit::Save(p("  "))).is_err());
        assert!(
            edit(
                &mut list,
                ProfileEdit::Rename {
                    from: "one".into(),
                    to: "two".into()
                }
            )
            .is_err()
        );
        edit(
            &mut list,
            ProfileEdit::Rename {
                from: "one".into(),
                to: "three".into(),
            },
        )
        .unwrap();
        edit(&mut list, ProfileEdit::Delete("two".into())).unwrap();
        let names: Vec<_> = list.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["three"]);
        assert!(valid_name(&"x".repeat(81)).is_err());
        assert!(valid_name("a\nb").is_err());
    }

    #[test]
    fn bad_saved_profiles_are_dropped() {
        let json = serde_json::json!([
            {"name": "ok", "keys": ["id"]},
            {"name": "ok", "keys": ["other"]},
            {"name": ""},
            {"name": "bad", "keys": "id"},
            7,
            {"name": " spaced ", "by_row": true}
        ]);
        let list = from_json(&json);
        let names: Vec<_> = list.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["ok", "spaced"]);
        assert_eq!(list[0].keys, ["id"]);
        // Fields left out get their defaults (columns paired by name).
        assert!(list[0].ignore_order);
        assert!(from_json(&serde_json::json!({"name": "x"})).is_empty());
    }
}
