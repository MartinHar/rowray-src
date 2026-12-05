//! What a cell shows. Values are never reformatted: the grid shows the stored characters,
//! with line breaks, tabs and other control characters drawn as visible marks (a grid row
//! is one line), and cuts long values to the width on screen. The detail pane shows the
//! exact value.

/// Mark for a line break (`\n`, `\r\n` or `\r`) inside a cell.
pub const LINE_BREAK: char = '↵';
/// Mark for a tab inside a cell.
pub const TAB: char = '→';
/// Mark for any other control character, and for bytes that aren't valid UTF-8 (the
/// app's monospace font has no U+FFFD).
pub const OTHER: char = '□';

/// One cell as the grid draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellText {
    /// The characters to draw.
    pub text: String,
    /// The value has more characters than `text` holds.
    pub cut: bool,
    /// `text` holds marks for line breaks, tabs or control characters.
    pub marks: bool,
}

/// The grid text of a field: at most `max_chars` characters, marks for control
/// characters. Work is proportional to `max_chars`, not to the field's length.
pub fn grid_text(field: &[u8], max_chars: usize) -> CellText {
    let mut text = String::with_capacity(max_chars.min(field.len()));
    let mut marks = false;
    let mut count = 0;
    let mut prev_cr = false;
    let mut cut = false;
    'outer: for chunk in field.utf8_chunks() {
        for c in chunk.valid().chars() {
            // `\r\n` is one line break.
            let was_cr = std::mem::replace(&mut prev_cr, c == '\r');
            if c == '\n' && was_cr {
                continue;
            }
            if count == max_chars {
                cut = true;
                break 'outer;
            }
            let shown = match c {
                '\n' | '\r' => LINE_BREAK,
                '\t' => TAB,
                c if c.is_control() => OTHER,
                c => c,
            };
            marks |= shown != c;
            text.push(shown);
            count += 1;
        }
        if !chunk.invalid().is_empty() {
            prev_cr = false;
            if count == max_chars {
                cut = true;
                break;
            }
            text.push(OTHER);
            marks = true;
            count += 1;
        }
    }
    CellText { text, cut, marks }
}

/// Facts about a value for the detail pane.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CellFacts {
    /// Characters (invalid UTF-8 bytes count one each).
    pub chars: usize,
    /// Bytes as stored (after conversion to UTF-8 for other encodings).
    pub bytes: usize,
    /// Spaces or tabs at the start.
    pub leading_spaces: usize,
    /// Spaces or tabs at the end.
    pub trailing_spaces: usize,
    /// Line breaks inside the value.
    pub line_breaks: usize,
    /// Bytes that aren't valid UTF-8.
    pub invalid_bytes: usize,
}

/// Counts what the detail pane lists about `field`.
pub fn facts(field: &[u8]) -> CellFacts {
    let is_blank = |b: &u8| *b == b' ' || *b == b'\t';
    let leading = field.iter().take_while(|b| is_blank(b)).count();
    let trailing = if leading == field.len() {
        0
    } else {
        field.iter().rev().take_while(|b| is_blank(b)).count()
    };
    let mut f = CellFacts {
        bytes: field.len(),
        leading_spaces: leading,
        trailing_spaces: trailing,
        ..CellFacts::default()
    };
    for chunk in field.utf8_chunks() {
        f.chars += chunk.valid().chars().count() + chunk.invalid().len();
        f.invalid_bytes += chunk.invalid().len();
    }
    let crlf = count_pairs(field, b"\r\n");
    f.line_breaks = field.iter().filter(|&&b| b == b'\n' || b == b'\r').count() - crlf;
    f
}

fn count_pairs(hay: &[u8], needle: &[u8; 2]) -> usize {
    hay.windows(2).filter(|w| *w == needle).count()
}

