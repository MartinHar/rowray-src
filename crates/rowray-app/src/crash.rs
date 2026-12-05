//! Crash handling: a panic hook that saves a crash log and shows "Rowray hit a bug"
//! (adapted from Braceray).
//!
//! Release builds abort on panic (`panic = "abort"`), so the crashed process can't keep
//! running a UI. The hook writes the log to the settings folder and starts a second copy of
//! the binary with `--crash-report <log>`, which shows the dialog: "Open issue on GitHub"
//! opens a prefilled issue page in the browser, only when the user clicks it. Nothing is
//! sent automatically.
//!
//! **No cell values**: Rust's own panic messages can quote text, e.g. a string slice error
//! ends with "of `<the string>`". Everything in backticks, double quotes and quoted chars is
//! replaced with `…` before the message is written ([`redact`]), and the message is cut to
//! [`MAX_MESSAGE`] characters. The backtrace holds function names and addresses only.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Command-line flag of the crash dialog process.
pub const CRASH_REPORT_FLAG: &str = "--crash-report";
/// Hidden flag that panics at startup (to check the crash handler by hand).
pub const CRASH_TEST_FLAG: &str = "--crash-test";
/// Set to `1` to skip the dialog process (tests, scripted runs).
pub const NO_DIALOG_ENV: &str = "ROWRAY_NO_CRASH_DIALOG";
/// New-issue page, on the public download repo (the code repo is private).
pub const ISSUES_URL: &str = "https://github.com/MartinHar/rowray/issues/new";
/// Longest message kept, in characters.
pub const MAX_MESSAGE: usize = 300;
/// Crash logs kept in the directory (older ones are deleted).
const KEEP_LOGS: usize = 10;

static REPORTED: AtomicBool = AtomicBool::new(false);

/// Installs the panic hook. `dir` is where crash logs go (the settings folder); without
/// one the log goes to the temp directory.
pub fn install(dir: Option<PathBuf>) {
    std::panic::set_hook(Box::new(move |info| {
        // Only the first panic is reported; a panic while reporting must not loop.
        if REPORTED.swap(true, Ordering::SeqCst) {
            return;
        }
        let message = redact(&panic_message(info.payload()));
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_owned());
        let thread = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_owned();
        // Not the default hook: it would print the raw message (maybe a cell) to stderr.
        eprintln!("Rowray hit a bug at {location}: {message}");
        let backtrace = std::backtrace::Backtrace::force_capture().to_string();
        let report = CrashReport {
            message,
            location,
            thread,
            backtrace,
        };
        let dir = dir.clone().unwrap_or_else(std::env::temp_dir);
        match write_log(&dir, &report.log_text(unix_secs())) {
            Ok(path) => {
                eprintln!("Crash log saved to {}", path.display());
                if std::env::var_os(NO_DIALOG_ENV).is_none_or(|v| v != "1") {
                    spawn_dialog(&path);
                }
            }
            Err(e) => eprintln!("The crash log could not be saved: {e}"),
        }
    }));
}

