//! Reads a row of the board export as a tape of numbers.
//!
//! A `state` row is some 160,000 bytes with eleven thousand values in it. A
//! JSON reader looks at every byte. That is the right way for a processor and
//! the wrong one for Lua, in which the Workshop's planner runs: a tenth of all
//! its work was this one text. But Lua has a string library in C, which finds a
//! whole name or number in one call. So [`lay`] first puts the text down as
//! words, with a second form written by hand in `Tape.lua`, and serde reads
//! the words. A game calls its things the same from row to row, so a name keeps
//! the number it got and is looked up in each struct only once.
//!
//! A tape never guesses. Whatever is unusual, and every error, makes [`read`]
//! answer `None`, and the caller has serde_json read the text itself.

use serde::de::{self, DeserializeOwned, DeserializeSeed, IntoDeserializer, Visitor};
use std::cell::RefCell;
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

/// The low three bits of a word are its kind, the others are its number.
const KINDS: u32 = 8;
/// The end of an object or a list, and the three words of JSON.
const END: u32 = 0;
const NULL: u32 = KINDS;
const FALSE: u32 = 2 * KINDS;
const TRUE: u32 = 3 * KINDS;
/// A whole number of at most eight digits, and the same below zero.
const COUNT: u32 = 1;
const MINUS: u32 = 2;
/// A text without escapes: 20 bits for where it begins, 9 for its length.
const TEXT: u32 = 3;
/// A key, by the number of its name.
const KEY: u32 = 4;
/// An object or a list, and how many words it takes with its end.
const OBJECT: u32 = 5;
const LIST: u32 = 6;
/// What takes more than one word. The number says how to read the others.
const LONG: u32 = 7;
/// Two words, begin and length: a number or an escaped text as it stands.
const RAW: u32 = 0;
/// Two words, begin and length: a text too long or too far for [`TEXT`].
const FAR_TEXT: u32 = 1;
/// One word: the digits of a decimal. The number is this, plus one below zero,
/// plus two for every digit behind the point.
const DECIMAL: u32 = 2;
/// What the digits are divided by. There are nine at most, one before the point.
const SCALES: [f64; 9] = [1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8];

/// Brackets inside brackets. serde_json gives up at 128.
const DEPTH: usize = 100;

/// What stays from one row to the next. Lua clears the tape when it grows.
#[derive(Default)]
struct Kept {
    tape: Vec<u32>,
    names: Names,
}

thread_local! {
    static KEPT: RefCell<Kept> = RefCell::default();
}

/// The value in `text`, or `None` where only the text itself will do.
pub(super) fn read<T: DeserializeOwned>(text: &str) -> Option<T> {
    on_tape(text, |reader| T::deserialize(reader).ok())
}

/// Read two projections of the same object without scanning its bytes again.
/// A failure of the second reader leaves the first result intact.
pub(super) fn read_pair<T: DeserializeOwned, U: DeserializeOwned>(
    text: &str,
) -> Option<(T, Option<U>)> {
    on_tape(text, |reader| {
        let start = reader.words.clone();
        let first = T::deserialize(&mut *reader).ok()?;
        reader.words = start;
        Some((first, U::deserialize(reader).ok()))
    })
}

fn on_tape<T>(text: &str, read: impl FnOnce(&mut Reader<'_>) -> Option<T>) -> Option<T> {
    KEPT.with(|kept| {
        let Kept { tape, names } = &mut *kept.try_borrow_mut().ok()?;
        // A board has more than six bytes for every word. The rows of a map
        // have as few as three, but none has more than some ten thousand words.
        // What does not fit is read as text.
        let room = text.len() / 6 + 8192;
        if tape.len() < room {
            // The old words are no use. Give them back before asking for more.
            *tape = Vec::new();
            tape.resize(room + room / 8, 0);
        }
        read(&mut reader(text, tape, names)?)
    })
}

#[cfg(test)]
fn read_with<T: DeserializeOwned>(text: &str, tape: &mut [u32], names: &mut Names) -> Option<T> {
    T::deserialize(&mut reader(text, tape, names)?).ok()
}

fn reader<'t>(text: &'t str, tape: &'t mut [u32], names: &'t mut Names) -> Option<Reader<'t>> {
    let words = lay(text.as_bytes(), tape, names.text.as_bytes());
    let (&new, words) = tape.get(..words)?.split_first()?;
    let (words, new) = words.split_at_checked(words.len().checked_sub(2 * new as usize)?)?;
    names.learn(text, new.as_chunks().0)?;
    let words = words.iter();
    Some(Reader { text, words, names })
}

