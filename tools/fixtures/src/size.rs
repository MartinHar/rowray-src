//! Human-readable sizes: `500`, `10k`, `100m`, `1g` (binary units: 1k = 1024 bytes).

/// Parses a size such as `100m` or `1g` into bytes.
pub fn parse_size(s: &str) -> Result<u64, String> {
    let s = s.trim().to_ascii_lowercase();
    let (digits, shift) = match s.as_bytes().last() {
        Some(b'k') => (&s[..s.len() - 1], 10),
        Some(b'm') => (&s[..s.len() - 1], 20),
        Some(b'g') => (&s[..s.len() - 1], 30),
        _ => (&s[..], 0),
    };
    let n: u64 = digits
        .parse()
        .map_err(|_| format!("invalid size '{s}' (examples: 500, 10k, 100m, 1g)"))?;
    n.checked_mul(1 << shift)
        .ok_or_else(|| format!("size '{s}' is too large"))
}

/// Formats bytes as a short file-name suffix: `10m`, `1g`, `512k`, `100`.
pub fn size_label(bytes: u64) -> String {
    for (shift, unit) in [(30, 'g'), (20, 'm'), (10, 'k')] {
        if bytes >= 1 << shift && bytes.is_multiple_of(1 << shift) {
            return format!("{}{unit}", bytes >> shift);
        }
    }
    bytes.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_labels() {
        assert_eq!(parse_size("500"), Ok(500));
        assert_eq!(parse_size("10K"), Ok(10 << 10));
        assert_eq!(parse_size("1g"), Ok(1 << 30));
        assert!(parse_size("abc").is_err());
        assert!(parse_size("").is_err());
        assert!(parse_size("99999999999999g").is_err());
        assert_eq!(size_label(1 << 30), "1g");
        assert_eq!(size_label(100 << 20), "100m");
        assert_eq!(size_label(1500), "1500");
    }
}
