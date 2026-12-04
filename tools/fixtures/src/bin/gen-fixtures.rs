//! `gen-fixtures`: deterministic CSV test data. See `tools/fixtures/README.md`.

use gen_fixtures::size::parse_size;
use gen_fixtures::{DEFAULT_SEED, all, compare, transactions, variants};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

const USAGE: &str = "\
gen-fixtures — deterministic CSV test data for Rowray

USAGE:
  gen-fixtures all          --out DIR  [--max-size 1g] [--seed N]
  gen-fixtures transactions --out FILE --size SIZE     [--seed N]
  gen-fixtures variants     --out DIR                  [--seed N]
  gen-fixtures compare      --out DIR  (--rows N | --size SIZE) [--changes N] [--seed N]

Sizes: 500, 10k, 100m, 1g (binary units). Same options and seed give identical bytes.
-q hides progress.";

#[derive(Default)]
struct Args {
    out: Option<PathBuf>,
    size: Option<u64>,
    max_size: Option<u64>,
    rows: Option<u64>,
    changes: Option<u64>,
    seed: Option<u64>,
    quiet: bool,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        let number = |v: &String| {
            v.parse::<u64>()
                .map_err(|_| format!("{flag}: '{v}' is not a number"))
        };
        match flag.as_str() {
            "--out" => a.out = Some(PathBuf::from(value()?)),
            "--size" => a.size = Some(parse_size(value()?)?),
            "--max-size" => a.max_size = Some(parse_size(value()?)?),
            "--rows" => a.rows = Some(number(value()?)?),
            "--changes" => a.changes = Some(number(value()?)?),
            "--seed" => a.seed = Some(number(value()?)?),
            "-q" | "--quiet" => a.quiet = true,
            other => return Err(format!("unknown option '{other}'")),
        }
    }
    Ok(a)
}

fn run(cmd: &str, a: Args) -> Result<(), String> {
    let seed = a.seed.unwrap_or(DEFAULT_SEED);
    let out = a.out.ok_or("--out is required")?;
    let quiet = a.quiet;
    let log = move |s: &str| {
        if !quiet {
            eprintln!("  {s}");
        }
    };
    let io = |e: std::io::Error| format!("{}: {e}", "write failed");
    match cmd {
        "all" => all::generate(&out, a.max_size.unwrap_or(1 << 30), seed, &log).map_err(io),
        "transactions" => {
            let size = a.size.ok_or("--size is required")?;
            let m = transactions::generate(&out, size, seed).map_err(io)?;
            log(&format!("{} rows, {} bytes", m.rows, m.bytes));
            Ok(())
        }
        "variants" => variants::generate(&out, seed).map(|_| ()).map_err(io),
        "compare" => {
            let rows = match (a.rows, a.size) {
                (Some(r), _) => r,
                (None, Some(s)) => compare::rows_for_size(s),
                (None, None) => return Err("--rows or --size is required".into()),
            };
            let changes = a.changes.unwrap_or(100);
            let m = compare::generate(
                &out,
                compare::Opts {
                    rows,
                    changes,
                    seed,
                },
            )
            .map_err(io)?;
            log(&format!("A {} rows, B {} rows", m.rows_a, m.rows_b));
            Ok(())
        }
        other => Err(format!("unknown command '{other}'")),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if cmd == "-h" || cmd == "--help" {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let start = Instant::now();
    match parse(&args[1..]).and_then(|a| run(cmd, a)) {
        Ok(()) => {
            eprintln!("done in {:.2} s", start.elapsed().as_secs_f64());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}
