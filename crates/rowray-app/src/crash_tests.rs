use super::*;

fn report() -> CrashReport {
    CrashReport {
        message: "index out of bounds: the len is 3 but the index is 7".into(),
        location: "crates/x/src/a.rs:10:5".into(),
        thread: "main".into(),
        backtrace: "   0: foo\n   1: bar\n".into(),
    }
}

#[test]
fn log_round_trips() {
    let r = report();
    let text = r.log_text(1_700_000_000);
    assert!(text.starts_with("Rowray crash report\n"));
    assert!(text.contains("time (unix): 1700000000"));
    assert_eq!(CrashReport::parse_log(&text), r);
}

#[test]
fn redact_removes_quoted_text() {
    // Rust's own string slice panic quotes the string, which could be a cell.
    let s = "byte index 5 is not a char boundary; it is inside 'é' (bytes 4..6) of `ACME-0042é`";
    let r = redact(s);
    assert_eq!(
        r,
        "byte index 5 is not a char boundary; it is inside '…' (bytes 4..6) of `…`"
    );
    assert_eq!(
        redact(r#"bad value "123-45-6789" in row"#),
        r#"bad value "…" in row"#
    );
    assert_eq!(redact("'\\n' and '\\u{e9}'"), "'…' and '…'");
    // Unclosed quotes hide the rest.
    assert_eq!(redact("value `secret and more"), "value `…");
    assert_eq!(redact("value \"secret"), "value \"…");
    // Apostrophes in words and numbers stay.
    assert_eq!(
        redact("doesn't fit: the len is 3 but the index is 7"),
        "doesn't fit: the len is 3 but the index is 7"
    );
    assert_eq!(redact(""), "");
}

#[test]
fn redact_cuts_long_messages() {
    let r = redact(&"x".repeat(5_000));
    assert_eq!(r.chars().count(), MAX_MESSAGE + 1);
    assert!(r.ends_with('…'));
}

#[test]
fn percent_encoding() {
    assert_eq!(percent_encode("a b&c=d/é~"), "a%20b%26c%3Dd%2F%C3%A9~");
}

#[test]
fn issue_url_is_prefilled_and_encoded() {
    let url = report().issue_url();
    assert!(
        url.starts_with("https://github.com/MartinHar/rowray/issues/new?title=Crash%3A%20index")
    );
    assert!(url.contains("&body="));
    assert!(url.contains("crates%2Fx%2Fsrc%2Fa.rs%3A10%3A5"));
    assert_eq!(url.matches('?').count(), 1);
    assert_eq!(url.matches('&').count(), 1);
    assert!(!url.contains(' ') && !url.contains('\n'));
    // The backtrace stays in the log only.
    assert!(!url.contains("bar"));
}

#[test]
fn writes_logs_and_keeps_the_newest() {
    let dir = std::env::temp_dir().join(format!(
        "rowray-crash-test-{}-{}",
        std::process::id(),
        unix_secs()
    ));
    let mut paths = Vec::new();
    for i in 0..(KEEP_LOGS + 3) {
        paths.push(write_log(&dir, &format!("log {i}")).unwrap());
    }
    assert_eq!(std::fs::read_to_string(&paths[0]).ok(), None);
    let last = paths.last().unwrap();
    assert_eq!(
        std::fs::read_to_string(last).unwrap(),
        format!("log {}", KEEP_LOGS + 2)
    );
    let count = std::fs::read_dir(&dir).unwrap().count();
    assert_eq!(count, KEEP_LOGS);
    let _ = std::fs::remove_dir_all(&dir);
}
