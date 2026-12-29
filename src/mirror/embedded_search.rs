//! Share one substring index across all the Workshop's readers of a board export.
//!
//! A turn settles dozens of possible order outcomes, almost all absent. In the
//! Lua build even the fast native byte search for each one is expensive. Index
//! only recent appends. The journal and the exact per-reader hits still span
//! the whole game. An infrequent reader scans its older gap the usual way.

use super::line_hits;
use std::collections::VecDeque;

type Range = (usize, usize);
const RECENT_FRAMES: usize = 8;

#[derive(Default)]
pub(super) struct Recent {
    frames: VecDeque<Frame>,
}

impl Recent {
    /// The edits replaced old bytes start..end with a shorter stretch.
    /// Whole appends past that cut are identical, including their relative
    /// word links. The first word need no longer be aligned in memory:
    /// searches try all four alignments and verify hits in the actual text.
    pub(super) fn retire(&mut self, raw: &str, start: usize, end: usize, removed: usize) {
        let changed = self.frames.partition_point(|frame| frame.start < end);
        let old = self.frames.drain(..changed).next();
        for frame in &mut self.frames {
            frame.start -= removed;
            frame.end -= removed;
            frame.words -= removed;
            for newline in &mut frame.newlines {
                *newline -= removed;
            }
        }
        // Reuse the old allocation for the changed lines. An expired gap
        // before eight intact frames is searched directly, as in append.
        let until = self.frames.front().map_or(raw.len(), |frame| frame.start);
        if start < until && self.frames.len() < RECENT_FRAMES {
            let mut edited = old.unwrap_or_default();
            edited.index(&raw[..until], start);
            self.frames.push_front(edited);
        }
    }

    pub(super) fn append(&mut self, raw: &str, from: usize) {
        // The opening board also settles *every* frame of the preceding
        // turn. Keep its opening sweep, up to six replans and the new frame
        // together until retirement replaces the suffix. A longer sequence
        // remains correct through the ordinary scan of an expired gap.
        if self.frames.len() == RECENT_FRAMES {
            self.frames.rotate_left(1);
        } else {
            self.frames.push_back(Frame::default());
        }
        self.frames.back_mut().unwrap().index(raw, from);
    }

    pub(super) fn hits(
        &self,
        raw: &str,
        mut from: usize,
        needle: &str,
        out: &mut Vec<Range>,
    ) -> usize {
        // Seven bytes always include a whole aligned four-byte word.
        if needle.len() < WHOLE || needle.as_bytes().contains(&b'\n') {
            return line_hits(raw, from, needle, out);
        }
        for frame in &self.frames {
            if from < frame.start {
                from = line_hits(&raw[..frame.start], from, needle, out);
            }
            if from == frame.start {
                frame.hits(raw.as_bytes(), needle.as_bytes(), out);
                from = frame.end;
            }
        }
        if from < raw.len() {
            return line_hits(raw, from, needle, out);
        }
        from
    }
}

/// A run of this many bytes holds a whole word of the text wherever it lies.
const WHOLE: usize = 7;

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

impl Frame {
    fn index(&mut self, raw: &str, start: usize) {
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
        self.newlines.clear();
        let mut from = 0;
        while let Some(at) = line_break(&bytes[from..]) {
            self.newlines.push(start + from + at);
            from += at + 1;
        }
    }

    fn hits(&self, raw: &[u8], needle: &[u8], out: &mut Vec<Range>) {
        let base = out.len();
        let mut record = |hit: usize| {
            // Only the entire literal, in the original bytes, is evidence.
            if !raw[hit..self.end].starts_with(needle) {
                return;
            }
            let line = self.newlines.partition_point(|&nl| nl < hit);
            let start = if line == 0 {
                self.start
            } else {
                self.newlines[line - 1] + 1
            };
            let mut end = self.newlines[line];
            if raw[end - 1] == b'\r' {
                end -= 1;
            }
            if hit + needle.len() <= end && out.last() != Some(&(start, end)) {
                out.push((start, end));
            }
        };
        // Names begin alike and end apart, so look for the last seven bytes.
        let tail = needle.len() - WHOLE;
        for (skip, word) in needle.windows(4).enumerate().skip(tail) {
            let mut word = self.heads[bucket(word.try_into().unwrap())] as usize;
            while word != 0 {
                let at = self.words + (word - 1) * 4;
                word = self.previous[word - 1] as usize;
                if at >= self.start + skip {
                    record(at - skip);
                }
            }
        }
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
fn retiring_turns_keeps_unchanged_indexes_at_every_new_alignment() {
    for cut in 1..=4 {
        for kept in [0, 1, 3, RECENT_FRAMES, RECENT_FRAMES + 1] {
            let mut raw = String::new();
            let mut index = Recent::default();
            let add = |raw: &mut String, index: &mut Recent, text: &str| {
                let start = raw.len();
                raw.push_str(text);
                index.append(raw, start);
            };
            add(&mut raw, &mut index, "abcde prefix\n\"state\" early\r\n");
            let start = raw.find('"').unwrap();
            add(&mut raw, &mut index, "é settled 1234567\nkept line\r\n");
            let end = raw.find("1234567").unwrap() + 7;
            for n in 0..kept {
                add(
                    &mut raw,
                    &mut index,
                    &format!("{n} é order_refused {n} order_refused\r\n\"state\" new\n\n"),
                );
            }
            let newest = index.frames.back().unwrap().previous.as_ptr();
            let replacement = format!("\"state\"{}\n", "x".repeat(end - start - cut - 8));
            raw.replace_range(start..end, &replacement);
            index.retire(&raw, start, end, cut);
            if kept > 0 {
                assert_eq!(index.frames.back().unwrap().previous.as_ptr(), newest);
            }
            add(&mut raw, &mut index, "another order_refused\n");
            assert!(index.frames.len() <= RECENT_FRAMES);
            for from in std::iter::once(0).chain(raw.match_indices('\n').map(|(at, _)| at + 1)) {
                for needle in [
                    "",
                    "\"state\"",
                    "é order",
                    "order_refused",
                    "kept line",
                    "xxxxxxx",
                    "settled",
                    "1234567",
                    "another",
                ] {
                    let mut expected = vec![];
                    let mut actual = vec![];
                    line_hits(&raw, from, needle, &mut expected);
                    assert_eq!(index.hits(&raw, from, needle, &mut actual), raw.len());
                    assert_eq!(actual, expected, "{cut} {kept} {from} {needle:?}");
                }
            }
        }
    }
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
        index.append(&log, starts[n]);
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