/// Removes quoted text from a panic message and cuts it to [`MAX_MESSAGE`] characters:
/// `` `…` `` and `"…"` spans (closed or not) and quoted chars like `'é'` become `…`.
/// An apostrophe inside a word ("doesn't") stays.
pub fn redact(message: &str) -> String {
    let chars: Vec<char> = message.chars().collect();
    let mut out = String::with_capacity(message.len().min(MAX_MESSAGE * 4));
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let after_word = i > 0 && chars[i - 1].is_alphanumeric();
        if c == '`' || c == '"' {
            // Skip to the closing quote, or to the end if it never closes.
            let end = chars[i + 1..]
                .iter()
                .position(|&d| d == c)
                .map_or(chars.len(), |p| i + 1 + p + 1);
            out.push(c);
            out.push('…');
            if end <= chars.len() && chars.get(end - 1) == Some(&c) && end - 1 > i {
                out.push(c);
            }
            i = end;
        } else if c == '\'' && !after_word {
            // A Debug-printed char: 'x', '\n', '\u{e9}'.
            let close = chars[i + 1..]
                .iter()
                .take(12)
                .position(|&d| d == '\'')
                .map(|p| i + 1 + p);
            match close {
                Some(end) if end > i + 1 => {
                    out.push_str("'…'");
                    i = end + 1;
                }
                _ => {
                    out.push(c);
                    i += 1;
                }
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    if out.chars().count() > MAX_MESSAGE {
        let cut: String = out.chars().take(MAX_MESSAGE).collect();
        return format!("{cut}…");
    }
    out
}

/// What a crash log and the issue link contain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrashReport {
    /// The panic message, after [`redact`].
    pub message: String,
    /// `file:line:column` of the panic.
    pub location: String,
    /// Name of the panicking thread.
    pub thread: String,
    /// Captured backtrace (addresses only in stripped release builds).
    pub backtrace: String,
}

impl CrashReport {
    /// Text of the crash log file.
    pub fn log_text(&self, unix_secs: u64) -> String {
        let mut s = String::new();
        // `write!` to a String can't fail.
        let _ = writeln!(s, "Rowray crash report");
        let _ = writeln!(s, "version: {}", env!("CARGO_PKG_VERSION"));
        let _ = writeln!(s, "os: {} {}", std::env::consts::OS, std::env::consts::ARCH);
        let _ = writeln!(s, "time (unix): {unix_secs}");
        let _ = writeln!(s, "thread: {}", self.thread);
        let _ = writeln!(s, "location: {}", self.location);
        let _ = writeln!(s, "message: {}", self.message);
        let _ = write!(s, "\nbacktrace:\n{}", self.backtrace);
        s
    }

    /// Reads the fields back from a crash log (for the dialog process).
    pub fn parse_log(text: &str) -> CrashReport {
        let field = |name: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(name))
                .unwrap_or("")
                .trim()
                .to_owned()
        };
        CrashReport {
            message: field("message:"),
            location: field("location:"),
            thread: field("thread:"),
            backtrace: text
                .split_once("\nbacktrace:\n")
                .map(|(_, b)| b.to_owned())
                .unwrap_or_default(),
        }
    }

    /// A new-issue URL with title and body filled in (message and location, no file
    /// contents, no backtrace; the user attaches the log if they want).
    pub fn issue_url(&self) -> String {
        let first_line: String = self
            .message
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(80)
            .collect();
        let title = format!("Crash: {first_line}");
        let body = format!(
            "**What I was doing:**\n\n(please describe)\n\n**Crash details**\n\
             - Version: {}\n- OS: {} {}\n- Thread: {}\n- Location: `{}`\n\n```\n{}\n```\n\n\
             The full log (with backtrace) is in the crash log file; attach it if you like.\n",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            self.thread,
            self.location,
            self.message
        );
        format!(
            "{ISSUES_URL}?title={}&body={}",
            percent_encode(&title),
            percent_encode(&body)
        )
    }
}

fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "(no message)".to_owned()
    }
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Writes `crash-<unix nanoseconds>.log` into `dir` (created if needed) and deletes all
/// but the newest [`KEEP_LOGS`] crash logs there. The fixed-width name sorts in time order.
pub fn write_log(dir: &Path, text: &str) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let mut nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut tries = 0;
    let path = loop {
        let path = dir.join(format!("crash-{nanos:020}.log"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                io::Write::write_all(&mut f, text.as_bytes())?;
                break path;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < 1000 => {
                nanos += 1;
                tries += 1;
            }
            Err(e) => return Err(e),
        }
    };
    prune_logs(dir);
    Ok(path)
}

/// Best effort: old logs that can't be listed or removed just stay.
fn prune_logs(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut logs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with("crash-") && name.ends_with(".log")
        })
        .map(|e| e.path())
        .collect();
    if logs.len() <= KEEP_LOGS {
        return;
    }
    logs.sort();
    for path in &logs[..logs.len() - KEEP_LOGS] {
        let _ = std::fs::remove_file(path);
    }
}

fn spawn_dialog(log: &Path) {
    if let Ok(exe) = std::env::current_exe() {
        // Detached: this process aborts right after the hook returns.
        let _ = Command::new(exe).arg(CRASH_REPORT_FLAG).arg(log).spawn();
    }
}

/// Body of `rowray --crash-report <log>`: shows the dialog, opens the issue page only if
/// the user asks.
pub fn run_dialog(log: &Path) {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let report = CrashReport::parse_log(&text);
    let description = format!(
        "Rowray hit a bug and had to close. Your files were not changed.\n\n{}\n\n\
         Log saved to:\n{}\n\n\"Open issue on GitHub\" opens a prefilled issue in your \
         browser. Nothing is sent automatically.",
        report.message,
        log.display()
    );
    let open = "Open issue on GitHub".to_owned();
    let choice = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Rowray hit a bug")
        .set_description(description)
        .set_buttons(rfd::MessageButtons::OkCancelCustom(
            open.clone(),
            "Close".to_owned(),
        ))
        .show();
    if choice == rfd::MessageDialogResult::Custom(open) {
        open_url(&report.issue_url());
    }
}

/// Opens `url` in the default browser with the OS tool (only on the user's click).
pub fn open_url(url: &str) {
    let result = if cfg!(target_os = "macos") {
        Command::new("open").arg(url).spawn()
    } else if cfg!(windows) {
        // `start` would treat `&` in the URL as a command separator; this doesn't.
        Command::new("rundll32")
            .arg("url.dll,FileProtocolHandler")
            .arg(url)
            .spawn()
    } else {
        Command::new("xdg-open").arg(url).spawn()
    };
    if let Err(e) = result {
        eprintln!("can't open the browser: {e}");
    }
}

/// Percent-encodes everything except RFC 3986 unreserved characters.
pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

#[cfg(test)]
#[path = "crash_tests.rs"]
mod tests;
