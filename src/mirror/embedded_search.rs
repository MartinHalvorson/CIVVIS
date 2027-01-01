//! Share one substring index across all readers of a board export.
//!
//! A turn settles dozens of possible order outcomes, almost all absent. In the
//! Lua build even the fast native byte search for each one is expensive. Index
//! only the turn that is played. The journal and the exact per-reader hits still span
//! the whole game. An infrequent reader scans its older gap the usual way.

use super::line_hits;
#[cfg(test)]
use super::EVENTS_READ;

type Range = (usize, usize);

/// Index each board as it comes. Readers settling orders on the next board
/// still want the one just indexed. Only index the rest if asked.
#[derive(Default)]
pub(super) struct Recent {
    /// Where the turn begins that is still played. The readers that come to
    /// what is before are few.
    open: usize,
    earlier: Option<Earlier>,
    newest: Frame,
}

struct Earlier {
    /// The last append before `newest`, or the whole earlier stretch if a cut
    /// erased the boundary. Ends exactly where `newest` starts.
    last: Frame,
    /// From `open` to `last.start`. Either stretch may contain many lines.
    prefix: Option<Frame>,
}

impl Recent {
    /// Native readers often ask dozens of questions about the same append.
    /// Index only its complete rows. Scan any older gap directly, including
    /// an archive already on disk when the worker started.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn append_file(&mut self, raw: &str, from: usize) {
        let added = &raw[from..];
        // Keep a single export's worth of links. Tiny receipts cost less
        // to scan than to index. A large catch-up may span an entire game.
        if (LONG..=1 << 20).contains(&added.len()) {
            self.open = from;
            self.newest.index(raw, from, line_ends(added));
        }
    }

    /// The text was cut, and `moved` tells where a byte went. The newest append
    /// only moves if the last cut, which ends at `cut`, lies before it.
    #[cfg(any(target_arch = "wasm32", test))]
    pub(super) fn follow(
        &mut self,
        raw: &str,
        through: usize,
        cut: usize,
        moved: impl Fn(usize) -> usize,
    ) {
        self.open = through;
        self.earlier = None;
        let start = moved(self.newest.start);
        if cut <= self.newest.start && through <= start {
            self.newest.words = start + (self.newest.words - self.newest.start);
            self.newest.end = raw.len();
            self.newest.start = start;
        } else {
            self.newest.index(raw, through, line_ends(&raw[through..]));
        }
    }

    /// The log ends earlier again, with `raw`.
    #[cfg(any(target_arch = "wasm32", test))]
    pub(super) fn rewind(&mut self, raw: &str) {
        self.earlier = None;
        let from = self.newest.start.min(raw.len());
        self.newest.index(raw, from, line_ends(&raw[from..]));
    }

    /// `ends` are the line ends of what was appended, counted from `from`.
    #[cfg(any(target_arch = "wasm32", test))]
    pub(super) fn append(&mut self, raw: &str, from: usize, ends: Vec<usize>) {
        let old = self.earlier.take();
        if self.open <= self.newest.start && self.newest.start < from && self.newest.end == from {
            // Appending can move the string, but the index holds only byte
            // offsets. Give the new board the older one's buffers to refill.
            let spare = old.map(|old| old.last).unwrap_or_default();
            self.earlier = Some(Earlier {
                last: std::mem::replace(&mut self.newest, spare),
                prefix: None,
            });
        }
        self.newest.index(raw, from, ends);
    }

    pub(super) fn hits(
        &mut self,
        raw: &str,
        mut from: usize,
        needle: &str,
        out: &mut Vec<Range>,
    ) -> usize {
        if self.newest.end != raw.len()
            || needle.len() < SHORTEST
            || needle.as_bytes().contains(&b'\n')
        {
            return line_hits(raw, from, needle, out);
        }
        let start = self.newest.start;
        if from < self.open.min(start) {
            from = line_hits(&raw[..self.open.min(start)], from, needle, out);
        }
        if from < start {
            let open = self.open;
            let earlier = self.earlier.get_or_insert_with(|| Earlier {
                last: Frame::between(raw, open, start),
                prefix: None,
            });
            let last = earlier.last.start;
            if from < last {
                let prefix = earlier
                    .prefix
                    .get_or_insert_with(|| Frame::between(raw, open, last));
                prefix.hits(raw.as_bytes(), from, needle.as_bytes(), out);
                from = last;
            }
            earlier
                .last
                .hits(raw.as_bytes(), from, needle.as_bytes(), out);
            from = start;
        }
        self.newest
            .hits(raw.as_bytes(), from, needle.as_bytes(), out);
        self.newest.end
    }

    /// Where `needle` begins in `raw[row]`, counted from the row's start and in
    /// order. `None` if that is quicker read: a short row, or an unindexed one.
    pub(super) fn places(&self, raw: &str, row: Range, needle: &str) -> Option<Vec<usize>> {
        let (start, end) = row;
        if end - start < LONG || needle.len() < SHORTEST {
            return None;
        }
        let frame = [
            Some(&self.newest),
            self.earlier.as_ref().map(|old| &old.last),
        ]
        .into_iter()
        .flatten()
        .find(|frame| frame.start <= start && end <= frame.end)?;
        let mut places = Vec::new();
        frame.each(raw.as_bytes(), start, needle.as_bytes(), |hit| {
            if hit + needle.len() <= end {
                places.push(hit - start);
            }
        });
        places.sort_unstable();
        Some(places)
    }
}

