//! `all`: the whole catalogue into one folder.

use crate::size::size_label;
use crate::{compare, transactions, variants};
use std::io;
use std::path::Path;

/// `transactions` sizes in the catalogue; the largest is the 1 GB reference file.
pub const SIZES: [u64; 4] = [10 << 10, 1 << 20, 100 << 20, 1 << 30];
/// Rows and changes of the small compare pair.
pub const SMALL_PAIR: (u64, u64) = (2_000, 100);
/// Changes in the big compare pair.
pub const BIG_PAIR_CHANGES: u64 = 2_000;

/// Writes the catalogue into `out`. Sizes above `max_size` are skipped (the smallest
/// `transactions` file is always written); the big compare pair is `max_size` per file,
/// capped at 1 GB, and only when `max_size` is at least 100 MB.
pub fn generate(out: &Path, max_size: u64, seed: u64, log: &dyn Fn(&str)) -> io::Result<()> {
    std::fs::create_dir_all(out)?;
    for (n, &size) in SIZES.iter().enumerate() {
        if n > 0 && size > max_size {
            continue;
        }
        let path = out.join(format!("transactions_{}.csv", size_label(size)));
        let m = transactions::generate(&path, size, seed)?;
        log(&format!("{} ({} rows)", path.display(), m.rows));
    }
    variants::generate(&out.join("variants"), seed)?;
    log(&format!("{}", out.join("variants").display()));
    let (rows, changes) = SMALL_PAIR;
    let small = out.join("compare").join("small");
    compare::generate(
        &small,
        compare::Opts {
            rows,
            changes,
            seed,
        },
    )?;
    log(&format!("{}", small.display()));
    if max_size >= 100 << 20 {
        let size = max_size.min(1 << 30);
        let dir = out.join("compare").join(size_label(size));
        let rows = compare::rows_for_size(size);
        let changes = BIG_PAIR_CHANGES;
        compare::generate(
            &dir,
            compare::Opts {
                rows,
                changes,
                seed,
            },
        )?;
        log(&format!("{} ({rows} rows per file)", dir.display()));
    }
    Ok(())
}
