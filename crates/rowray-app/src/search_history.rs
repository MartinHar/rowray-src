//! Recent searches, kept in memory only while Rowray runs (DECISIONS 016, Martin's choice
//! 2026-12-05). A search may be a value from a file (an ID, a name), so it is never written
//! to disk.

/// Most searches kept in the history.
pub const MAX_SEARCH_HISTORY: usize = 20;
/// Longest search kept in the history, in characters.
pub const MAX_SEARCH_CHARS: usize = 500;

/// Recent searches, newest first. Lives as long as the app; never saved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchHistory {
    items: Vec<String>,
}

impl SearchHistory {
    /// The searches, newest first.
    pub fn items(&self) -> &[String] {
        &self.items
    }

    /// Puts `text` first (once), keeping at most [`MAX_SEARCH_HISTORY`]. Empty or very long
    /// text isn't kept.
    pub fn add(&mut self, text: &str) {
        if text.is_empty() || text.chars().count() > MAX_SEARCH_CHARS {
            return;
        }
        self.items.retain(|t| t != text);
        self.items.insert(0, text.to_owned());
        self.items.truncate(MAX_SEARCH_HISTORY);
    }

    /// Forgets every search.
    pub fn clear(&mut self) {
        self.items.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_unique_and_capped() {
        let mut h = SearchHistory::default();
        for i in 0..30 {
            h.add(&format!("q{i}"));
        }
        h.add("q12");
        h.add("");
        h.add(&"x".repeat(MAX_SEARCH_CHARS + 1));
        assert_eq!(h.items().len(), MAX_SEARCH_HISTORY);
        assert_eq!(h.items()[..2], ["q12", "q29"]);
        assert_eq!(h.items().iter().filter(|t| *t == "q12").count(), 1);
        h.clear();
        assert!(h.items().is_empty());
    }
}