/// A run of this many bytes holds a whole word of the text wherever it lies.
const WHOLE: usize = 7;

/// One byte less does so in three of four positions. In the fourth it follows
/// the first byte of a word, and that byte can be any of 256.
const SHORTEST: usize = WHOLE - 1;

/// To read a row that is shorter takes no longer than to look a word up.
const LONG: usize = 16 * 1024;

/// Words are told apart by their remainder. Lua has no cheaper mixing step.
const BUCKETS: usize = 16381;

#[derive(Default)]
struct Frame {
    start: usize,
    end: usize,
    /// Where the first indexed word begins, at most three bytes after `start`.
    words: usize,
    // One link per aligned word. A zero link ends a chain, the others are
    // one-based word indices relative to `words`.
    heads: Vec<u32>,
    previous: Vec<u32>,
    /// Counted from `start`.
    newlines: Vec<usize>,
}

#[inline]
fn bucket(word: [u8; 4]) -> usize {
    u32::from_le_bytes(word) as usize % BUCKETS
}

/// Put every word of `text` in front of the chain of its bucket. The Workshop
/// package has this one written by hand, in `Natives.lua`, under this name.
#[inline(never)]
fn link_words(text: &[u8], heads: &mut [u32; BUCKETS], previous: &mut [u32]) {
    let words = text.as_chunks::<4>().0;
    for (i, (word, previous)) in words.iter().zip(previous).enumerate() {
        *previous = std::mem::replace(&mut heads[bucket(*word)], i as u32 + 1);
    }
}

/// Find the end of one JSONL record. LLVM can specialize memchr for a
/// constant byte. Give the Lua translator a stable name for this exact
/// search so it never has to guess which byte was baked into a call.
#[inline(never)]
fn line_break(text: &[u8]) -> Option<usize> {
    memchr::memchr(b'\n', text)
}

/// Where the lines of `text` end.
pub(super) fn line_ends(text: &str) -> Vec<usize> {
    let mut ends = Vec::new();
    let mut from = 0;
    while let Some(at) = line_break(&text.as_bytes()[from..]) {
        ends.push(from + at);
        from += at + 1;
    }
    ends
}

impl Frame {
    fn between(raw: &str, from: usize, to: usize) -> Self {
        let mut frame = Self::default();
        frame.index(&raw[..to], from, line_ends(&raw[from..to]));
        frame
    }

    fn index(&mut self, raw: &str, start: usize, newlines: Vec<usize>) {
        let bytes = &raw.as_bytes()[start..];
        self.start = start;
        self.end = raw.len();
        // Begin on a word of the memory, which Lua reads in one step.
        let skip = (bytes.as_ptr() as usize).wrapping_neg() % 4;
        self.words = start + skip;
        let words = bytes.get(skip..).unwrap_or_default();
        self.heads.clear();
        self.heads.resize(BUCKETS, 0);
        if self.previous.len() < words.len() / 4 {
            // The old links are no use. Give them back first, and take no more
            // than this text needs: the game never gives memory back.
            self.previous = Vec::new();
            self.previous = vec![0; words.len() / 4];
        }
        let heads = self.heads.as_mut_slice().try_into().unwrap();
        link_words(words, heads, &mut self.previous);
        self.newlines = newlines;
    }

