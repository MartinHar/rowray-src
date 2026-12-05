//! `CsvSource::open` against every `gen-fixtures` variant, plus source safety, temp-file
//! cleanup, cancel and change detection.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use gen_fixtures::manifest::Variant;
use rowray_core::{
    CancelToken, CsvSource, Error, FileChange, LineEnding, OpenOptions, Progress, TextEncoding,
    Warning,
};

/// A temporary folder, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p =
            std::env::temp_dir().join(format!("rowray-open-{name}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn options(temp: &Path) -> OpenOptions {
    OpenOptions {
        temp_dir: Some(temp.to_path_buf()),
        ..OpenOptions::default()
    }
}

fn open(path: &Path, opts: &OpenOptions) -> Result<CsvSource, Error> {
    CsvSource::open(path, opts, &CancelToken::new(), &Progress::default())
}

fn entries(dir: &Path) -> usize {
    fs::read_dir(dir).map_or(0, |d| d.count())
}

/// Bytes and modified time, to prove a file was not touched.
fn fingerprint(path: &Path) -> (Vec<u8>, SystemTime) {
    (
        fs::read(path).unwrap(),
        fs::metadata(path).unwrap().modified().unwrap(),
    )
}

fn check_variant(v: &Variant, dir: &TempDir, opts: &OpenOptions) {
    let path = dir.path(&v.file);
    let before = fingerprint(&path);
    let result = open(&path, opts);
    match v.encoding.as_str() {
        "empty" => assert!(matches!(result, Err(Error::EmptyFile)), "{}", v.file),
        "binary" => assert!(matches!(result, Err(Error::Binary)), "{}", v.file),
        enc => {
            let s = result.unwrap_or_else(|e| panic!("{}: {e}", v.file));
            let (want_enc, want_bom) = match enc {
                "utf-8" => (TextEncoding::Utf8, false),
                "utf-8-bom" => (TextEncoding::Utf8, true),
                "utf-16le" => (TextEncoding::Utf16Le, true),
                "utf-16be" => (TextEncoding::Utf16Be, true),
                "windows-1252" => (TextEncoding::Windows1252, false),
                other => panic!("unknown encoding {other} in manifest"),
            };
            assert_eq!(s.encoding(), want_enc, "{} encoding", v.file);
            assert_eq!(s.has_bom(), want_bom, "{} BOM", v.file);
            assert_eq!(
                s.is_converted(),
                want_enc != TextEncoding::Utf8,
                "{}",
                v.file
            );
            let d = s.dialect();
            let want_delim = v.delimiter.as_deref().unwrap().as_bytes()[0];
            assert_eq!(d.delimiter, want_delim, "{} delimiter", v.file);
            assert_eq!(d.has_header, v.has_header, "{} header", v.file);
            let want_le = match v.line_ending.as_deref() {
                Some("lf") => Some(LineEnding::Lf),
                Some("crlf") => Some(LineEnding::CrLf),
                other => panic!("unexpected line ending {other:?}"),
            };
            assert_eq!(d.line_ending, want_le, "{} line ending", v.file);
            assert!(s.warnings().is_empty(), "{}: {:?}", v.file, s.warnings());
            assert_eq!(s.check_changed(), FileChange::Unchanged);
            assert_eq!(s.file_len(), before.0.len() as u64);
            // `health.csv` holds invalid bytes on purpose, between the detection samples.
            let invalid = v
                .checks
                .as_ref()
                .is_some_and(|c| !c.invalid_utf8_rows.is_empty());
            assert!(
                invalid || std::str::from_utf8(s.bytes()).is_ok(),
                "{} is UTF-8",
                v.file
            );
        }
    }
    assert!(fingerprint(&path) == before, "{} was modified", v.file);
}

#[test]
fn every_variant_is_detected_as_its_manifest_says() {
    let dir = TempDir::new("variants");
    let temp = TempDir::new("variants-tmp");
    let m = gen_fixtures::variants::generate(&dir.0, gen_fixtures::DEFAULT_SEED).unwrap();
    assert!(m.files.len() >= 19);
    for v in &m.files {
        check_variant(v, &dir, &options(&temp.0));
    }
    // Every converted copy was removed when its source was dropped.
    assert_eq!(entries(&temp.0), 0);
}

#[test]
fn converted_text_matches_the_utf8_original() {
    let dir = TempDir::new("same");
    let temp = TempDir::new("same-tmp");
    gen_fixtures::variants::generate(&dir.0, gen_fixtures::DEFAULT_SEED).unwrap();
    let original = fs::read(dir.path("comma_lf.csv")).unwrap();
    for file in [
        "utf8_bom.csv",
        "utf16le.csv",
        "utf16be.csv",
        "windows1252.csv",
    ] {
        let s = open(&dir.path(file), &options(&temp.0)).unwrap();
        assert!(s.bytes() == original.as_slice(), "{file}");
    }
}

#[test]
fn utf16_without_bom_is_detected() {
    let dir = TempDir::new("utf16");
    let text = "id;name\n1;Ձ\n2;Ann\n";
    for (file, bytes, want) in [
        (
            "le.csv",
            text.encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
            TextEncoding::Utf16Le,
        ),
        (
            "be.csv",
            text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            TextEncoding::Utf16Be,
        ),
    ] {
        fs::write(dir.path(file), bytes).unwrap();
        let s = open(&dir.path(file), &options(&dir.0.join("tmp"))).unwrap();
        assert_eq!(s.encoding(), want);
        assert!(!s.has_bom());
        assert_eq!(s.bytes(), text.as_bytes());
        assert_eq!(s.dialect().delimiter, b';');
    }
}

#[test]
fn overrides_replace_detection() {
    let dir = TempDir::new("override");
    let path = dir.path("data.csv");
    fs::write(&path, "id;name\n1;Zoë\n").unwrap();
    let opts = OpenOptions {
        encoding: Some(TextEncoding::Windows1252),
        delimiter: Some(b','),
        has_header: Some(false),
        temp_dir: Some(dir.path("tmp")),
    };
    let s = open(&path, &opts).unwrap();
    assert!(s.is_converted());
    assert_eq!(s.dialect().delimiter, b',');
    assert!(!s.dialect().has_header);
    // UTF-8 "ë" read as Windows-1252 is "Ã«".
    assert_eq!(s.bytes(), "id;name\n1;ZoÃ«\n".as_bytes());
}

#[test]
fn replaced_characters_are_counted_and_reported() {
    let dir = TempDir::new("replaced");
    let path = dir.path("bad16.csv");
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend("a,b\n".encode_utf16().flat_map(u16::to_le_bytes));
    bytes.extend_from_slice(&[0x00, 0xD8]); // unpaired surrogate
    fs::write(&path, &bytes).unwrap();
    let s = open(&path, &options(&dir.path("tmp"))).unwrap();
    assert_eq!(s.warnings(), &[Warning::ReplacedCharacters { count: 1 }]);
    assert!(
        s.warnings()[0]
            .to_string()
            .starts_with("1 invalid character sequence is")
    );
}

#[test]
fn clear_errors_for_bad_paths() {
    let dir = TempDir::new("errors");
    let missing = open(&dir.path("nope.csv"), &OpenOptions::default());
    assert!(matches!(missing, Err(Error::NotFound { .. })));
    assert!(matches!(
        open(&dir.0, &OpenOptions::default()),
        Err(Error::IsFolder { .. })
    ));
    fs::write(dir.path("bom.csv"), b"\xEF\xBB\xBF").unwrap();
    assert!(matches!(
        open(&dir.path("bom.csv"), &OpenOptions::default()),
        Err(Error::EmptyFile)
    ));
    fs::write(dir.path("u32.csv"), b"\xFF\xFE\0\0a\0\0\0").unwrap();
    let e = open(&dir.path("u32.csv"), &OpenOptions::default()).unwrap_err();
    assert!(e.to_string().starts_with("This file is UTF-32 LE."), "{e}");
}

#[cfg(unix)]
#[test]
fn permission_denied_is_clear() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("perm");
    let path = dir.path("locked.csv");
    fs::write(&path, "a\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let r = open(&path, &OpenOptions::default());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    // Root can read anything; the error only shows for normal users.
    if let Err(e) = r {
        assert!(matches!(e, Error::PermissionDenied { .. }), "{e}");
    }
}

#[test]
fn cancel_during_conversion_leaves_no_temp_files() {
    let dir = TempDir::new("cancel");
    let path = dir.path("w1252.csv");
    fs::write(&path, b"name\ncaf\xE9\n").unwrap();
    let temp = dir.path("tmp");
    let token = CancelToken::new();
    token.cancel();
    let r = CsvSource::open(&path, &options(&temp), &token, &Progress::default());
    assert!(matches!(r, Err(Error::Cancelled)));
    assert_eq!(entries(&temp), 0);
}

#[test]
fn temp_copy_lives_as_long_as_the_source() {
    let dir = TempDir::new("life");
    let path = dir.path("w1252.csv");
    fs::write(&path, b"name\ncaf\xE9\n").unwrap();
    let temp = dir.path("tmp");
    let progress = Progress::default();
    let s = CsvSource::open(&path, &options(&temp), &CancelToken::new(), &progress).unwrap();
    assert_eq!(progress.fraction(), 1.0);
    assert_eq!(entries(&temp), 2, "data + lock");
    // A cleanup at start of another Rowray process keeps a copy in use.
    assert_eq!(rowray_core::cleanup_stale_in(&temp, Duration::ZERO), 0);
    assert_eq!(s.bytes(), "name\ncafé\n".as_bytes());
    drop(s);
    assert_eq!(entries(&temp), 0);
}

#[test]
fn changes_on_disk_are_detected() {
    let dir = TempDir::new("change");
    let path = dir.path("data.csv");
    fs::write(&path, "a,b\n1,2\n").unwrap();
    let s = open(&path, &OpenOptions::default()).unwrap();
    assert_eq!(s.check_changed(), FileChange::Unchanged);

    // Same size, new modified time.
    let f = fs::OpenOptions::new().write(true).open(&path).unwrap();
    f.set_modified(SystemTime::now() + Duration::from_secs(5))
        .unwrap();
    drop(f);
    assert_eq!(s.check_changed(), FileChange::Modified);

    // Larger.
    let s = open(&path, &OpenOptions::default()).unwrap();
    let mut f = fs::OpenOptions::new().append(true).open(&path).unwrap();
    std::io::Write::write_all(&mut f, b"3,4\n").unwrap();
    drop(f);
    assert_eq!(s.check_changed(), FileChange::Modified);
    drop(s);

    // Truncated and removed (Windows refuses both while the file is mapped).
    #[cfg(unix)]
    {
        let s = open(&path, &OpenOptions::default()).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(2)
            .unwrap();
        assert_eq!(s.check_changed(), FileChange::Truncated);
        fs::remove_file(&path).unwrap();
        assert_eq!(s.check_changed(), FileChange::Missing);
    }
}

#[test]
fn large_file_warning() {
    let dir = TempDir::new("large");
    let path = dir.path("big.csv");
    // Sparse: no real disk use. Zeros would be "binary", so force UTF-8.
    let f = fs::File::create(&path).unwrap();
    f.set_len(rowray_core::LARGE_FILE_BYTES + 1).unwrap();
    drop(f);
    let opts = OpenOptions {
        encoding: Some(TextEncoding::Utf8),
        ..OpenOptions::default()
    };
    let s = open(&path, &opts).unwrap();
    assert_eq!(
        s.warnings(),
        &[Warning::LargeFile {
            bytes: rowray_core::LARGE_FILE_BYTES + 1
        }]
    );
    assert!(
        s.warnings()[0]
            .to_string()
            .starts_with("This file is 1.1 GB.")
    );
}

/// Opening the 1 GB reference file (`gen-fixtures all`) only samples it, so it is quick.
/// Run with `cargo test --release -p rowray-core --test open -- --ignored --nocapture`.
#[test]
#[ignore = "needs fixtures-data/transactions_1g.csv"]
fn reference_file_opens_quickly() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data/transactions_1g.csv");
    let start = std::time::Instant::now();
    let s = open(&path, &OpenOptions::default()).unwrap();
    let took = start.elapsed();
    println!("opened {} bytes in {took:?}", s.file_len());
    assert_eq!(s.encoding(), TextEncoding::Utf8);
    assert_eq!(s.dialect().delimiter, b',');
    assert!(s.dialect().has_header);
    assert!(s.warnings().is_empty());
    assert!(took < Duration::from_millis(200), "{took:?}");
}