/// Put the tokens of `text` on the tape: how many of its names are new, the
/// words of the object, then the begin and length of every new name. `names`
/// has the known ones in the order of their numbers, a quote behind each, and
/// the new ones are counted on from there. Answers how many words that is, or
/// 0 for a text it does not take. The Workshop package has this one written by
/// hand, in `Tape.lua`, under this name. Both must put down the same words:
/// `tests/fixtures/json_tape.json` has examples of every kind.
#[inline(never)]
fn lay(text: &[u8], tape: &mut [u32], names: &[u8]) -> usize {
    lay_object(text, tape, names).unwrap_or(0)
}

fn lay_object(text: &[u8], tape: &mut [u32], names: &[u8]) -> Option<usize> {
    let behind_blanks = |from: usize| {
        let blank = |byte: &u8| matches!(byte, b' ' | b'\t' | b'\r' | b'\n');
        let rest = text.get(from..)?;
        rest.iter().position(|byte| !blank(byte)).map(|n| from + n)
    };
    let mut keys: BTreeMap<&[u8], u32> = BTreeMap::new();
    for name in names.split_inclusive(|byte| *byte == b'"') {
        let number = keys.len() as u32;
        keys.insert(&name[..name.len() - 1], number);
    }
    let mut new: Vec<[u32; 2]> = Vec::new();
    // The first word of every bracket still open, and its kind.
    let mut open: Vec<(usize, u32)> = Vec::new();
    let mut at = 1;
    let mut pos = behind_blanks(0)?;
    if text[pos] != b'{' {
        return None;
    }
    loop {
        // The longest value takes three words, its key one.
        if at + 4 > tape.len() {
            return None;
        }
        if matches!(open.last(), Some((_, OBJECT))) {
            let end = plain_text(text, pos)?;
            let key = &text[pos + 1..end];
            let next = keys.len() as u32;
            let id = *keys.entry(key).or_insert(next);
            if id == next {
                new.push([pos as u32 + 1, key.len() as u32]);
            }
            tape[at] = id * KINDS + KEY;
            at += 1;
            pos = behind_blanks(end + 1)?;
            if text[pos] != b':' {
                return None;
            }
            pos = behind_blanks(pos + 1)?;
        }
        let mut long = |kind: u32, words: &[u32]| {
            tape[at] = kind * KINDS + LONG;
            tape[at + 1..=at + words.len()].copy_from_slice(words);
            at += 1 + words.len();
        };
        // Where the value ends.
        let mut end = match text[pos] {
            b'"' => match plain_text(text, pos) {
                Some(end) => {
                    let (from, length) = (pos + 1, end - pos - 1);
                    if from < 1 << 20 && length < 1 << 9 {
                        tape[at] = ((from << 9 | length) as u32) * KINDS + TEXT;
                        at += 1;
                    } else {
                        long(FAR_TEXT, &[from as u32, length as u32]);
                    }
                    end + 1
                }
                None => {
                    let end = escaped_text(text, pos)? + 1;
                    long(RAW, &[pos as u32, (end - pos) as u32]);
                    end
                }
            },
            bracket @ (b'{' | b'[') => {
                if open.len() == DEPTH {
                    return None;
                }
                open.push((at, if bracket == b'{' { OBJECT } else { LIST }));
                at += 1;
                pos = behind_blanks(pos + 1)?;
                // The closing bracket stands two behind the opening one.
                if text[pos] != bracket + 2 {
                    continue;
                }
                pos
            }
            first @ (b't' | b'f' | b'n') => {
                let (word, token): (&[u8], u32) = match first {
                    b't' => (b"true", TRUE),
                    b'f' => (b"false", FALSE),
                    _ => (b"null", NULL),
                };
                if !text[pos..].starts_with(word) {
                    return None;
                }
                tape[at] = token;
                at += 1;
                pos + word.len()
            }
            _ => {
                let end = pos + number_length(&text[pos..])?;
                match short_number(&text[pos..end]) {
                    Some((token, None)) => {
                        tape[at] = token;
                        at += 1;
                    }
                    Some((kind, Some(digits))) => long(kind, &[digits]),
                    None => long(RAW, &[pos as u32, (end - pos) as u32]),
                }
                end
            }
        };
        // A comma leads to the next value. Before it brackets may close.
        loop {
            let Some(next) = behind_blanks(end) else {
                let total = at + 2 * new.len();
                if !open.is_empty() || total > tape.len() {
                    return None;
                }
                tape[0] = new.len() as u32;
                tape[at..total].copy_from_slice(new.as_flattened());
                return Some(total);
            };
            let &(from, kind) = open.last()?;
            if text[next] == b',' {
                pos = behind_blanks(next + 1)?;
                break;
            }
            let closing = if kind == OBJECT { b'}' } else { b']' };
            if text[next] != closing || at >= tape.len() {
                return None;
            }
            tape[at] = END;
            at += 1;
            tape[from] = (at - from) as u32 * KINDS + kind;
            open.pop();
            end = next + 1;
        }
    }
}

