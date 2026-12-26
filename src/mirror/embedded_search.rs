//! Share one substring index across all the Workshop's readers of a board export.
//!
//! A turn settles dozens of possible order outcomes, almost all absent. In the
//! Lua build even the fast native byte search for each one is expensive. Index
//! only recent appends. The journal and the exact per-reader hits still span
//! the whole game. An infrequent reader scans its older gap the usual way.

use super::line_hits;
use std::collections::VecDeque;

type Range = (usize, usize);

#[derive(Default)]
pub(super) struct Recent {
    frames: VecDeque<Frame>,
}

impl Recent {
    pub(super) fn replace_suffix(&mut self, raw: &str, start: usize) {
        // Keep the allocations. The changed suffix is the only part the
        // readers that were current need to search again.
        self.frames.truncate(1);
        if let Some(frame) = self.frames.front_mut() {
            frame.index(raw, start);
        } else {
            self.append(raw, start);
        }
    }

    pub(super) fn append(&mut self, raw: &str, from: usize) {
        // The opening board also settles *every* frame of the preceding
        // turn. Keep its opening sweep, up to six replans and the new frame
        // together until retirement replaces the suffix. A longer sequence
        // remains correct through the ordinary scan of an expired gap.
        if self.frames.len() == 8 {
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
        // Seven bytes always include a whole aligned four-byte word. We also
        // index the two shorter literals repeatedly requested on every board.
        let short = matches!(needle, "\"seat\"" | "\"gp\"");
        if (needle.len() < 7 && !short) || needle.as_bytes().contains(&b'\n') {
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

#[derive(Default)]
struct Frame {
    start: usize,
    end: usize,
    // One link per aligned word. A zero link ends a chain, the others are
    // one-based word indices relative to this frame.
    heads: Vec<u32>,
    previous: Vec<u32>,
    newlines: Vec<usize>,
    short: Vec<usize>,
}

fn bucket(word: &[u8]) -> usize {
    let word = u32::from_le_bytes(word[..4].try_into().unwrap());
    (word.wrapping_mul(2654435761) >> 18) as usize
}

impl Frame {
    fn index(&mut self, raw: &str, start: usize) {
        let bytes = &raw.as_bytes()[start..];
        self.start = start;
        self.end = raw.len();
        self.heads.clear();
        self.heads.resize(1 << 14, 0);
        self.previous.clear();
        self.previous.reserve(bytes.len() / 4);
        self.short.clear();
        for (i, word) in bytes.as_chunks::<4>().0.iter().enumerate() {
            // The journal ends in a newline. Even a final four-byte literal
            // therefore has one of its first two pairs in a complete word.
            let value = u32::from_le_bytes(*word);
            self.short_pair(value as u16, 4 * i);
            self.short_pair((value >> 16) as u16, 4 * i + 2);
            let head = &mut self.heads[bucket(word)];
            self.previous.push(*head);
            *head = i as u32 + 1;
        }
        self.newlines.clear();
        self.newlines
            .extend(memchr::memchr_iter(b'\n', bytes).map(|i| i + start));
    }

    #[inline]
    fn short_pair(&mut self, pair: u16, at: usize) {
        if pair == u16::from_le_bytes(*b"\"g") || pair == u16::from_le_bytes(*b"\"s") {
            self.short.push(at);
        } else if at != 0
            && (pair == u16::from_le_bytes(*b"gp") || pair == u16::from_le_bytes(*b"se"))
        {
            self.short.push(at - 1);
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
        if needle.len() < 7 {
            for &at in &self.short {
                record(self.start + at);
            }
            return;
        }
        for skip in 0..4 {
            let mut word = self.heads[bucket(&needle[skip..])] as usize;
            while word != 0 {
                let at = (word - 1) * 4;
                word = self.previous[word - 1] as usize;
                if at < skip {
                    continue;
                }
                record(self.start + at - skip);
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

#[cfg(any())]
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
