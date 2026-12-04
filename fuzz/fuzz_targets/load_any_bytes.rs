//! Any bytes through the loader's detection and conversion: no panic, valid UTF-8 out,
//! and a dialect that uses one of the known delimiters.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rowray_core::{DELIMITERS, TextEncoding, convert_to_utf8, detect_dialect, detect_encoding};

fuzz_target!(|data: &[u8]| {
    // Detected encoding, then every encoding as a user override would force it.
    let detected = detect_encoding(data).ok().map(|d| (d.encoding, d.bom_len));
    let forced = TextEncoding::ALL.map(|e| (e, 0));
    for (encoding, bom_len) in detected.into_iter().chain(forced) {
        let content = &data[bom_len..];
        let text = if encoding == TextEncoding::Utf8 {
            content.to_vec()
        } else {
            let (out, _) = convert_to_utf8(content, encoding);
            assert!(std::str::from_utf8(&out).is_ok(), "converted text is UTF-8");
            out
        };
        let d = detect_dialect(&text);
        assert!(DELIMITERS.contains(&d.delimiter));
    }
});
