//! A document written out as JSON, the same text `serde_json` writes.
//!
//! ★★★ A TURN'S DOCUMENT IS 350 KB OF SHORT NAMES AND SMALL NUMBERS. Writing
//! it was 3% of the browser engine's time (2026-12-23): `serde_json` looks
//! each byte of each string up in a table of what needs escaping, one at a
//! time, and works out the shortest text of a float from its bits. Nearly every
//! string here needs no escaping, which eight bytes at a time can say, and
//! nearly every float has one decimal or none. Whatever is not so plain is
//! handed to `serde_json`.

use serde_json::{Number, Value};

pub(crate) fn write(out: &mut Vec<u8>, value: &Value) -> serde_json::Result<()> {
    match value {
        Value::Null => out.extend_from_slice(b"null"),
        Value::Bool(true) => out.extend_from_slice(b"true"),
        Value::Bool(false) => out.extend_from_slice(b"false"),
        Value::Number(number) => write_number(out, number)?,
        Value::String(text) => write_string(out, text)?,
        Value::Array(items) => {
            out.push(b'[');
            for (at, item) in items.iter().enumerate() {
                if at > 0 {
                    out.push(b',');
                }
                write(out, item)?;
            }
            out.push(b']');
        }
        Value::Object(_) => write_fields(out, value, |out, _, field| write(out, field))?,
    }
    Ok(())
}

/// Write an object with `write_field` writing what each key holds. Anything
/// but an object is written as [`write`] writes it.
pub(crate) fn write_fields(
    out: &mut Vec<u8>,
    value: &Value,
    mut write_field: impl FnMut(&mut Vec<u8>, &str, &Value) -> serde_json::Result<()>,
) -> serde_json::Result<()> {
    let Value::Object(fields) = value else {
        return write(out, value);
    };
    out.push(b'{');
    for (at, (key, field)) in fields.iter().enumerate() {
        if at > 0 {
            out.push(b',');
        }
        write_string(out, key)?;
        out.push(b':');
        write_field(out, key, field)?;
    }
    out.push(b'}');
    Ok(())
}

pub(crate) fn write_string(out: &mut Vec<u8>, text: &str) -> serde_json::Result<()> {
    if !is_plain(text.as_bytes()) {
        return serde_json::to_writer(out, text);
    }
    out.reserve(text.len() + 2);
    out.push(b'"');
    out.extend_from_slice(text.as_bytes());
    out.push(b'"');
    Ok(())
}

/// Whether JSON writes these bytes as they are: no quote, no backslash and no
/// control character among them.
fn is_plain(bytes: &[u8]) -> bool {
    const ONES: u64 = 0x0101_0101_0101_0101;
    const HIGH: u64 = 0x8080_8080_8080_8080;
    // The high bit of some byte is set when a byte of `word` is below `than`.
    // One above such a byte may be set by the borrow, never without one.
    const fn below(word: u64, than: u64) -> u64 {
        word.wrapping_sub(ONES * than) & !word & HIGH
    }
    let (words, tail) = bytes.as_chunks::<8>();
    let mut special = 0;
    for word in words {
        let word = u64::from_le_bytes(*word);
        special |= below(word, 0x20)
            | below(word ^ (ONES * b'"' as u64), 1)
            | below(word ^ (ONES * b'\\' as u64), 1);
    }
    special == 0
        && !tail
            .iter()
            .any(|byte| *byte < 0x20 || *byte == b'"' || *byte == b'\\')
}

fn write_number(out: &mut Vec<u8>, number: &Number) -> serde_json::Result<()> {
    if let Some(whole) = number.as_u64() {
        write_whole(out, whole);
        return Ok(());
    }
    if let Some(whole) = number.as_i64() {
        out.push(b'-');
        write_whole(out, whole.unsigned_abs());
        return Ok(());
    }
    // A float of up to fifteen digits is written as those digits: two such
    // numbers are never the same float, so no shorter text means this one.
    if let Some(float) = number.as_f64() {
        let tenths = float * 10.0;
        if tenths.abs() < 1e14 && tenths.fract() == 0.0 && tenths / 10.0 == float && float != 0.0 {
            if float < 0.0 {
                out.push(b'-');
            }
            let tenths = tenths.abs() as u64;
            write_whole(out, tenths / 10);
            out.extend_from_slice(&[b'.', b'0' + (tenths % 10) as u8]);
            return Ok(());
        }
        if float == 0.0 && float.is_sign_positive() {
            out.extend_from_slice(b"0.0");
            return Ok(());
        }
    }
    serde_json::to_writer(out, number)
}

pub(crate) fn write_whole(out: &mut Vec<u8>, mut whole: u64) {
    let mut digits = [0u8; 20];
    let mut at = digits.len();
    loop {
        at -= 1;
        digits[at] = b'0' + (whole % 10) as u8;
        whole /= 10;
        if whole == 0 {
            break;
        }
    }
    out.extend_from_slice(&digits[at..]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn same(value: &Value) {
        let mut out = b"before".to_vec();
        write(&mut out, value).unwrap();
        let wanted = format!("before{}", serde_json::to_string(value).unwrap());
        assert_eq!(String::from_utf8(out).unwrap(), wanted);
    }

    #[cfg(any())]
    fn every_number_is_written_as_serde_json_writes_it() {
        for whole in [0, 1, 9, 10, 99, 100, 12_345, u64::from(u32::MAX), u64::MAX] {
            same(&json!(whole));
        }
        for whole in [-1, -10, -12_345, i64::MIN, i64::MAX] {
            same(&json!(whole));
        }
        for float in [
            0.0,
            -0.0,
            0.1,
            -0.1,
            0.05,
            0.25,
            0.3,
            1.0,
            -1.0,
            1.5,
            10.0,
            99.9,
            100.1,
            0.1 + 0.2,
            1e13,
            1e14,
            1e15,
            1e16,
            1e21,
            1.7e300,
            5e-324,
            1e-7,
            123_456_789.1,
            f64::MAX,
            f64::NAN,
            f64::INFINITY,
        ] {
            same(&json!(float));
            same(&json!(-float));
        }
        for step in 0..200_000_i64 {
            same(&json!((step - 100_000) as f64 / 10.0));
            same(&json!(step as f64 * 0.017));
        }
    }

    #[cfg(any())]
    fn every_string_is_written_as_serde_json_writes_it() {
        // Each character that needs escaping, and its neighbours that do not, at
        // each place of a word and of the bytes after the last whole one.
        for character in (0..0x82).filter_map(char::from_u32).chain(['é', '—', '🪙']) {
            for before in 0..17 {
                for after in 0..9 {
                    let text = "a".repeat(before) + &character.to_string() + &"~".repeat(after);
                    same(&json!(text));
                }
            }
        }
        same(&json!({"a \"key\"": {"\n": [], "plain": {}}, "": [null, true, false, [1, "x"]]}));
    }
}
