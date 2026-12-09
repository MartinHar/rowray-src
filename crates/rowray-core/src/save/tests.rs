use std::path::PathBuf;

use super::*;
use crate::convert::convert_to_utf8;
use crate::dialect::detect_dialect;
use crate::edit::{CellAt, Edits, RowId};
use crate::encoding::TextEncoding;
use crate::index::RowIndex;

fn index(text: &[u8]) -> RowIndex {
    RowIndex::build(
        text,
        &detect_dialect(text),
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap()
}

fn edit(text: &[u8], idx: &RowIndex, e: &mut Edits, row: u32, field: usize, v: &str) {
    let d = detect_dialect(text).delimiter;
    let at = CellAt {
        row: RowId::file(row),
        field,
    };
    e.set(&Rows::new(text, idx, d), at, v.as_bytes());
}

fn save(text: &[u8], idx: &RowIndex, e: &Edits, format: SaveFormat) -> Vec<u8> {
    let rows = Rows::new(text, idx, detect_dialect(text).delimiter).with_edits(e);
    let mut out = Vec::new();
    write_rows(
        rows,
        format,
        &mut out,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    out
}

const UTF8: SaveFormat = SaveFormat {
    encoding: TextEncoding::Utf8,
    bom: false,
};

#[test]
fn no_edits_gives_the_same_bytes() {
    for text in [
        &b"a,b\n1,2\n"[..],
        b"a,b\r\n1,2\r\n3,4",
        b"a,b\r1,2\r",
        b"\n\na,b\n\n1,\"x\ny\"\n\n\n",
        b"a,b\n1,\"open\n2,3\n",
        b"a;b\n1;2;3\n4\n",
    ] {
        let idx = index(text);
        assert_eq!(save(text, &idx, &Edits::new(), UTF8), text, "{text:?}");
    }
}

#[test]
fn invalid_utf8_runs_longer_than_a_copy_step_are_copied() {
    // Continuation bytes only: no character boundary anywhere (a file read as UTF-8 with
    // invalid bytes is copied as it is).
    let mut text = b"a\n".to_vec();
    text.extend(std::iter::repeat_n(0x80u8, (9 << 20) + 5));
    text.push(b'\n');
    let idx = index(&text);
    assert_eq!(save(&text, &idx, &Edits::new(), UTF8), text);
}

#[test]
fn edited_records_keep_their_line_end_and_others_their_bytes() {
    let text = b"id,v\r\n1,\"a\"\r\n2,b\r\n\r\n3,c";
    let idx = index(text);
    let mut e = Edits::new();
    edit(text, &idx, &mut e, 0, 1, "x,y");
    edit(text, &idx, &mut e, 2, 1, "q\"");
    assert_eq!(
        save(text, &idx, &e, UTF8),
        b"id,v\r\n1,\"x,y\"\r\n2,b\r\n\r\n3,\"q\"\"\""
    );
    // An unterminated quote runs to the end; its text has no line end of its own.
    let text = b"a,b\n1,\"open\n";
    let idx = index(text);
    let mut e = Edits::new();
    edit(text, &idx, &mut e, 0, 0, "9");
    assert_eq!(save(text, &idx, &e, UTF8), b"a,b\n9,\"open\n\"");
}

#[test]
fn encodings_round_trip_and_keep_the_bom() {
    let original = "name,city\nZoë,Köln\n\"Dupont, É\",Montréal\n";
    let cases = [
        (TextEncoding::Utf16Le, true),
        (TextEncoding::Utf16Be, true),
        (TextEncoding::Windows1252, false),
    ];
    for (enc, bom) in cases {
        let mut bytes = if bom { enc.bom().to_vec() } else { Vec::new() };
        bytes.extend(match enc {
            TextEncoding::Utf16Le => original.encode_utf16().flat_map(u16::to_le_bytes).collect(),
            TextEncoding::Utf16Be => original.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            _ => encoding_rs::WINDOWS_1252.encode(original).0.into_owned(),
        });
        let skip = if bom { enc.bom().len() } else { 0 };
        let (text, stats) = convert_to_utf8(&bytes[skip..], enc);
        assert_eq!(stats.replaced, 0);
        let idx = index(&text);
        let format = SaveFormat { encoding: enc, bom };
        assert_eq!(save(&text, &idx, &Edits::new(), format), bytes, "{enc:?}");
        let mut e = Edits::new();
        edit(&text, &idx, &mut e, 0, 1, "Zürich");
        let got = save(&text, &idx, &e, format);
        let (back, _) = convert_to_utf8(&got[skip..], enc);
        assert_eq!(
            String::from_utf8(back).unwrap(),
            original.replace("Köln", "Zürich"),
            "{enc:?}"
        );
    }
}

#[test]
fn every_windows_1252_byte_round_trips() {
    let mut bytes: Vec<u8> = b"a\n".to_vec();
    bytes.extend((0x20..=0xFFu8).filter(|&b| b != b'"' && b != b',' && b != 0x7F));
    bytes.push(b'\n');
    let (text, _) = convert_to_utf8(&bytes, TextEncoding::Windows1252);
    let idx = index(&text);
    let format = SaveFormat {
        encoding: TextEncoding::Windows1252,
        bom: false,
    };
    assert_eq!(save(&text, &idx, &Edits::new(), format), bytes);
}

#[test]
fn unencodable_cells_are_counted_with_the_first() {
    let text = b"a,b\n1,2\n3,4\n";
    let idx = index(text);
    let mut e = Edits::new();
    edit(text, &idx, &mut e, 1, 1, "smile 😀");
    edit(text, &idx, &mut e, 0, 0, "é is fine");
    edit(text, &idx, &mut e, 0, 1, "Ω");
    let rows = Rows::new(text, &idx, b',').with_edits(&e);
    let w1252 = SaveFormat {
        encoding: TextEncoding::Windows1252,
        bom: false,
    };
    let err = check_encodable(&rows, w1252).unwrap_err();
    assert!(
        matches!(
            err,
            Error::Unencodable {
                cells: 2,
                first: (0, 1),
                ..
            }
        ),
        "{err:?}"
    );
    assert_eq!(
        err.to_string(),
        "2 cells have characters Windows-1252 can't store. Change them, or Save As UTF-8."
    );
    assert!(check_encodable(&rows, UTF8).is_ok());
    let utf16 = SaveFormat {
        encoding: TextEncoding::Utf16Le,
        bom: true,
    };
    assert!(check_encodable(&rows, utf16).is_ok());
    // Writing it anyway fails rather than putting `?` or `&#…;` in the file.
    let mut out = Vec::new();
    let r = write_rows(
        rows,
        w1252,
        &mut out,
        &CancelToken::new(),
        &Progress::default(),
    );
    assert!(matches!(r, Err(Error::Unencodable { .. })));
}

/// A folder of its own, removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!(
            "rowray-save-{name}-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
        ));
        fs::create_dir_all(&p).unwrap();
        Dir(p)
    }

    fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn backup_then_commit_replaces_the_file() {
    let dir = Dir::new("commit");
    let target = dir.0.join("data.csv");
    fs::write(&target, b"a\n1\n").unwrap();
    fs::write(dir.0.join("data.csv.bak"), b"older").unwrap();
    let text = b"a\n2\n";
    let idx = index(text);
    let rows = Rows::new(text, &idx, b',');
    let (temp, stats) = write_temp(
        &target,
        rows,
        UTF8,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    assert_eq!(stats.bytes, 4);
    assert!(
        temp.path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with('.')
    );
    assert_eq!(
        fs::read(&target).unwrap(),
        b"a\n1\n",
        "not replaced before commit"
    );
    let bak = temp.backup().unwrap();
    assert_eq!(bak, backup_path(&target));
    temp.commit().unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"a\n2\n");
    assert_eq!(
        fs::read(&bak).unwrap(),
        b"a\n1\n",
        ".bak equals the pre-save file"
    );
    assert_eq!(dir.names(), ["data.csv", "data.csv.bak"]);
}