/// Conversion speed: the 100 MB fixture forced to Windows-1252 (a full UTF-8 copy).
/// Run with `cargo test --release -p rowray-core --test open -- --ignored --nocapture`.
#[test]
#[ignore = "needs fixtures-data/transactions_100m.csv"]
fn conversion_speed_100m() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures-data/transactions_100m.csv");
    let temp = TempDir::new("speed");
    let opts = OpenOptions {
        encoding: Some(TextEncoding::Windows1252),
        ..options(&temp.0)
    };
    let start = std::time::Instant::now();
    let s = open(&path, &opts).unwrap();
    let took = start.elapsed();
    let mb = s.file_len() as f64 / 1e6;
    println!(
        "converted {mb:.0} MB in {took:?} ({:.0} MB/s)",
        mb / took.as_secs_f64()
    );
    assert!(s.is_converted());
}

/// Another program cuts the file while it is open: reads past the new end see zeros instead
/// of crashing the app (SIGBUS guard), and the source reports the truncation.
#[cfg(unix)]
#[test]
fn truncated_while_open_reads_zeros_and_reports_it() {
    let dir = TempDir::new("cut");
    let path = dir.path("data.csv");
    let text = "id,note\n".to_owned() + &"1,abcdefgh\n".repeat(50_000);
    fs::write(&path, &text).unwrap();
    let s = open(&path, &OpenOptions::default()).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(100)
        .unwrap();
    let last = std::hint::black_box(s.bytes()[text.len() - 2]);
    assert_eq!(last, 0);
    // Grows back to the same size: still reported, the zeros were read.
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(text.len() as u64)
        .unwrap();
    assert_eq!(s.check_changed(), FileChange::Truncated);
}
