//! Minimal RFC 4180 writer: a field is quoted when it holds the delimiter, a quote, CR or LF.

/// How records are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dialect {
    pub delimiter: u8,
    pub crlf: bool,
}

impl Dialect {
    /// `,` and LF.
    pub const COMMA: Dialect = Dialect {
        delimiter: b',',
        crlf: false,
    };

    /// Line ending bytes.
    pub fn eol(self) -> &'static [u8] {
        if self.crlf { b"\r\n" } else { b"\n" }
    }
}

/// True if `field` must be quoted under `delimiter`.
pub fn needs_quotes(field: &str, delimiter: u8) -> bool {
    field
        .bytes()
        .any(|b| b == delimiter || b == b'"' || b == b'\n' || b == b'\r')
}

/// Appends one field (quoted if needed, quotes doubled).
pub fn push_field(out: &mut Vec<u8>, field: &str, delimiter: u8) {
    if needs_quotes(field, delimiter) {
        out.push(b'"');
        for b in field.bytes() {
            if b == b'"' {
                out.push(b'"');
            }
            out.push(b);
        }
        out.push(b'"');
    } else {
        out.extend_from_slice(field.as_bytes());
    }
}

/// Appends a whole record, without the line ending.
pub fn push_fields<'a>(out: &mut Vec<u8>, fields: impl IntoIterator<Item = &'a str>, d: u8) {
    for (n, f) in fields.into_iter().enumerate() {
        if n > 0 {
            out.push(d);
        }
        push_field(out, f, d);
    }
}

/// Appends a whole record and its line ending.
pub fn push_record<'a>(out: &mut Vec<u8>, fields: impl IntoIterator<Item = &'a str>, d: Dialect) {
    push_fields(out, fields, d.delimiter);
    out.extend_from_slice(d.eol());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_only_when_needed() {
        let mut out = Vec::new();
        push_record(
            &mut out,
            ["a", "b,c", "say \"hi\"", "x\ny", "p;q"],
            Dialect::COMMA,
        );
        assert_eq!(out, b"a,\"b,c\",\"say \"\"hi\"\"\",\"x\ny\",p;q\n");
        let mut out = Vec::new();
        let semi = Dialect {
            delimiter: b';',
            crlf: true,
        };
        push_record(&mut out, ["p;q", "1,5"], semi);
        assert_eq!(out, b"\"p;q\";1,5\r\n");
    }
}