/// Where the text that opens at `quote` closes, if it holds no escape.
fn plain_text(text: &[u8], quote: usize) -> Option<usize> {
    let inside = text[quote..].strip_prefix(b"\"")?;
    let length = inside
        .iter()
        .position(|byte| matches!(byte, b'"' | b'\\' | 0..=31))?;
    (inside[length] == b'"').then_some(quote + 1 + length)
}

/// Where the text that opens at `quote` closes, if every escape is a right one.
fn escaped_text(text: &[u8], quote: usize) -> Option<usize> {
    let mut at = quote + 1;
    loop {
        match *text.get(at)? {
            b'"' => return Some(at),
            b'\\' => {
                let digits = match text.get(at + 1)? {
                    b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => 0,
                    b'u' => 4,
                    _ => return None,
                };
                let digits = text.get(at + 2..at + 2 + digits)?;
                if !digits.iter().all(u8::is_ascii_hexdigit) {
                    return None;
                }
                at += 2 + digits.len();
            }
            0..=31 => return None,
            _ => at += 1,
        }
    }
}

/// How much of `text` is one number of JSON.
fn number_length(text: &[u8]) -> Option<usize> {
    let digits = |from: usize| {
        let rest = text.get(from..).unwrap_or_default();
        let n = rest.iter().take_while(|byte| byte.is_ascii_digit()).count();
        (n > 0).then_some(from + n)
    };
    let mut end = usize::from(text.first() == Some(&b'-'));
    end = if text.get(end) == Some(&b'0') {
        end + 1
    } else {
        digits(end)?
    };
    if text.get(end) == Some(&b'.') {
        end = digits(end + 1)?;
    }
    if matches!(text.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(text.get(end + 1), Some(b'+' | b'-')));
        end = digits(end + 1 + sign)?;
    }
    Some(end)
}

/// A number of few digits: its word, or for a decimal how to read the digits
/// and what they are without the point.
fn short_number(number: &[u8]) -> Option<(u32, Option<u32>)> {
    let digits = number.strip_prefix(b"-").unwrap_or(number);
    let minus = digits.len() < number.len();
    let mut parts = digits.splitn(2, |byte| *byte == b'.');
    let (whole, part) = (parts.next()?, parts.next());
    let places = part.map_or(0, <[u8]>::len);
    if whole.len() + places > 9 {
        return None;
    }
    let mut value = 0;
    for digit in whole.iter().chain(part.unwrap_or_default()) {
        value = value * 10 + u32::from(digit.checked_sub(b'0').filter(|digit| *digit < 10)?);
    }
    if part.is_some() {
        let kind = DECIMAL + 2 * places as u32 + u32::from(minus);
        return Some((kind, Some(value)));
    }
    // JSON knows a zero below zero, which is no whole number.
    if whole.len() > 8 || minus && value == 0 {
        return None;
    }
    Some((value * KINDS + if minus { MINUS } else { COUNT }, None))
}

