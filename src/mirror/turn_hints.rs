//! Integer turn hints shared by journal selection and order verification.
//! A hint can rule a line out. Only parsing the event can confirm its turn.

pub(super) const TURN: &str = "\"turn\"";

/// Every integer member named "turn", including duplicate and nested keys.
/// The Workshop may already have the offsets of the key within the row.
fn integers(line: &str, places: Option<Vec<usize>>) -> impl Iterator<Item = &str> {
    let bytes = line.as_bytes();
    let mut known = places.map(Vec::into_iter);
    let finder = memchr::memmem::Finder::new(TURN.as_bytes());
    let mut from = 0;
    std::iter::from_fn(move || {
        if let Some(known) = &mut known {
            return known.next();
        }
        let found = from + finder.find(&bytes[from..])?;
        from = found + 1; // Include overlapping occurrences, as on the tape.
        Some(found)
    })
    .filter_map(move |found| {
        let space = [' ', '\t', '\n', '\r'];
        let value = line[found + TURN.len()..]
            .trim_start_matches(space)
            .strip_prefix(':')?
            .trim_start_matches(space);
        let digits = value.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 || matches!(value.as_bytes().get(digits), Some(b'.' | b'e' | b'E')) {
            return None;
        }
        Some(&value[..digits])
    })
}

/// An exact request requires the decimal spelling of a u32. The improvement
/// reader instead compares the exported u64 cast to u32 and keeps overflows.
/// Preserve both rules even for malformed input such as leading zeroes.
#[derive(Clone, Copy)]
pub(super) enum Hint {
    Exact(u32),
    Other(u32),
}

impl Hint {
    fn read(digits: &str) -> Self {
        let Ok(n) = digits.parse::<u64>() else {
            return Self::Other(u32::MAX);
        };
        if n > u64::from(u32::MAX) || (digits.len() > 1 && digits.starts_with('0')) {
            Self::Other(n as u32)
        } else {
            Self::Exact(n as u32)
        }
    }

    pub(super) fn matches(self, wanted: &[u32]) -> bool {
        matches!(self, Self::Exact(turn) if wanted.contains(&turn))
    }

    pub(super) fn at_least(self, oldest: u32) -> bool {
        let (Self::Exact(turn) | Self::Other(turn)) = self;
        turn >= oldest
    }
}

/// Most events name exactly one turn. Keep it in the index itself. An empty
/// slice needs no allocation and lets an ambiguous row through to the parser.
pub(super) enum Hints {
    One(Hint),
    List(Box<[Hint]>),
}

impl Hints {
    pub(super) fn read(line: &str, places: Option<Vec<usize>>) -> Self {
        let mut hints = integers(line, places).map(Hint::read);
        let Some(first) = hints.next() else {
            return Self::List(Box::default());
        };
        let Some(second) = hints.next() else {
            return Self::One(first);
        };
        Self::List([first, second].into_iter().chain(hints).collect())
    }

    pub(super) fn allows(&self, wanted: impl Fn(Hint) -> bool) -> bool {
        match self {
            Self::One(hint) => wanted(*hint),
            Self::List(hints) => hints.is_empty() || hints.iter().copied().any(wanted),
        }
    }
}

/// Reject only rows that spell an integer turn and none of the requested
/// turns. A missing, quoted, escaped or ambiguous turn reaches the parser.
pub fn turn_may_be_any(line: &str, turns: &[u32]) -> bool {
    let mut hints = integers(line, None).map(Hint::read).peekable();
    hints.peek().is_none() || hints.any(|hint| hint.matches(turns))
}

/// An unpinned request tries the highest bound first, falling back to the
/// full walk if a turn lies outside the range of the typed decoder.
pub(super) fn turn_upper_bound(line: &str) -> (Option<u32>, bool) {
    let mut bound: Option<u32> = None;
    let mut overflow = false;
    for digits in integers(line, None) {
        match digits.parse::<u32>() {
            Ok(value) => bound = Some(bound.map_or(value, |had| had.max(value))),
            Err(_) => overflow = true,
        }
    }
    (bound, overflow)
}
