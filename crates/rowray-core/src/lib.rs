//! Rowray core engine: loading, parsing, row index, search, sort, stats, compare and checks.
//!
//! No UI dependencies; everything here is unit-testable.

/// Version of the core crate, shown in the app's About box.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    #[test]
    fn smoke_version_is_set() {
        assert!(!super::VERSION.is_empty());
    }
}