/// The tape was wanted for something it does not hold.
#[derive(Debug)]
struct Refused;

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the tape does not hold this")
    }
}

impl std::error::Error for Refused {}

/// Nobody reads the reason, so none is put into words.
impl de::Error for Refused {
    fn custom<T: std::fmt::Display>(_: T) -> Self {
        Refused
    }
    fn invalid_type(_: de::Unexpected<'_>, _: &dyn de::Expected) -> Self {
        Refused
    }
    fn invalid_value(_: de::Unexpected<'_>, _: &dyn de::Expected) -> Self {
        Refused
    }
    fn invalid_length(_: usize, _: &dyn de::Expected) -> Self {
        Refused
    }
    fn unknown_variant(_: &str, _: &'static [&'static str]) -> Self {
        Refused
    }
    fn unknown_field(_: &str, _: &'static [&'static str]) -> Self {
        Refused
    }
    fn missing_field(_: &'static str) -> Self {
        Refused
    }
    fn duplicate_field(_: &'static str) -> Self {
        Refused
    }
}

type Read<T> = Result<T, Refused>;

struct Reader<'t> {
    text: &'t str,
    words: std::slice::Iter<'t, u32>,
    names: &'t mut Names,
}

impl<'t> Reader<'t> {
    #[inline]
    fn peek(&self) -> Read<u32> {
        self.words.as_slice().first().copied().ok_or(Refused)
    }

    #[inline]
    fn next(&mut self) -> Read<u32> {
        self.words.next().copied().ok_or(Refused)
    }

    fn slice(&self, from: u32, length: u32) -> Read<&'t str> {
        let from = from as usize;
        self.text.get(from..from + length as usize).ok_or(Refused)
    }

    /// The end of an object or a list, once its reader has had enough of it.
    fn close(&mut self) -> Read<()> {
        if self.next()? == END {
            Ok(())
        } else {
            Err(Refused)
        }
    }

    fn number<V: Visitor<'t>>(&mut self, visitor: V) -> Read<V::Value> {
        let word = self.next()?;
        let number = word / KINDS;
        match word % KINDS {
            COUNT => visitor.visit_u64(number.into()),
            MINUS => visitor.visit_i64(-i64::from(number)),
            LONG => match self.long_number(number)? {
                Number::Whole(value) => visitor.visit_u64(value),
                Number::Below(value) => visitor.visit_i64(value),
                Number::Real(value) => visitor.visit_f64(value),
            },
            _ => Err(Refused),
        }
    }

    #[inline(never)]
    fn long_number(&mut self, kind: u32) -> Read<Number> {
        if kind >= DECIMAL {
            // Two whole numbers, both exact, so one division gives the nearest
            // number there is, which is also what serde_json makes of it.
            let scale = SCALES.get(((kind - DECIMAL) / 2) as usize).ok_or(Refused)?;
            let value = f64::from(self.next()?) / scale;
            return Ok(Number::Real(if kind % 2 == 0 { value } else { -value }));
        }
        if kind != RAW {
            return Err(Refused);
        }
        let (from, length) = (self.next()?, self.next()?);
        let number: serde_json::Number =
            serde_json::from_str(self.slice(from, length)?).map_err(|_| Refused)?;
        if let Some(value) = number.as_u64() {
            Ok(Number::Whole(value))
        } else if let Some(value) = number.as_i64() {
            Ok(Number::Below(value))
        } else {
            number.as_f64().map(Number::Real).ok_or(Refused)
        }
    }

    fn string<V: Visitor<'t>>(&mut self, visitor: V) -> Read<V::Value> {
        let word = self.next()?;
        let number = word / KINDS;
        match word % KINDS {
            TEXT => visitor.visit_borrowed_str(self.slice(number >> 9, number % (1 << 9))?),
            LONG if number < DECIMAL => {
                let (from, length) = (self.next()?, self.next()?);
                let text = self.slice(from, length)?;
                if number == FAR_TEXT {
                    return visitor.visit_borrowed_str(text);
                }
                visitor.visit_string(serde_json::from_str(text).map_err(|_| Refused)?)
            }
            _ => Err(Refused),
        }
    }

    fn list<V: Visitor<'t>>(&mut self, visitor: V) -> Read<V::Value> {
        if self.next()? % KINDS != LIST {
            return Err(Refused);
        }
        let value = visitor.visit_seq(Items(self))?;
        self.close()?;
        Ok(value)
    }

    fn map<V: Visitor<'t>>(&mut self, visitor: V) -> Read<V::Value> {
        if self.next()? % KINDS != OBJECT {
            return Err(Refused);
        }
        let value = visitor.visit_map(Entries(self))?;
        self.close()?;
        Ok(value)
    }

    /// Step over a value nobody asked for.
    fn skip(&mut self) -> Read<()> {
        let word = self.next()?;
        let more = match word % KINDS {
            OBJECT | LIST => word / KINDS - 1,
            LONG => 1 + u32::from(word / KINDS < DECIMAL),
            _ => 0,
        };
        let rest = self.words.as_slice().get(more as usize..).ok_or(Refused)?;
        self.words = rest.iter();
        Ok(())
    }
}