    /// Every place from `from` on where `needle` begins, each once, in no order.
    fn each(&self, raw: &[u8], from: usize, needle: &[u8], mut found: impl FnMut(usize)) {
        // Only the entire literal, in the original bytes, is evidence.
        let stands =
            |hit: usize| raw.get(hit) == Some(&needle[0]) && raw[hit..self.end].starts_with(needle);
        // Names begin alike and end apart, so look for the last seven bytes.
        let tail = needle.len().saturating_sub(WHOLE);
        for (skip, word) in needle.windows(4).enumerate().skip(tail) {
            let mut word = self.heads[bucket(word.try_into().unwrap())] as usize;
            while word != 0 {
                let at = self.words + (word - 1) * 4;
                // The words of a chain stand in it from the last to the first.
                if at < from + skip {
                    break;
                }
                word = self.previous[word - 1] as usize;
                if stands(at - skip) {
                    found(at - skip);
                }
            }
        }
        if needle.len() >= WHOLE {
            return;
        }
        // At the start of the text the byte before is not part of a word.
        if from + 3 == self.words && stands(from) {
            found(from);
        }
        let first = bucket([0, needle[0], needle[1], needle[2]]);
        for before in 0..256 {
            let mut word = self.heads[(first + before) % BUCKETS] as usize;
            while word != 0 {
                let at = self.words + (word - 1) * 4;
                if at + 1 < from {
                    break;
                }
                word = self.previous[word - 1] as usize;
                if stands(at + 1) {
                    found(at + 1);
                }
            }
        }
    }

    /// The lines from `from` on, which is where one begins.
    fn hits(&self, raw: &[u8], from: usize, needle: &[u8], out: &mut Vec<Range>) {
        let base = out.len();
        self.each(raw, from, needle, |hit| {
            let line = self.newlines.partition_point(|&nl| self.start + nl < hit);
            let start = if line == 0 {
                self.start
            } else {
                self.start + self.newlines[line - 1] + 1
            };
            let mut end = self.start + self.newlines[line];
            if raw[end - 1] == b'\r' {
                end -= 1;
            }
            if hit + needle.len() <= end && out.last() != Some(&(start, end)) {
                out.push((start, end));
            }
        });
        // Different byte alignments can name the same line. Earlier calls
        // already appended their distinct lines in file order.
        out[base..].sort_unstable();
        let mut unique = base;
        for i in base..out.len() {
            if i == base || out[unique - 1] != out[i] {
                out[unique] = out[i];
                unique += 1;
            }
        }
        out.truncate(unique);
    }
}

#[test]
fn settling_the_last_board_keeps_its_index_without_reading_the_one_before() {
    let mut index = Recent::default();
    let mut log = String::new();
    let add = |index: &mut Recent, log: &mut String, line: &str| {
        let from = log.len();
        log.push_str(line);
        index.append(log, from, line_ends(line));
        from
    };
    add(&mut index, &mut log, "éorder_refused\r\n");
    let from = add(&mut index, &mut log, "order_refused\nother row\n");
    let heads = index.newest.heads.as_ptr();
    let links = index.newest.previous.as_ptr();
    add(&mut index, &mut log, "last order_refused\n");
    let mut got = Vec::new();
    index.hits(&log, from, "order_refused", &mut got);
    let earlier = index.earlier.as_ref().unwrap();
    assert_eq!(earlier.last.heads.as_ptr(), heads);
    assert_eq!(earlier.last.previous.as_ptr(), links);
    assert!(earlier.prefix.is_none());
    let mut fresh = Vec::new();
    line_hits(&log, from, "order_refused", &mut fresh);
    assert_eq!(got, fresh);
    assert_eq!(got.len(), 2);
    got.clear();
    index.hits(&log, 0, "order_refused", &mut got);
    assert!(index.earlier.as_ref().unwrap().prefix.is_some());
    assert_eq!(&got[1..], &fresh);
    assert_eq!(&log[got[0].0..got[0].1], "éorder_refused");
}

