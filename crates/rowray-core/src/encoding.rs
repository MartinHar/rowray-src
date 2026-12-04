//! Text encoding detection (architecture.md §2).
//!
//! Order: byte order mark → UTF-16 without BOM (NUL pattern) → binary → UTF-8 → Windows-1252.
//! UTF-8 is checked on samples from the start, middle and end of the file, not on every byte,
//! so the first rows show quickly. A stray invalid byte elsewhere is shown later as `�`.

use crate::error::Error;

/// Bytes looked at per sample.
pub(crate) const SAMPLE: usize = 64 * 1024;

/// An encoding Rowray reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextEncoding {
    /// UTF-8 (read in place, no conversion).
    Utf8,
    /// UTF-16, little-endian.
    Utf16Le,
    /// UTF-16, big-endian.
    Utf16Be,
    /// Windows-1252 (Western European, the usual "ANSI" on Windows).
    Windows1252,
}

impl TextEncoding {
    /// Every encoding, in the order shown in the app's override menu.
    pub const ALL: [TextEncoding; 4] = [
        TextEncoding::Utf8,
        TextEncoding::Utf16Le,
        TextEncoding::Utf16Be,
        TextEncoding::Windows1252,
    ];

    /// Short name for the UI, such as `"UTF-16 LE"`.
    pub fn name(self) -> &'static str {
        match self {
            TextEncoding::Utf8 => "UTF-8",
            TextEncoding::Utf16Le => "UTF-16 LE",
            TextEncoding::Utf16Be => "UTF-16 BE",
            TextEncoding::Windows1252 => "Windows-1252",
        }
    }

    /// The byte order mark of this encoding.
    pub fn bom(self) -> &'static [u8] {
        match self {
            TextEncoding::Utf8 => &[0xEF, 0xBB, 0xBF],
            TextEncoding::Utf16Le => &[0xFF, 0xFE],
            TextEncoding::Utf16Be => &[0xFE, 0xFF],
            TextEncoding::Windows1252 => &[],
        }
    }

    pub(crate) fn decoder(self) -> &'static encoding_rs::Encoding {
        match self {
            TextEncoding::Utf8 => encoding_rs::UTF_8,
            TextEncoding::Utf16Le => encoding_rs::UTF_16LE,
            TextEncoding::Utf16Be => encoding_rs::UTF_16BE,
            TextEncoding::Windows1252 => encoding_rs::WINDOWS_1252,
        }
    }
}

/// The result of [`detect`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetectedEncoding {
    /// The encoding.
    pub encoding: TextEncoding,
    /// Length of the byte order mark at the start of the file (0 if none).
    pub bom_len: usize,
}

/// Detects the encoding of a whole file's bytes.
///
/// # Errors
/// [`Error::Binary`] for data that is not text, [`Error::UnsupportedEncoding`] for UTF-32.
///
/// # Example
/// ```
/// use rowray_core::{TextEncoding, detect_encoding};
///
/// let d = detect_encoding(b"\xEF\xBB\xBFa,b\n").unwrap();
/// assert_eq!((d.encoding, d.bom_len), (TextEncoding::Utf8, 3));
/// let d = detect_encoding(b"caf\xE9,1\n").unwrap();
/// assert_eq!(d.encoding, TextEncoding::Windows1252);
/// ```
pub fn detect_encoding(bytes: &[u8]) -> Result<DetectedEncoding, Error> {
    if bytes.starts_with(&[0xFF, 0xFE, 0, 0]) {
        return Err(Error::UnsupportedEncoding { name: "UTF-32 LE" });
    }
    if bytes.starts_with(&[0, 0, 0xFE, 0xFF]) {
        return Err(Error::UnsupportedEncoding { name: "UTF-32 BE" });
    }
    for encoding in [
        TextEncoding::Utf8,
        TextEncoding::Utf16Le,
        TextEncoding::Utf16Be,
    ] {
        if bytes.starts_with(encoding.bom()) {
            let bom_len = encoding.bom().len();
            return Ok(DetectedEncoding { encoding, bom_len });
        }
    }
    let start = &bytes[..bytes.len().min(SAMPLE)];
    let found = |encoding| {
        Ok(DetectedEncoding {
            encoding,
            bom_len: 0,
        })
    };
    if let Some(encoding) = utf16_from_nuls(start) {
        return found(encoding);
    }
    if looks_binary(start) {
        return Err(Error::Binary);
    }
    if samples_are_utf8(bytes) {
        found(TextEncoding::Utf8)
    } else {
        found(TextEncoding::Windows1252)
    }
}