enum Number {
    Whole(u64),
    Below(i64),
    Real(f64),
}

/// The numbers and texts of this row by what serde asks for. As in serde_json,
/// a number goes to the reader as it was written, whatever type is wanted.
macro_rules! forward {
    ($to:ident: $($method:ident)*) => {$(
        fn $method<V: Visitor<'t>>(self, visitor: V) -> Read<V::Value> {
            self.$to(visitor)
        }
    )*};
}

impl<'t> de::Deserializer<'t> for &mut Reader<'t> {
    type Error = Refused;

    forward!(number: deserialize_i8 deserialize_i16 deserialize_i32 deserialize_i64
        deserialize_u8 deserialize_u16 deserialize_u32 deserialize_u64
        deserialize_f32 deserialize_f64);
    forward!(string: deserialize_str deserialize_string deserialize_char deserialize_identifier);
    forward!(list: deserialize_seq);
    forward!(map: deserialize_map);

    fn deserialize_any<V: Visitor<'t>>(self, visitor: V) -> Read<V::Value> {
        let word = self.peek()?;
        match word % KINDS {
            COUNT | MINUS => self.number(visitor),
            TEXT => self.string(visitor),
            OBJECT => self.map(visitor),
            LIST => self.list(visitor),
            LONG if word / KINDS >= DECIMAL => self.number(visitor),
            LONG => {
                // A text begins with its quote, unless it is one without escapes.
                let from = self.words.as_slice().get(1).ok_or(Refused)?;
                let quoted = self.text.as_bytes().get(*from as usize) == Some(&b'"');
                if quoted || word / KINDS == FAR_TEXT {
                    self.string(visitor)
                } else {
                    self.number(visitor)
                }
            }
            _ => match self.next()? {
                NULL => visitor.visit_unit(),
                FALSE => visitor.visit_bool(false),
                TRUE => visitor.visit_bool(true),
                _ => Err(Refused),
            },
        }
    }

    fn deserialize_bool<V: Visitor<'t>>(self, visitor: V) -> Read<V::Value> {
        match self.next()? {
            FALSE => visitor.visit_bool(false),
            TRUE => visitor.visit_bool(true),
            _ => Err(Refused),
        }
    }

    fn deserialize_option<V: Visitor<'t>>(self, visitor: V) -> Read<V::Value> {
        if self.peek()? != NULL {
            return visitor.visit_some(self);
        }
        self.next()?;
        visitor.visit_none()
    }

    fn deserialize_unit<V: Visitor<'t>>(self, visitor: V) -> Read<V::Value> {
        if self.next()? != NULL {
            return Err(Refused);
        }
        visitor.visit_unit()
    }

    fn deserialize_unit_struct<V: Visitor<'t>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Read<V::Value> {
        self.deserialize_unit(visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'t>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Read<V::Value> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_tuple<V: Visitor<'t>>(self, _: usize, visitor: V) -> Read<V::Value> {
        self.list(visitor)
    }

    fn deserialize_tuple_struct<V: Visitor<'t>>(
        self,
        _: &'static str,
        _: usize,
        visitor: V,
    ) -> Read<V::Value> {
        self.list(visitor)
    }

    fn deserialize_struct<V: Visitor<'t>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Read<V::Value> {
        // An empty table of Lua is written as an empty list.
        if self.peek()? % KINDS != OBJECT {
            return self.list(visitor);
        }
        self.next()?;
        let row = self.names.row_of(fields)?;
        let value = visitor.visit_map(Members {
            reader: self,
            name,
            fields,
            row,
        })?;
        self.close()?;
        Ok(value)
    }

    /// No row of the export has one. The text is read as before if one comes.
    fn deserialize_enum<V: Visitor<'t>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        _: V,
    ) -> Read<V::Value> {
        Err(Refused)
    }

    fn deserialize_bytes<V: Visitor<'t>>(self, _: V) -> Read<V::Value> {
        Err(Refused)
    }

    fn deserialize_byte_buf<V: Visitor<'t>>(self, _: V) -> Read<V::Value> {
        Err(Refused)
    }

    fn deserialize_ignored_any<V: Visitor<'t>>(self, visitor: V) -> Read<V::Value> {
        self.skip()?;
        visitor.visit_unit()
    }
}

