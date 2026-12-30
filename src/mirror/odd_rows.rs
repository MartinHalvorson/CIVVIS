//! A row of the host's export with a value this build cannot read.
//!
//! A script writes the export, in a game that other mods change: a number that
//! is not whole where the game always had a whole one, an empty table where a
//! map belongs, -1 for "none". serde refuses the whole row for one such value.
//! A seat without its board has no orders, and its next board says the same, so
//! the rival stands still for good. Here that value is left out, as an exporter
//! that did not know it would have, and the rest of the row is read.
//!
//! Only a row serde has refused comes here, so every other one costs nothing.

use serde::de::DeserializeOwned;
use std::ops::Range;

/// Each round reads the row again. A row with more kinds of odd values than
/// this is no board.
const ROUNDS: usize = 64;

/// A board without these lists is worse than none: its seat would play on as if
/// it had lost everything.
const NEEDED: [&str; 2] = ["cities", "units"];

/// The row of `kind` on `line` without the values a `T` cannot hold, and where
/// those stood. `None` for another kind of row, for one that is no JSON, and
/// where the row itself lacks something it needs or a list no board can miss.
pub(super) fn read<T: DeserializeOwned>(line: &str, kind: &str) -> Option<(T, Vec<String>)> {
    let mut row = None;
    let gone = repair(line, kind, &mut |text| {
        row = Some(serde_json::from_str(text)?);
        Ok(())
    })?;
    Some((row?, gone))
}

fn repair(
    line: &str,
    kind: &str,
    parse: &mut dyn FnMut(&str) -> serde_json::Result<()>,
) -> Option<Vec<String>> {
    #[derive(serde::Deserialize)]
    struct Head {
        kind: String,
    }
    if serde_json::from_str::<Head>(line).ok()?.kind != kind {
        return None;
    }
    let mut text = line.to_string();
    let mut gone = Vec::new();
    for _ in 0..ROUNDS {
        let Err(error) = parse(&text) else {
            return Some(gone);
        };
        // The head has shown that this is JSON. What serde still calls a fault of
        // the text is a list with more values than it may have, or a number too
        // large for its type.
        if error.line() != 1 {
            return None;
        }
        let odd = Part::at(&text, error.column())?;
        if matches!(&odd.path[..], [Step::Key(key)] if NEEDED.contains(&key.as_str())) {
            return None;
        }
        // A type that is wrong once is wrong on every row of the list, and so is
        // a number below zero where none may be. Anything else is this one's.
        let sort = Sort::of(&text.as_bytes()[odd.value.clone()]);
        let everywhere = !odd.whole_list
            && (error.to_string().starts_with("invalid type") || sort == Sort::Negative);
        let mut parts = Vec::new();
        if everywhere {
            alike(text.as_bytes(), 0, &odd.path, sort, &mut parts);
        }
        if parts.is_empty() {
            parts.push(odd.member.clone());
        }
        // From the last to the first, so that each cut meets a whole text.
        for part in parts.into_iter().rev() {
            cut(&mut text, part);
        }
        gone.push(odd.name());
    }
    None
}

/// The types serde tells apart when it refuses a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sort {
    Null,
    Bool,
    Text,
    List,
    Map,
    Fraction,
    Negative,
    Whole,
}

impl Sort {
    fn of(value: &[u8]) -> Self {
        match value[0] {
            b'n' => Self::Null,
            b't' | b'f' => Self::Bool,
            b'"' => Self::Text,
            b'[' => Self::List,
            b'{' => Self::Map,
            _ if value.iter().any(|b| matches!(b, b'.' | b'e' | b'E')) => Self::Fraction,
            b'-' => Self::Negative,
            _ => Self::Whole,
        }
    }

    fn number(self) -> bool {
        matches!(self, Self::Fraction | Self::Negative | Self::Whole)
    }
}

/// Where a value of a container stands: its key or place, all of the pair and
/// the value alone.
type Member = (Step, Range<usize>, Range<usize>);

/// One step from a container to a value in it.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Step {
    Key(String),
    /// Any place of a list.
    Row,
}

/// A member of a map, with its key, or an element of a list.
struct Part {
    member: Range<usize>,
    value: Range<usize>,
    path: Vec<Step>,
    /// A list of numbers taken out for one of them.
    whole_list: bool,
}

