//! Read-only memory mapping. The only module allowed to use `unsafe` (CLAUDE.md).
#![allow(unsafe_code)]

use std::fs::File;
use std::io;

use memmap2::Mmap;

#[cfg(unix)]
mod guard;

/// A read-only memory map of a whole file.
#[derive(Debug)]
pub(crate) struct MappedFile {
    /// SIGBUS guard (Unix). Declared before `map` so it unregisters before the unmap.
    #[cfg(unix)]
    guard: Option<guard::Guard>,
    map: Mmap,
}

impl MappedFile {
    /// Maps `file` read-only. `file` must be a regular, non-empty file.
    pub(crate) fn map(file: &File) -> io::Result<Self> {
        // SAFETY: `Mmap::map` is unsafe because the bytes behind the returned slice can
        // change (or, after truncation on Unix, become unreadable and raise SIGBUS) if
        // another process modifies the file while it is mapped. Rowray never writes to a
        // source file and only maps read-only. Converted UTF-8 copies are private temp files
        // that Rowray writes completely before mapping and never touches again. The
        // remaining risk comes from other processes. On Unix the mapping is registered with
        // the SIGBUS guard (`guard.rs`, DECISIONS 010), which turns a read past a truncated
        // end into zero pages instead of a crash. Beyond that, `CsvSource` records size and
        // modified time at open, and `CsvSource::check_changed` lets the app offer a reload.
        // Covered by `tests/open.rs` (source bytes unchanged, change detection, truncation).
        let map = unsafe { Mmap::map(file)? };
        Ok(Self {
            #[cfg(unix)]
            guard: guard::Guard::register(map.as_ptr(), map.len()),
            map,
        })
    }

    /// `true` once a read hit a page the file no longer backs (it was truncated, or the
    /// volume reported an I/O error) and saw zeros instead. Always `false` on Windows, where
    /// a mapped file can't be truncated.
    pub(crate) fn faulted(&self) -> bool {
        #[cfg(unix)]
        {
            self.guard.as_ref().is_some_and(guard::Guard::faulted)
        }
        #[cfg(not(unix))]
        {
            false
        }
    }

    /// The mapped bytes.
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.map
    }

    /// Hints the OS that the mapping will be read front to back. Only a hint; failures are
    /// ignored.
    pub(crate) fn advise_sequential(&self) {
        #[cfg(unix)]
        {
            let _ = self.map.advise(memmap2::Advice::Sequential);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn maps_the_file_bytes() {
        let path = std::env::temp_dir().join(format!("rowray-mmap-{}.csv", std::process::id()));
        let mut f = File::create(&path).unwrap();
        f.write_all(b"a,b\n1,2\n").unwrap();
        drop(f);
        let f = File::open(&path).unwrap();
        let m = MappedFile::map(&f).unwrap();
        m.advise_sequential();
        assert_eq!(m.bytes(), b"a,b\n1,2\n");
        assert!(!m.faulted());
        drop(m);
        drop(f);
        std::fs::remove_file(&path).unwrap();
    }

    /// Truncating a mapped file and reading past the new end gives zeros, not SIGBUS.
    /// Covers the `unsafe` blocks in `guard.rs` (handler install, `mmap` over the range).
    #[cfg(unix)]
    #[test]
    fn read_past_truncation_is_zeros_not_sigbus() {
        const LEN: usize = 64 * 1024;
        let path = std::env::temp_dir().join(format!("rowray-sigbus-{}.csv", std::process::id()));
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        f.write_all(&[b'x'; LEN]).unwrap();
        let m = MappedFile::map(&f).unwrap();
        assert_eq!(m.bytes()[LEN - 1], b'x');
        f.set_len(100).unwrap();
        let b = m.bytes();
        assert_eq!(std::hint::black_box(b[LEN - 1]), 0);
        assert!(m.faulted());
        assert_eq!(b[50], b'x', "pages before the fault keep their content");
        assert!(b[100..].iter().all(|&c| c == 0 || c == b'x'));
        drop(m);
        // A new mapping of the truncated file starts unfaulted.
        let m2 = MappedFile::map(&f).unwrap();
        assert_eq!(m2.bytes().len(), 100);
        assert!(!m2.faulted());
        drop(m2);
        drop(f);
        std::fs::remove_file(&path).unwrap();
    }
}
