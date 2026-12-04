//! Read-only memory mapping. The only module allowed to use `unsafe` (CLAUDE.md).
#![allow(unsafe_code)]

use std::fs::File;
use std::io;

use memmap2::Mmap;

/// A read-only memory map of a whole file.
#[derive(Debug)]
pub(crate) struct MappedFile {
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
        // remaining risk comes from other processes: `CsvSource` records size and modified
        // time at open, and `CsvSource::check_changed` lets the app offer a reload.
        // Covered by `tests/open.rs` (source bytes unchanged, change detection).
        let map = unsafe { Mmap::map(file)? };
        Ok(Self { map })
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
        drop(m);
        drop(f);
        std::fs::remove_file(&path).unwrap();
    }
}