struct Items<'r, 't>(&'r mut Reader<'t>);

impl<'t> de::SeqAccess<'t> for Items<'_, 't> {
    type Error = Refused;

    fn next_element_seed<S: DeserializeSeed<'t>>(&mut self, seed: S) -> Read<Option<S::Value>> {
        if self.0.peek()? == END {
            return Ok(None);
        }
        seed.deserialize(&mut *self.0).map(Some)
    }
}

/// The entries of a map, whose keys are texts of their own.
struct Entries<'r, 't>(&'r mut Reader<'t>);

impl<'t> de::MapAccess<'t> for Entries<'_, 't> {
    type Error = Refused;

    fn next_key_seed<S: DeserializeSeed<'t>>(&mut self, seed: S) -> Read<Option<S::Value>> {
        let word = self.0.peek()?;
        if word == END {
            return Ok(None);
        }
        self.0.next()?;
        let key = self.0.names.get((word / KINDS) as usize)?;
        seed.deserialize(key.into_deserializer()).map(Some)
    }

    fn next_value_seed<S: DeserializeSeed<'t>>(&mut self, seed: S) -> Read<S::Value> {
        seed.deserialize(&mut *self.0)
    }
}

/// The fields of a struct, whose keys are known by their place in it.
struct Members<'r, 't> {
    reader: &'r mut Reader<'t>,
    name: &'static str,
    fields: &'static [&'static str],
    row: usize,
}

impl<'t> de::MapAccess<'t> for Members<'_, 't> {
    type Error = Refused;

    fn next_key_seed<S: DeserializeSeed<'t>>(&mut self, seed: S) -> Read<Option<S::Value>> {
        let word = self.reader.peek()?;
        if word == END {
            return Ok(None);
        }
        self.reader.next()?;
        let id = (word / KINDS) as usize;
        let names = &mut *self.reader.names;
        let mut place = *names.places.get(self.row + id).ok_or(Refused)?;
        if place == 0 {
            place = place_of(names.get(id)?, self.name, self.fields);
            names.places[self.row + id] = place;
        }
        seed.deserialize(Place(place - 1)).map(Some)
    }

    fn next_value_seed<S: DeserializeSeed<'t>>(&mut self, seed: S) -> Read<S::Value> {
        seed.deserialize(&mut *self.reader)
    }
}

