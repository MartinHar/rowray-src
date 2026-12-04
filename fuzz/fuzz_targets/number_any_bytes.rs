//! Any bytes through the number parser and the streaming field reader: no panic; a number
//! prints and reads back as the same value; the stream hands over the same fields as the
//! record parser. The first byte picks the number format.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rowray_core::{FieldParser, FieldStream, NumberFormat, Reading, Record, read_number};

fuzz_target!(|data: &[u8]| {
    let Some((&first, cell)) = data.split_first() else {
        return;
    };
    let format = if first & 1 == 0 {
        NumberFormat::Dot
    } else {
        NumberFormat::Comma
    };
    if let Reading::Number(n) = read_number(cell, format) {
        let again = read_number(n.value.to_string().as_bytes(), NumberFormat::Dot);
        match again {
            Reading::Number(m) => assert_eq!(m.value, n.value),
            other => panic!("{} read back as {other:?}", n.value),
        }
    }

    let mut parser = FieldParser::new(b',');
    let mut record = Record::default();
    parser.parse(cell, &mut record);
    let mut stream = FieldStream::new(b',');
    let mut seen = 0;
    stream.for_each(cell, |i, field| {
        let want = record.get(i).expect("the stream has no extra fields");
        if let Some(f) = field {
            assert_eq!(f, want);
        }
        seen += 1;
        true
    });
    assert_eq!(seen, record.len());
});