#[test]
fn recent_and_expired_frames_match_fresh_scans() {
    let mut index = Recent::default();
    let mut log = String::new();
    let mut starts = Vec::new();
    for n in 0..19 {
        starts.push(log.len());
        // Rotate word alignment, include repeated hits on one line, and put
        // a UTF-8 character before the start of a match.
        log.push_str(&format!(
            "\n{}\"state\"\r\néorder_refused,\torder_refused\n\
             \"kind\": \"range_attack_refused\"\n\
             \"state\" \"state\"\n\"seat\" \"seat\"\n\"combat\"\n\"gp\"\n",
            "x".repeat(n)
        ));
        index.append(&log, starts[n], line_ends(&log[starts[n]..]));
        for needle in [
            "",
            "\"gp\"",
            "\"seat\"",
            "\"state\"",
            "state\"\r",
            "order_refused",
            "range_attack_refused",
            "refused",
            "éorder",
            "\"combat\"",
            "missing",
            "xxxxxxx",
        ] {
            let mut fresh = vec![];
            line_hits(&log, 0, needle, &mut fresh);
            for &from in &starts {
                let mut got = fresh.iter().copied().take_while(|r| r.0 < from).collect();
                assert_eq!(index.hits(&log, from, needle, &mut got), log.len());
                assert_eq!(got, fresh, "{needle:?} from {from}");
            }
        }
    }
}

#[test]
fn a_cut_text_is_searched_as_a_fresh_one() {
    let needles = [
        "\"state\"",
        "\"order_refused\"",
        "filling",
        "missing",
        "\"seat\"",
    ];
    for skew in 0..4 {
        for whole in [false, true] {
            let mut index = Recent::default();
            let mut log = format!("{}\n", "o".repeat(skew));
            let settled = log.len();
            let mut starts = Vec::new();
            for n in 0..5 {
                starts.push(log.len());
                log.push_str(&format!(
                    "\"order_refused\" {n}\n\"state\" {} filling\r\n\"seat\"\n",
                    "x".repeat(300 + n)
                ));
                index.append(&log, starts[n], line_ends(&log[starts[n]..]));
            }
            // The boards of all appends but the last, or of that one as well.
            let mut boards = Vec::new();
            line_hits(&log, 0, "\"state\"", &mut boards);
            boards.truncate(if whole { 5 } else { 4 });
            let moved = |at: usize| {
                let gone = |&(start, end): &Range| (at.min(end) - start) - 7;
                at - boards
                    .iter()
                    .take_while(|b| b.0 < at)
                    .map(gone)
                    .sum::<usize>()
            };
            let mut short = log.clone();
            for &(start, end) in boards.iter().rev() {
                short.replace_range(start..end, "\"state\"");
            }
            index.follow(&short, settled, boards.last().unwrap().1, moved);
            let newest = if whole { settled } else { moved(starts[4]) };
            assert_eq!(index.newest.start, newest);
            let new = short.len();
            short.push_str("\"order_refused\"\n\"state\" filling\n");
            index.append(&short, new, line_ends(&short[new..]));
            for needle in needles {
                let mut fresh = vec![];
                line_hits(&short, 0, needle, &mut fresh);
                for from in starts
                    .iter()
                    .map(|&start| moved(start))
                    .chain([0, settled, new])
                {
                    let mut got = fresh.iter().copied().take_while(|r| r.0 < from).collect();
                    assert_eq!(index.hits(&short, from, needle, &mut got), short.len());
                    assert_eq!(got, fresh, "{needle:?} from {from}");
                }
            }
        }
    }
}