/// Names a field also goes by, which serde lists behind its own and does not
/// count. A test reads the sources for new ones.
const ALSO: [(&str, &str); 1] = [("StateUnit", "type")];

/// The place of a field among those of its struct, counted from one. The
/// last code is for keys serde skips. `row_of` checks that the two cannot overlap.
#[cold]
#[inline(never)]
fn place_of(key: &str, name: &str, fields: &[&str]) -> u8 {
    let Some(at) = fields.iter().position(|field| *field == key) else {
        return u8::MAX;
    };
    let also = |field: &&&str| ALSO.contains(&(name, **field));
    (at + 1 - fields[..=at].iter().filter(also).count()) as u8
}

struct Place(u8);

impl<'t> de::Deserializer<'t> for Place {
    type Error = Refused;

    fn deserialize_any<V: Visitor<'t>>(self, visitor: V) -> Read<V::Value> {
        visitor.visit_u64(self.0.into())
    }

    serde::forward_to_deserialize_any! {
        <V: Visitor<'t>>
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct seq tuple tuple_struct map struct enum
        identifier ignored_any
    }
}

/// How many names a table has room for. A stock game has some 540; overhaul
/// modpacks with dozens of custom resources, civics, and moments exceed 768.
const NAMES: usize = 2048;
/// More than twice the structs that are read from a tape.
const STRUCTS: usize = 128;

/// The names met so far, by their numbers, and which field each is in every
/// struct. So a name is compared once, however many cities and turns have it.
#[derive(Default)]
struct Names {
    /// One behind the other with a quote behind each, as [`lay`] wants them.
    text: String,
    /// Where each begins in there, and its length.
    spans: Vec<[u32; 2]>,
    /// The structs by the address of their list of fields, and where the row of
    /// each begins. The address decides where to look first.
    rows: Vec<(usize, usize)>,
    structs: usize,
    /// Each rival keeps a row per struct. With 2,048 names a row takes
    /// 2 KiB in Wasm and 8 KiB in Lua. Zero means nobody has asked yet.
    places: Vec<u8>,
}

impl Names {
    fn get(&self, id: usize) -> Read<&str> {
        let &[from, length] = self.spans.get(id).ok_or(Refused)?;
        let from = from as usize;
        self.text.get(from..from + length as usize).ok_or(Refused)
    }

    /// Number the new names of a row. Where there are too many, the row is left
    /// to the text's own reader, and the next one begins a new table.
    fn learn(&mut self, row: &str, new: &[[u32; 2]]) -> Option<()> {
        if self.spans.len() + new.len() > NAMES {
            *self = Self::default();
            return None;
        }
        for &[from, length] in new {
            let from = from as usize;
            let name = row.get(from..from + length as usize)?;
            self.spans.push([self.text.len() as u32, length]);
            self.text.push_str(name);
            self.text.push('"');
        }
        Some(())
    }

    /// Where the row of a struct begins.
    fn row_of(&mut self, fields: &'static [&'static str]) -> Read<usize> {
        // A wider schema needs the ordinary text reader. Never truncate a
        // field index or confuse the last real field with an unknown key.
        if fields.len() >= usize::from(u8::MAX) {
            return Err(Refused);
        }
        if self.rows.is_empty() {
            self.rows.resize(STRUCTS, (0, 0));
        }
        let address = fields.as_ptr().addr();
        let mut slot = address / 8 % STRUCTS;
        loop {
            let (known, row) = self.rows[slot];
            if known == address {
                return Ok(row);
            }
            if known == 0 {
                break;
            }
            slot = (slot + 1) % STRUCTS;
        }
        // One free place always ends the search above.
        if self.structs + 1 == STRUCTS {
            return Err(Refused);
        }
        self.structs += 1;
        let row = self.places.len();
        self.places.reserve_exact(NAMES);
        self.places.resize(row + NAMES, 0);
        self.rows[slot] = (address, row);
        Ok(row)
    }
}