#[test]
fn a_failed_or_stopped_save_leaves_the_file_and_no_temp() {
    let dir = Dir::new("fail");
    let target = dir.0.join("data.csv");
    fs::write(&target, b"a\n1\n").unwrap();
    // Disk full part-way.
    let r = write_temp_with(&target, |w| -> Result<(), Error> {
        use std::io::Write as _;
        w.write_all(b"partial").map_err(|source| Error::Write {
            place: String::new(),
            source,
        })?;
        Err(Error::Write {
            place: "the file".into(),
            source: io::Error::new(io::ErrorKind::StorageFull, "no space left"),
        })
    });
    match r {
        Err(Error::Write { place, .. }) => assert!(place.ends_with("data.csv")),
        other => panic!("{other:?}"),
    }
    assert_eq!(dir.names(), ["data.csv"]);
    // Stopped.
    let text = vec![b'x'; 9 << 20];
    let idx = index(&text);
    let cancel = CancelToken::new();
    cancel.cancel();
    let r = write_temp(
        &target,
        Rows::new(&text, &idx, b','),
        UTF8,
        &cancel,
        &Progress::default(),
    );
    assert!(matches!(r, Err(Error::Cancelled)));
    assert_eq!(dir.names(), ["data.csv"]);
    // Dropped before commit (the app stopped after writing).
    let (temp, _) = write_temp(
        &target,
        Rows::new(b"b\n", &index(b"b\n"), b','),
        UTF8,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    drop(temp);
    assert_eq!(dir.names(), ["data.csv"]);
    assert_eq!(fs::read(&target).unwrap(), b"a\n1\n");
}

#[cfg(unix)]
#[test]
fn permissions_are_copied() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Dir::new("perm");
    let target = dir.0.join("data.csv");
    fs::write(&target, b"a\n").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
    let (temp, _) = write_temp(
        &target,
        Rows::new(b"b\n", &index(b"b\n"), b','),
        UTF8,
        &CancelToken::new(),
        &Progress::default(),
    )
    .unwrap();
    temp.commit().unwrap();
    assert_eq!(
        fs::metadata(&target).unwrap().permissions().mode() & 0o777,
        0o640
    );
}