/// What the index says of a row is what reading the row says, wherever its words lie.
#[test]
fn a_row_is_searched_as_by_reading_it() {
    let pieces = [
        "\"turn\"",
        "\"turn\":",
        "\"seat\"",
        "turn",
        "\"tur",
        "n\"",
        "\"combat\":20,",
        "\"",
        "é",
        " ",
        "x",
        "\r",
        "\"turn",
        "missin",
    ];
    let needles = [
        "\"turn\"",
        "\"seat\"",
        "\"combat\"",
        "turn\"\"",
        "\"turn\"\"turn\"",
        "xxxxxx",
        "missing",
        "absent",
        "\"gp\"",
    ];
    let mut dice = crate::rng::Rng::new(7);
    let (mut looked_up, mut found) = (0, 0);
    for skew in 0..8 {
        let mut index = Recent::default();
        let mut log = format!("{}\n", "o".repeat(skew));
        let mut before = 0;
        for _ in 0..3 {
            let from = log.len();
            for long in [true, false] {
                // On both sides of where a row is long.
                let length = if long {
                    LONG - 40 + dice.below(80)
                } else {
                    200
                };
                let row = log.len();
                while log.len() - row < length {
                    log.push_str(pieces[dice.below(pieces.len())]);
                }
                log.push('\n');
            }
            index.append(&log, from, line_ends(&log[from..]));
            let mut rows = Vec::new();
            line_hits(&log, 0, "", &mut rows);
            for needle in needles {
                for &(start, end) in &rows {
                    let row = &log.as_bytes()[start..end];
                    let Some(places) = index.places(&log, (start, end), needle) else {
                        assert!(row.len() < LONG || start < before || needle.len() < SHORTEST);
                        continue;
                    };
                    let read: Vec<usize> = (0..row.len())
                        .filter(|&at| row[at..].starts_with(needle.as_bytes()))
                        .collect();
                    assert_eq!(places, read, "{needle:?} in {start}..{end}");
                    looked_up += 1;
                    found += places.len();
                }
                let (mut got, mut fresh) = (Vec::new(), Vec::new());
                index.hits(&log, before, needle, &mut got);
                line_hits(&log, before, needle, &mut fresh);
                assert_eq!(got, fresh, "{needle:?} from {before}");
            }
            before = from;
        }
    }
    assert!(looked_up > 60 && found > 5_000, "{looked_up} {found}");
}

/// The readers of a long board say of it what they say of the same text elsewhere.
#[test]
fn a_long_board_is_known_as_by_reading_it() {
    use super::{cached_turn_hint, combat_line_may_match_in_log, json_may_have_value};
    let path = std::path::Path::new("/seat/long-board.jsonl");
    let units = "{\"combat\":20,\"turn\" : 5,\"kind\":\"UNIT_ROCK_BAND\"},".repeat(500);
    let rows = [
        format!("{{\"kind\":\"state\",\"units\":[{units}{{}}],\"turn\":7}}"),
        format!("{{\"units\":[{units}{{}}],\"kind\" \t: \"combat\",\"turn\":17}}"),
        format!("{{\"units\":[{units}{{}}],\"combat\":\"kind\",\"turn\":7.5}}"),
        "{\"kind\":\"combat\",\"turn\":8}".to_string(),
    ];
    for skew in 0..4 {
        let text = format!("{}\n{}\n", "o".repeat(skew), rows.join("\n"));
        super::append_embedded_events(path, &text, true);
        let raw = EVENTS_READ.with_borrow(|read| read.as_ref().unwrap().text.clone());
        let mut lines = Vec::new();
        line_hits(&raw, 0, "\"units\"", &mut lines);
        assert_eq!(lines.len(), 3);
        for range in lines {
            let known = EVENTS_READ.with_borrow(|read| {
                let index = &read.as_ref().unwrap().recent;
                index.places(&raw, range, "\"turn\"").is_some()
            });
            assert!(known, "looked up, not read");
            let row = &raw[range.0..range.1];
            let elsewhere = row.to_string();
            assert_eq!(
                combat_line_may_match_in_log(&raw, range),
                json_may_have_value(&elsewhere, "\"kind\"", "\"combat\"")
            );
            for turn in [3, 5, 7, 17] {
                let possible = super::turn_may_match(&elsewhere, turn);
                assert_eq!(cached_turn_hint(&raw, range, turn), Some(possible));
            }
            for word in [
                "\"turn\":",
                "\"UNIT_ROCK_BAND\"",
                "\"combat\":\"",
                "\"spy\"",
                "\"BUILDING\"",
            ] {
                let read = elsewhere.find(word);
                assert_eq!(super::place_in_row(row.as_bytes(), word), read, "{word}");
                assert_eq!(super::place_in_row(elsewhere.as_bytes(), word), read);
            }
        }
    }
}
