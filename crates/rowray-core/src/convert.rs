//! Chunked conversion of non-UTF-8 text to UTF-8 (architecture.md §2).

use std::io::{self, Write};

use encoding_rs::DecoderResult;

use crate::encoding::TextEncoding;
use crate::error::Error;
use crate::job::{CancelToken, Progress};

/// Input bytes decoded per step (progress and cancel are checked between steps).
const CHUNK: usize = 1 << 20;
/// Output is written once this much is buffered.
const FLUSH_AT: usize = 4 << 20;
const REPLACEMENT: &[u8] = "\u{FFFD}".as_bytes();

/// What a conversion did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConvertStats {
    /// UTF-8 bytes written.
    pub written: u64,
    /// Invalid sequences replaced with `�` (U+FFFD).
    pub replaced: u64,
}

/// Decodes `input` (without its BOM) from `encoding` and writes UTF-8 to `out`. Adds the
/// input bytes read to `progress`. Invalid sequences become `�` and are counted.
///
/// # Errors
/// [`ConvertError::Cancelled`] once `cancel` is set, [`ConvertError::Io`] if writing fails
/// (the caller attaches the path).
pub(crate) fn to_utf8<W: Write>(
    input: &[u8],
    encoding: TextEncoding,
    out: &mut W,
    cancel: &CancelToken,
    progress: &Progress,
) -> Result<ConvertStats, ConvertError> {
    let mut decoder = encoding.decoder().new_decoder_without_bom_handling();
    // Room for one step: worst case per input byte is 3 output bytes (Windows-1252 →
    // U+20AC), plus one replacement. Small inputs get a small buffer.
    let step = 3 * input.len().min(CHUNK) + REPLACEMENT.len();
    let mut buf = vec![0u8; step + FLUSH_AT.min(3 * input.len())];
    let mut filled = 0;
    let mut pos = 0;
    let mut stats = ConvertStats::default();
    loop {
        cancel.check()?;
        let end = input.len().min(pos + CHUNK);
        let last = end == input.len();
        let (result, read, written) =
            decoder.decode_to_utf8_without_replacement(&input[pos..end], &mut buf[filled..], last);
        pos += read;
        filled += written;
        progress.add(read as u64);
        match result {
            DecoderResult::InputEmpty if last => break,
            DecoderResult::InputEmpty | DecoderResult::OutputFull => {}
            DecoderResult::Malformed(_, _) => {
                if buf.len() - filled < REPLACEMENT.len() {
                    flush(out, &buf, &mut filled, &mut stats)?;
                }
                buf[filled..filled + REPLACEMENT.len()].copy_from_slice(REPLACEMENT);
                filled += REPLACEMENT.len();
                stats.replaced += 1;
            }
        }
        if filled >= FLUSH_AT || buf.len() - filled < step {
            flush(out, &buf, &mut filled, &mut stats)?;
        }
    }
    flush(out, &buf, &mut filled, &mut stats)?;
    out.flush()?;
    Ok(stats)
}

fn flush<W: Write>(
    out: &mut W,
    buf: &[u8],
    filled: &mut usize,
    stats: &mut ConvertStats,
) -> io::Result<()> {
    out.write_all(&buf[..*filled])?;
    stats.written += *filled as u64;
    *filled = 0;
    Ok(())
}

/// A conversion that was cancelled or could not write its output.
#[derive(Debug)]
pub(crate) enum ConvertError {
    /// See [`Error::Cancelled`].
    Cancelled,
    /// Writing the output failed.
    Io(io::Error),
}

impl From<Error> for ConvertError {
    fn from(_: Error) -> Self {
        // `CancelToken::check` is the only `Error` source in `to_utf8`.
        ConvertError::Cancelled
    }
}

impl From<io::Error> for ConvertError {
    fn from(e: io::Error) -> Self {
        ConvertError::Io(e)
    }
}

/// Converts a whole buffer in memory (fuzzing, tests).
///
/// # Example
/// ```
/// use rowray_core::{TextEncoding, convert_to_utf8};
///
/// let (text, stats) = convert_to_utf8(b"caf\xE9", TextEncoding::Windows1252);
/// assert_eq!(text, "café".as_bytes());
/// assert_eq!(stats.replaced, 0);
/// ```
pub fn convert_to_utf8(input: &[u8], encoding: TextEncoding) -> (Vec<u8>, ConvertStats) {
    let mut out = Vec::with_capacity(input.len());
    match to_utf8(
        input,
        encoding,
        &mut out,
        &CancelToken::new(),
        &Progress::default(),
    ) {
        Ok(stats) => (out, stats),
        // Writing to a `Vec` can't fail and the token is never cancelled.
        Err(_) => (out, ConvertStats::default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16le(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn converts_and_counts_replacements() {
        let (out, s) = convert_to_utf8(&utf16le("Ձ,€\n"), TextEncoding::Utf16Le);
        assert_eq!(out, "Ձ,€\n".as_bytes());
        assert_eq!(s.replaced, 0);
        assert_eq!(s.written, out.len() as u64);

        // An unpaired surrogate and an odd trailing byte.
        let mut bad = utf16le("a");
        bad.extend_from_slice(&[0x00, 0xD8]);
        bad.extend_from_slice(&utf16le("b"));
        bad.push(0x41);
        let (out, s) = convert_to_utf8(&bad, TextEncoding::Utf16Le);
        assert_eq!(String::from_utf8(out).unwrap(), "a\u{FFFD}b\u{FFFD}");
        assert_eq!(s.replaced, 2);
    }

    #[test]
    fn large_input_spans_chunks_and_flushes() {
        let text = "Zoë,€1\n".repeat(CHUNK); // ≈ 7 MiB of UTF-8 text
        let (bytes, _, _) = encoding_rs::WINDOWS_1252.encode(&text);
        let p = Progress::new(bytes.len() as u64);
        let mut out = Vec::new();
        let s = to_utf8(
            &bytes,
            TextEncoding::Windows1252,
            &mut out,
            &CancelToken::new(),
            &p,
        )
        .unwrap();
        assert_eq!(out, text.as_bytes());
        assert_eq!(s.written, text.len() as u64);
        assert_eq!(p.fraction(), 1.0);
    }

    #[test]
    fn cancel_stops_the_conversion() {
        let t = CancelToken::new();
        t.cancel();
        let r = to_utf8(
            b"abc",
            TextEncoding::Windows1252,
            &mut Vec::new(),
            &t,
            &Progress::default(),
        );
        assert!(matches!(r, Err(ConvertError::Cancelled)));
    }
}