/// UTF-16 text without a BOM: mostly-ASCII text has a NUL in every other byte.
fn utf16_from_nuls(sample: &[u8]) -> Option<TextEncoding> {
    let pairs = sample.len() / 2;
    if pairs < 2 {
        return None;
    }
    let (mut even, mut odd) = (0usize, 0usize);
    for pair in sample.as_chunks::<2>().0 {
        even += usize::from(pair[0] == 0);
        odd += usize::from(pair[1] == 0);
    }
    // At least 30 % of one side NUL, under 5 % of the other.
    let many = |n: usize| n * 10 >= pairs * 3;
    let few = |n: usize| n * 20 < pairs;
    if many(odd) && few(even) {
        Some(TextEncoding::Utf16Le)
    } else if many(even) && few(odd) {
        Some(TextEncoding::Utf16Be)
    } else {
        None
    }
}

/// More than 1 % NUL bytes, or more than 10 % control bytes other than tab, line breaks
/// and form feed.
fn looks_binary(sample: &[u8]) -> bool {
    let mut nul = 0usize;
    let mut control = 0usize;
    for &b in sample {
        nul += usize::from(b == 0);
        control +=
            usize::from((b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0C)) || b == 0x7F);
    }
    nul * 100 > sample.len() || control * 10 > sample.len()
}

/// UTF-8 check of the start, middle and end of the file (all of it when it is small).
fn samples_are_utf8(bytes: &[u8]) -> bool {
    if bytes.len() <= 3 * SAMPLE {
        return std::str::from_utf8(bytes).is_ok();
    }
    let mid = bytes.len() / 2 - SAMPLE / 2;
    [0, mid, bytes.len() - SAMPLE]
        .into_iter()
        .all(|at| window_is_utf8(&bytes[at..at + SAMPLE], at == 0, at + SAMPLE == bytes.len()))
}

/// UTF-8 check of a window cut out of a file: a character split at either edge is fine.
fn window_is_utf8(window: &[u8], at_start: bool, at_end: bool) -> bool {
    let mut w = window;
    if !at_start {
        // Skip up to 3 continuation bytes of a character that started before the window.
        let skip = w.iter().take(3).take_while(|&&b| b & 0xC0 == 0x80).count();
        w = &w[skip..];
    }
    match std::str::from_utf8(w) {
        Ok(_) => true,
        // `error_len() == None`: the window ends in the middle of a character.
        Err(e) => !at_end && e.error_len().is_none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(bytes: &[u8]) -> TextEncoding {
        detect_encoding(bytes).unwrap().encoding
    }

    #[test]
    fn boms() {
        assert_eq!(enc(b"\xFF\xFEa\0"), TextEncoding::Utf16Le);
        assert_eq!(enc(b"\xFE\xFF\0a"), TextEncoding::Utf16Be);
        assert_eq!(detect_encoding(b"\xEF\xBB\xBF").unwrap().bom_len, 3);
        assert!(matches!(
            detect_encoding(b"\xFF\xFE\0\0a\0\0\0"),
            Err(Error::UnsupportedEncoding { name: "UTF-32 LE" })
        ));
    }

    #[test]
    fn utf16_without_bom() {
        let le: Vec<u8> = "a,b\n1,2\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let be: Vec<u8> = "a,b\n1,2\n"
            .encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect();
        assert_eq!(enc(&le), TextEncoding::Utf16Le);
        assert_eq!(enc(&be), TextEncoding::Utf16Be);
    }

    #[test]
    fn binary_and_text() {
        assert!(matches!(
            detect_encoding(b"PK\x03\x04\0\0\0\0\x14\0"),
            Err(Error::Binary)
        ));
        assert!(matches!(
            detect_encoding(&[1, 2, 3, 4, 5, 6, 7]),
            Err(Error::Binary)
        ));
        assert_eq!(enc(b"name\tnote\r\nA\tline\x0Cfeed\n"), TextEncoding::Utf8);
        assert_eq!(enc("Ձ,Ж,中\n".as_bytes()), TextEncoding::Utf8);
        assert_eq!(enc(b"\x80 euro\n"), TextEncoding::Windows1252);
    }

    #[test]
    fn large_file_samples() {
        // A multi-byte character crossing every window edge is still UTF-8.
        let text = "ab€".repeat(SAMPLE);
        assert_eq!(enc(text.as_bytes()), TextEncoding::Utf8);
        // A bad byte in the middle sample is found.
        let mut bytes = text.into_bytes();
        let mid = bytes.len() / 2;
        bytes[mid] = 0xE9;
        bytes[mid + 1] = b'x';
        assert_eq!(enc(&bytes), TextEncoding::Windows1252);
        // A file ending in a cut character is not UTF-8.
        let mut cut = "x".repeat(4 * SAMPLE).into_bytes();
        cut.extend_from_slice(&"€".as_bytes()[..2]);
        assert_eq!(enc(&cut), TextEncoding::Windows1252);
    }
}