/// The value for the detail pane: at most `max_bytes` (cut on a character boundary), with
/// invalid bytes shown as [`OTHER`]; `true` if it was cut.
pub fn detail_text(field: &[u8], max_bytes: usize) -> (String, bool) {
    let (part, cut) = if field.len() <= max_bytes {
        (field, false)
    } else {
        let mut end = max_bytes;
        // Step back to a character start (continuation bytes are 0b10xx_xxxx).
        while end > 0 && field.get(end).is_some_and(|b| b & 0xc0 == 0x80) {
            end -= 1;
        }
        (&field[..end], true)
    };
    let mut text = String::with_capacity(part.len());
    for chunk in part.utf8_chunks() {
        text.push_str(chunk.valid());
        if !chunk.invalid().is_empty() {
            text.push(OTHER);
        }
    }
    (text, cut)
}

/// `true` if `text` holds a mark only the monospace font can draw.
pub fn has_marks(text: &str) -> bool {
    text.contains([LINE_BREAK, TAB, OTHER])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_shown_as_stored() {
        for v in [
            "007",
            "00012345678901234567890",
            "1.50",
            "2024-01-31",
            "31/01/2024 07:05",
            "-0",
            "1e3",
            " padded ",
            "€1,234.50",
            "Ünïcödé 日本",
        ] {
            let c = grid_text(v.as_bytes(), 100);
            assert_eq!(c.text, v);
            assert!(!c.cut && !c.marks, "{v}");
        }
    }

    #[test]
    fn control_characters_get_marks() {
        let c = grid_text(b"a\r\nb\nc\rd\te\x01", 100);
        assert_eq!(c.text, "a↵b↵c↵d→e□");
        assert!(c.marks && !c.cut);
        let bad = grid_text(b"x\xffy", 100);
        assert_eq!(bad.text, "x□y");
    }

    #[test]
    fn long_values_are_cut_cheaply() {
        let long = "9".repeat(5_000_000);
        let c = grid_text(long.as_bytes(), 40);
        assert_eq!(c.text.len(), 40);
        assert!(c.cut);
        let exact = grid_text(b"12345", 5);
        assert!(!exact.cut);
        assert_eq!(grid_text(b"", 10).text, "");
    }

    #[test]
    fn facts_and_detail() {
        let f = facts(b"  a\r\nb\n \t");
        assert_eq!(f.leading_spaces, 2);
        assert_eq!(f.trailing_spaces, 2);
        assert_eq!(f.line_breaks, 2);
        assert_eq!(f.bytes, 9);
        assert_eq!(f.chars, 9);
        let blank = facts(b"   ");
        assert_eq!((blank.leading_spaces, blank.trailing_spaces), (3, 0));
        assert_eq!(facts("é\u{ff}".as_bytes()).chars, 2);
        assert_eq!(facts(b"a\xffb").invalid_bytes, 1);
        assert_eq!(detail_text(b"abc", 10), ("abc".to_owned(), false));
        // Cut before the two-byte 'é' rather than inside it.
        assert_eq!(detail_text("aé".as_bytes(), 2), ("a".to_owned(), true));
        assert_eq!(detail_text(b"a\xffb", 10), ("a□b".to_owned(), false));
    }

    #[test]
    fn the_monospace_font_has_the_marks() {
        use eframe::egui::{Context, FontId};
        let ctx = Context::default();
        let mut out = ctx.run_ui(Default::default(), |_| {});
        out.textures_delta.clear();
        for c in [LINE_BREAK, TAB, OTHER] {
            assert!(
                ctx.fonts_mut(|f| f.has_glyph(&FontId::monospace(13.0), c)),
                "no glyph for {c:?}"
            );
        }
        assert!(has_marks("a↵b") && !has_marks("plain"));
        // The header's sort arrows and the filter's "number ≥ / ≤".
        // The header's sort arrows (drawn in monospace: the proportional font lacks them)
        // and the filter's "number ≥ / ≤" (proportional).
        for (c, font) in [
            ('↑', FontId::monospace(13.0)),
            ('↓', FontId::monospace(13.0)),
            ('≥', FontId::proportional(13.0)),
            ('≤', FontId::proportional(13.0)),
        ] {
            assert!(
                ctx.fonts_mut(|f| f.has_glyph(&font, c)),
                "no glyph for {c:?}"
            );
        }
    }
}