impl Part {
    /// The smallest part of `text` a serde error at `column` is about. The
    /// column counts the bytes read: those of the value that did not fit, or of
    /// all of a map that lacks a member; a map or list of the wrong type is met
    /// at its opening bracket.
    fn at(text: &str, column: usize) -> Option<Self> {
        let bytes = text.as_bytes();
        let mut open = blank(bytes, 0);
        let mut path = Vec::new();
        let mut found: Option<Self> = None;
        loop {
            let map = match bytes.get(open)? {
                b'{' => true,
                b'[' => false,
                _ => return found,
            };
            let mut numbers = false;
            let mut inner = None;
            for part in Members::of(bytes, open) {
                let (step, member, value) = part?;
                if inner.is_none() && column <= value.end {
                    if column < member.start {
                        return found;
                    }
                    let nested = matches!(bytes[value.start], b'{' | b'[');
                    inner = Some((step, member, value, nested));
                    if map || nested {
                        break;
                    }
                } else if !map && Sort::of(&bytes[value]).number() {
                    numbers = true;
                }
            }
            let Some((step, member, value, nested)) = inner else {
                return found;
            };
            let here = column == value.end || column == value.start;
            // In a list of numbers the place says what each one is.
            if numbers && !nested {
                let mut list = found?;
                list.whole_list = true;
                return Some(list);
            }
            path.push(step);
            open = value.start;
            found = Some(Self {
                member,
                value,
                path: path.clone(),
                whole_list: false,
            });
            if here || !nested {
                return found;
            }
        }
    }

    fn name(&self) -> String {
        let mut name = String::new();
        for step in &self.path {
            match step {
                Step::Key(key) => {
                    if !name.is_empty() {
                        name.push('.');
                    }
                    name.push_str(key);
                }
                Step::Row => name.push_str("[]"),
            }
        }
        name
    }
}

/// Every member or element at `path` below the container at `open` whose value
/// is of this `sort`.
fn alike(bytes: &[u8], open: usize, path: &[Step], sort: Sort, out: &mut Vec<Range<usize>>) {
    let Some((first, rest)) = path.split_first() else {
        return;
    };
    for part in Members::of(bytes, blank(bytes, open)) {
        let Some((step, member, value)) = part else {
            return;
        };
        if step != *first {
            continue;
        }
        if !rest.is_empty() {
            alike(bytes, value.start, rest, sort, out);
        } else if Sort::of(&bytes[value]) == sort {
            out.push(member);
        }
    }
}

/// Take `part` out of `text`, with the comma behind it or, at the end of its
/// container, the one before it.
fn cut(text: &mut String, part: Range<usize>) {
    let bytes = text.as_bytes();
    let after = blank(bytes, part.end);
    let part = if bytes.get(after) == Some(&b',') {
        part.start..after + 1
    } else {
        let mut before = part.start;
        while before > 0 && bytes[before - 1].is_ascii_whitespace() {
            before -= 1;
        }
        if before > 0 && bytes[before - 1] == b',' {
            before - 1..part.end
        } else {
            part
        }
    };
    text.replace_range(part, "");
}

/// The members of the map, or the elements of the list, that opens at `at`:
/// the step to each, the text of it, and that of its value. Nothing for any
/// other value. `None` in place of a part ends a text that stops short.
struct Members<'a> {
    bytes: &'a [u8],
    at: usize,
    map: bool,
    done: bool,
}

impl<'a> Members<'a> {
    fn of(bytes: &'a [u8], at: usize) -> Self {
        let first = bytes.get(at);
        Self {
            bytes,
            at: at + 1,
            map: first == Some(&b'{'),
            done: !matches!(first, Some(b'{' | b'[')),
        }
    }

    fn part(&mut self) -> Option<Option<Member>> {
        let start = loop {
            self.at = blank(self.bytes, self.at);
            match self.bytes.get(self.at)? {
                b'}' | b']' => return Some(None),
                b',' => self.at += 1,
                _ => break self.at,
            }
        };
        let mut step = Step::Row;
        if self.map {
            let end = text_end(self.bytes, start)?;
            let key = self.bytes.get(start + 1..end - 1)?;
            step = Step::Key(String::from_utf8_lossy(key).into_owned());
            let colon = blank(self.bytes, end);
            if self.bytes.get(colon) != Some(&b':') {
                return None;
            }
            self.at = blank(self.bytes, colon + 1);
        }
        let value = self.at..value_end(self.bytes, self.at)?;
        self.at = value.end;
        Some(Some((step, start..value.end, value)))
    }
}

impl Iterator for Members<'_> {
    type Item = Option<Member>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let part = self.part();
        self.done = !matches!(part, Some(Some(_)));
        match part {
            Some(None) => None,
            Some(part) => Some(part),
            None => Some(None),
        }
    }
}

fn blank(bytes: &[u8], mut at: usize) -> usize {
    while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
}

/// The byte behind the value at `at`.
fn value_end(bytes: &[u8], at: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = at;
    loop {
        match bytes.get(i)? {
            b'"' => {
                i = text_end(bytes, i)?;
                if depth == 0 {
                    return Some(i);
                }
                continue;
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' if depth <= 1 => return Some(i + depth),
            b'}' | b']' => depth -= 1,
            b',' | b' ' | b'\t' if depth == 0 => return Some(i),
            _ => {}
        }
        i += 1;
    }
}

/// The byte behind the string whose first quote is at `at`.
fn text_end(bytes: &[u8], at: usize) -> Option<usize> {
    let mut i = at + 1;
    loop {
        match bytes.get(i)? {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
}

#[cfg(test)]
mod tests;
