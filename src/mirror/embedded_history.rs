//! Retire board payloads only after the Workshop has settled their orders.
//!
//! A full board is needed for planning and as evidence on the next turn.
//! Older boards supply a much smaller set of historical observations. Keep
//! those observations in their original order alongside the other events that
//! are still read ([`SETTLED`] ones are not).
//! A turn has several boards, and each is evidence as it was decoded. Its row
//! is cut down as soon as the board after it has been read.
//! The tile reader already holds an exact merged prefix, including deltas.
//!
//! ⚠ A reader of earlier boards has to live with this: the app keeps its log
//! whole, and the planner inside the game does not. Read each board once, while
//! it is new (`climate_history::Kept`) or with the next one, or keep the field
//! in [`Record`].

use super::{
    embedded_search::line_ends, json_may_have_value, merge_chunk, tiles_chunk, EventsRead,
    TilesChunk, EVENTS_READ, SNAPSHOT_PREFIX,
};
use crate::shared_sort::SharedSort;
use serde_json::Value;
mod record;
use record::Record;

/// Rows about the orders of their own turn. Once those are settled nobody reads
/// them again, and they were half of a long game's log.
const SETTLED: [&str; 10] = [
    "host_move",
    "move_noop",
    "orders_peek_wake",
    "orders_dispatch",
    "combat_policy_applied",
    "settlement_loyalty",
    "order_verified",
    "order_failed",
    "turn_verified",
    "preview",
];

/// What the barter ledgers look for in them. A ledger may not have come that far.
const BARTERED: [&str; 2] = ["barter_short", "LUXURY_ANY;"];

#[derive(Default)]
pub(super) struct History {
    pending: Vec<Board>,
    through: usize,
    decoded: std::collections::VecDeque<Decoded>,
    /// The newest board can still be taken back (`embedded_rewind`). The boards
    /// before it then stay as they are: once cut, a row cannot be decoded again.
    pub(super) marked: bool,
}

struct Decoded {
    range: (usize, usize),
    state: Box<super::StateSnapshot>,
    // Consumed when the board first joins the ledger or is cut down.
    record: Option<Box<Record>>,
    // The current opening is evidence on two consecutive turns.
    receipt: Option<Value>,
    /// Its row has been cut down, so it cannot be decoded again.
    cut: bool,
}

/// The planner reads the board first. The order ledger and the reader
/// retiring this row will want a few of its fields in their original form.
pub(super) fn read_requested(
    raw: &str,
    range: (usize, usize),
    turn: u32,
) -> Option<super::StateSnapshot> {
    let line = &raw[range.0..range.1];
    #[cfg(any(test, feature = "embedded-orders"))]
    let pair = if line.len() < 32 * 1024 {
        // On small opening boards learning a second set of fields costs
        // more checkpoints than it saves. Leave the receipt for the ledger.
        super::json_tape::read(line).map(|state| (state, None))
    } else {
        super::json_tape::read_pair::<super::StateSnapshot, Record>(line)
    };
    #[cfg(not(any(test, feature = "embedded-orders")))]
    let pair = None;
    let (state, record) = match pair {
        Some(pair) => pair,
        None => (super::state_from_text(line).ok()?, None),
    };
    if !state.is_state_event || state.turn != turn {
        return None;
    }
    remember_board(raw, range, &state, record);
    Some(state)
}

/// Keep the exported frame before seat identity, memory and menu carry-over
/// are attached. Receipt checks need this raw board, not the planning board.
fn remember_board(
    raw: &str,
    range: (usize, usize),
    state: &super::StateSnapshot,
    record: Option<Record>,
) {
    EVENTS_READ.with_borrow_mut(|slot| {
        let Some(read) = slot.as_mut().filter(|r| r.is_current_text(raw)) else {
            return;
        };
        let recent = &mut read.history.decoded;
        if recent.back().is_some_and(|last| last.range == range) {
            return;
        }
        if recent.len() >= 8 && !recent[0].cut {
            recent.pop_front();
        }
        recent.push_back(Decoded {
            range,
            state: Box::new(state.clone()),
            record: record.map(Box::new),
            receipt: None,
            cut: false,
        });
    });
}

/// A replan can revisit several boards of the current turn. The climate
/// reader needs an earlier turn. Both decoders require the same u32 turn,
/// so a cached turn can rule a row out, never establish that it is valid.
#[cfg(any(test, feature = "embedded-orders"))]
pub(super) fn could_precede(raw: &str, range: (usize, usize), turn: u32) -> bool {
    EVENTS_READ.with_borrow(|slot| {
        let Some(read) = slot.as_ref().filter(|r| r.is_current_text(raw)) else {
            return true;
        };
        !read
            .history
            .decoded
            .iter()
            .any(|row| row.range == range && row.state.turn >= turn)
    })
}

/// Reuse a recently decoded state when settling a turn. Missing or unusual
/// rows use the existing general-purpose decoder unchanged.
pub fn embedded_cached_state(
    raw: &str,
    start: usize,
    end: usize,
) -> Option<(Value, super::StateSnapshot)> {
    EVENTS_READ.with_borrow_mut(|slot| {
        let read = slot.as_mut().filter(|r| r.is_current_text(raw))?;
        let history = &mut read.history;
        let i = history
            .decoded
            .iter()
            .position(|s| s.range == (start, end))?;
        let turn = history.decoded[i].state.turn;
        let receipt = if let Some(receipt) = &history.decoded[i].receipt {
            receipt.clone()
        } else {
            let record = history.decoded[i]
                .record
                .take()
                .map(|b| *b)
                .or_else(|| serde_json::from_str::<Record>(&raw[start..end]).ok())?;
            let receipt = (record.board() == Some(turn)).then(|| record.receipt())?;
            history.queue(start, end, turn, Some(record));
            receipt
        };
        // Older boards leave the cache on their way into the receipt list.
        // Today's opening frame must still be available tomorrow.
        let state = if i + 1 == history.decoded.len() {
            history.decoded[i].receipt = Some(receipt.clone());
            (*history.decoded[i].state).clone()
        } else if history.marked {
            (*history.decoded[i].state).clone()
        } else {
            *history.decoded.remove(i)?.state
        };
        Some((receipt, state))
    })
}

impl History {
    /// Forget the boards from byte `end` on: they leave the log.
    pub(super) fn forget_from(&mut self, end: usize) {
        self.pending.retain(|board| board.start < end);
        self.decoded.retain(|board| board.range.0 < end);
        self.marked = false;
    }

    fn queue(&mut self, start: usize, end: usize, turn: u32, record: Option<Record>) {
        if start >= self.through && self.pending.last().is_none_or(|last| last.start < start) {
            self.pending.push(Board {
                start,
                end,
                turn,
                record,
            });
        }
    }
}

struct Board {
    start: usize,
    end: usize,
    turn: u32,
    /// None once its row has been cut down.
    record: Option<Record>,
}

/// Reuse the value the receipt reader has already parsed. Save a projection
/// only when the full board has decoded successfully. The host still settles
/// orders against that full board and keeps it until its turn has passed.
pub fn embedded_ledger_state(
    raw: &str,
    start: usize,
    end: usize,
    value: Value,
) -> serde_json::Result<super::StateSnapshot> {
    let record = <Record as serde::Deserialize>::deserialize(&value).ok();
    let state = serde_json::from_value::<super::StateSnapshot>(value)?;
    let turn = state.turn;
    // A row with an unusual shape can always keep its original bytes.
    let Some(record) = record.filter(|record| record.board() == Some(turn)) else {
        return Ok(state);
    };
    EVENTS_READ.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(read) = slot.as_mut().filter(|r| r.is_current_text(raw)) else {
            return;
        };
        read.history.queue(start, end, turn, Some(record));
    });
    Ok(state)
}

#[derive(serde::Deserialize)]
struct Tile<'a> {
    kind: &'a str,
    turn: u32,
}

/// A span of the log and what stands there from now on.
struct Edit {
    start: usize,
    end: usize,
    text: String,
}

impl Edit {
    /// Say the same in `blanks` bytes more.
    fn pad(&mut self, blanks: usize) {
        match self.text.pop() {
            // Within the row, whose braces end it.
            Some(brace) => {
                self.text.extend(std::iter::repeat_n(' ', blanks));
                self.text.push(brace);
            }
            // A row that went leaves empty ones, which nobody finds a word in.
            None => self.text.extend(std::iter::repeat_n('\n', blanks)),
        }
    }
}

/// Lua moves text by whole words, several times faster if none of them has to be
/// put together from two. From this length on that is worth up to three blanks.
const LONG: usize = 4096;

/// How many empty rows go in front of `lines` at byte `from` of the log, for every
/// byte to have the place in its word that it has in the request. The log is a block
/// of its own and begins on a word.
fn blanks_before(lines: &str, from: usize) -> usize {
    #[cfg(test)]
    if let Some(blanks) = BLANKS.get() {
        return blanks;
    }
    if cfg!(target_arch = "wasm32") {
        (lines.as_ptr() as usize + 4 - from % 4) % 4
    } else {
        0
    }
}

#[cfg(test)]
thread_local! {
    static BLANKS: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// The edits of one retirement or one export, in order. Each is a whole row.
struct Cut {
    edits: Vec<Edit>,
    /// How much shorter the log is before each edit, and after the last.
    removed: Vec<usize>,
}

impl Cut {
    /// The edits of a text of `length` bytes. Long stretches between them move by
    /// whole words.
    fn new(mut edits: Vec<Edit>, length: usize) -> Self {
        edits.sort_by_key_shared(|edit| edit.start);
        edits.dedup_by_key(|edit| edit.start);
        let mut total = 0;
        let mut removed = Vec::with_capacity(edits.len() + 1);
        for i in 0..edits.len() {
            removed.push(total);
            let next = edits.get(i + 1).map_or(length, |edit| edit.start);
            let edit = &mut edits[i];
            let shorter = edit.end - edit.start - edit.text.len();
            total += shorter;
            let odd = total % 4;
            if odd > 0 && odd <= shorter && next - edit.end >= LONG {
                edit.pad(odd);
                total -= odd;
            }
        }
        removed.push(total);
        Cut { edits, removed }
    }

    /// Where the last edit ends. What comes after it only moves.
    fn end(&self) -> usize {
        self.edits.last().map_or(0, |edit| edit.end)
    }

    /// All positions are at line boundaries except SnapshotPrefix::covered, one
    /// byte past a tile line's start. If that line vanished it now ends at its start.
    fn moved(&self, at: usize) -> usize {
        let before = if at >= self.end() {
            self.edits.len()
        } else {
            self.edits.partition_point(|edit| edit.start < at)
        };
        match before.checked_sub(1).map(|last| &self.edits[last]) {
            Some(edit) if at < edit.end => edit.start - self.removed[before - 1],
            _ => at - self.removed[before],
        }
    }

    /// Cut `text` where it stands. A copy would take a second block of its
    /// size, and the game never gives memory back.
    fn apply(&self, text: &mut String) {
        // SAFETY: rows go or are replaced by other text, both as a whole.
        let bytes = unsafe { text.as_mut_vec() };
        let Some(mut to) = self.edits.first().map(|edit| edit.start) else {
            return;
        };
        for (i, edit) in self.edits.iter().enumerate() {
            let next = self.edits.get(i + 1).map_or(bytes.len(), |edit| edit.start);
            let kept = to + edit.text.len();
            bytes[to..kept].copy_from_slice(edit.text.as_bytes());
            bytes.copy_within(edit.end..next, kept);
            to = kept + next - edit.end;
        }
        bytes.truncate(to);
    }

    /// Where a row that names `needle` is now, if there still is one.
    fn row(&self, (start, end): (usize, usize), needle: &str) -> Option<(usize, usize)> {
        let at = self.moved(start);
        if start < self.end() {
            if let Ok(i) = self.edits.binary_search_by_key(&start, |edit| edit.start) {
                let text = &self.edits[i].text;
                return text.contains(needle).then_some((at, at + text.len()));
            }
        }
        Some((at, at + end - start))
    }
}

/// Keep what is known of the rows before `start` and after the last edit.
fn follow<T>(
    known: &mut crate::fast_map::FastMap<(usize, usize), T>,
    start: usize,
    cut: &Cut,
    mut shift: impl FnMut(&mut T),
) {
    let end = cut.end();
    let late: Vec<_> = known.keys().filter(|row| row.0 >= end).copied().collect();
    let late: Vec<_> = late
        .into_iter()
        .filter_map(|row| Some((row, known.remove(&row)?)))
        .collect();
    known.retain(|row, _| row.0 < start);
    for (row, mut value) in late {
        shift(&mut value);
        known.insert((cut.moved(row.0), cut.moved(row.1)), value);
    }
}

/// From this size on, the map rows of an export are merged before the log has
/// them. The rows of a few plots are no trouble.
const SWEEP: usize = 16 << 10;

/// What `ArrivalLog` still reads of a map row: which plots lie pillaged. None
/// if the row is not written as the host writes it.
fn pillaged_only(line: &str, chunk: &TilesChunk) -> Option<String> {
    use std::fmt::Write;
    let first = line.find("\"plots\":[")? + "\"plots\":[".len();
    let end = line.rfind("}]")? + 1;
    let mut text = line.get(..first)?.to_string();
    let pillaged: Vec<_> = chunk.plots.iter().filter(|plot| plot.p).collect();
    for (i, plot) in pillaged.iter().enumerate() {
        let comma = if i > 0 { "," } else { "" };
        let (vis, x, y) = (plot.vis, plot.x, plot.y);
        write!(text, r#"{comma}{{"p":true,"vis":{vis},"x":{x},"y":{y}}}"#).ok()?;
    }
    text.push_str(line.get(end..)?);
    let kept = serde_json::from_str::<TilesChunk>(&text).ok()?;
    let head = |chunk: &TilesChunk| (chunk.turn, chunk.width, chunk.height, chunk.chunk);
    (head(&kept) == head(chunk) && kept.plots.len() == pillaged.len() && text.len() < line.len())
        .then_some(text)
}

impl EventsRead {
    /// Add an export of `turn` to the log.
    pub(super) fn append(&mut self, lines: &str, turn: u32) {
        let mut ends = line_ends(lines);
        if !lines.is_empty() && !lines.ends_with('\n') {
            ends.push(lines.len());
        }
        if ends.is_empty() {
            return;
        }
        let sweep = Cut::new(self.merge_sweep(lines, &ends, turn), lines.len());
        let text = std::rc::Rc::make_mut(&mut self.text);
        let from = text.len();
        let blanks = blanks_before(lines, from);
        // Settled turns leave the log, so it soon stops growing. Doubling it
        // would hold twice the room, and the game never gives memory back. A
        // move leaves a hole behind, so take what a long game needs at once.
        let more = blanks + sweep.moved(lines.len()) + 1;
        if text.capacity() - from < more {
            let long_game = (1280usize << 10).saturating_sub(from);
            text.reserve_exact(long_game.max(more + (512 << 10)));
        }
        text.extend(std::iter::repeat_n('\n', blanks));
        let mut at = 0;
        for edit in &sweep.edits {
            text.push_str(&lines[at..edit.start]);
            text.push_str(&edit.text);
            at = edit.end;
        }
        text.push_str(&lines[at..]);
        if !text.ends_with('\n') {
            text.push('\n');
        }
        if let Some(last) = sweep.edits.last() {
            SNAPSHOT_PREFIX.with_borrow_mut(|slot| {
                if let Some(prefix) = slot {
                    prefix.covered = from + blanks + sweep.moved(last.start) + 1;
                }
            });
        }
        for end in &mut ends {
            *end = blanks + sweep.moved(*end);
        }
        ends.splice(..0, 0..blanks);
        self.recent.append(text, from, ends);
    }

    /// Every 25 turns the host tells the whole map again: 0.3 MB on the smallest
    /// one, five times that on the largest. In the log, and once more in its
    /// index, that would be the most room the planner ever needs. Merge such
    /// rows into the kept snapshot as its reader would, and leave the log what
    /// else is read of them.
    fn merge_sweep(&self, lines: &str, ends: &[usize], turn: u32) -> Vec<Edit> {
        let mut edits = Vec::new();
        let mut start = 0;
        let mut rows = Vec::new();
        for &end in ends {
            // `CivvisTiles.sweep` writes them all, with sorted members.
            if lines[start..end].starts_with("{\"chunk\":") {
                rows.push((start, end));
            }
            start = end + 1;
        }
        let size: usize = rows.iter().map(|row| row.1 - row.0).sum();
        let Some(&(_, last)) = rows.last().filter(|_| size >= SWEEP) else {
            return edits;
        };
        // A map row after its board counts for that frame only.
        let after = &lines.as_bytes()[last..];
        if memchr::memmem::find(after, b"\"kind\":\"state\"").is_none() {
            return edits;
        }
        SNAPSHOT_PREFIX.with_borrow_mut(|slot| {
            // All rows before these have to be in the snapshot.
            let merged = |covered: usize| {
                self.hits.get("\"tiles\"").is_some_and(|known| {
                    known.scanned == self.text.len()
                        && known.lines.last().is_none_or(|row| row.0 < covered)
                })
            };
            let Some(prefix) = slot.as_mut().filter(|prefix| {
                prefix.generation == self.generation
                    && prefix.path == self.path
                    && merged(prefix.covered)
            }) else {
                return;
            };
            for (start, end) in rows {
                let line = &lines[start..end];
                let Some(chunk) = tiles_chunk(line).filter(|chunk| chunk.turn <= turn) else {
                    break;
                };
                let Some(text) = pillaged_only(line, &chunk) else {
                    break;
                };
                merge_chunk(&mut prefix.snapshot, &text, &chunk);
                prefix.max_turn = prefix.max_turn.max(chunk.turn);
                edits.push(Edit { start, end, text });
            }
        });
        edits
    }

    /// Take a whole line out, with its end.
    fn without(&self, (start, end): (usize, usize)) -> Edit {
        let newline = if self.text[end..].starts_with("\r\n") {
            2
        } else {
            1
        };
        Edit {
            start,
            end: end + newline,
            text: String::new(),
        }
    }

    /// Cut the boards of settled turns, up to byte `through`, down to what is
    /// still read of them. `pending` are those among them that were parsed
    /// already. Their cities and boosts are read here for the last time.
    fn cut_boards(&mut self, pending: Vec<Board>, through: usize, oldest: u32) -> Vec<Edit> {
        let boards = self.lines_with("\"state\"");
        // Those before this were cut down while their turn was still played.
        let seen = self.dedications.seen;
        let mut pending = pending
            .into_iter()
            .skip_while(|board| board.start < seen)
            .peekable();
        let mut edits = Vec::new();
        let first = boards.partition_point(|line| line.0 < seen);
        for &(start, end) in &boards[first..] {
            if start >= through {
                break;
            }
            let line = &self.text[start..end];
            let known = pending.next_if(|board| board.start == start);
            let record = known
                .and_then(|board| board.record)
                .or_else(|| serde_json::from_str::<Record>(line).ok());
            let Some(record) = record else {
                // An unusual shape. It keeps its bytes, and may still say what
                // the one other reader asks of it.
                if let Ok(observation) = serde_json::from_str(line) {
                    self.dedications.history.observe(observation);
                }
                continue;
            };
            if record.board().is_some_and(|turn| turn < oldest) {
                if let Some(text) = record.text(line) {
                    if text.len() < end - start {
                        edits.push(Edit { start, end, text });
                    }
                }
            }
            if let Some(observation) = record.observation() {
                self.dedications.history.observe(observation);
            }
        }
        edits
    }

    /// Cut the boards of the turn being played down to the same, all but the
    /// newest. Their orders are settled from the decoded boards, and what is
    /// read of a board with the next one has been read (`great_people_used`,
    /// `previewed_cards`). Returns up to where all boards are cut down.
    fn cut_answered(&mut self, through: usize, edits: &mut Vec<Edit>) -> usize {
        let mut seen = through.max(self.dedications.seen);
        let Some(newest) = self.history.decoded.back().map(|board| board.range.0) else {
            return seen;
        };
        let boards = self.lines_with("\"state\"");
        let captures = self.lines_with("\"captured_from\"");
        let first = boards.partition_point(|line| line.0 < seen);
        for &(start, end) in boards[first..].iter().take_while(|line| line.0 < newest) {
            // `captured_wonders` reads who took a city off the earlier boards of
            // the turn.
            if captures.binary_search(&(start, end)).is_ok() {
                break;
            }
            let history = &mut self.history;
            let Some(board) = history
                .decoded
                .iter_mut()
                .find(|board| board.range == (start, end))
            else {
                break;
            };
            let turn = board.state.turn;
            let line = &self.text[start..end];
            let record = history
                .pending
                .iter_mut()
                .find(|board| board.start == start)
                .and_then(|board| board.record.take())
                .or_else(|| board.record.take().map(|record| *record))
                .or_else(|| serde_json::from_str::<Record>(line).ok())
                .filter(|record| record.board() == Some(turn));
            let Some(record) = record else {
                break;
            };
            let Some(text) = record.text(line).filter(|text| text.len() < line.len()) else {
                break;
            };
            board.receipt.get_or_insert_with(|| record.receipt());
            board.cut = true;
            history.queue(start, end, turn, None);
            if let Some(observation) = record.observation() {
                self.dedications.history.observe(observation);
            }
            edits.push(Edit { start, end, text });
            seen = end;
        }
        seen
    }

    /// Take out what no later turn reads, up to byte `through`.
    fn drop_settled(&mut self, through: usize, edits: &mut Vec<Edit>) {
        for kind in SETTLED {
            let kind = format!("\"{kind}\"");
            let lines = self.lines_with(&kind);
            let first = lines.partition_point(|line| line.0 < self.history.through);
            for &line in lines[first..].iter().take_while(|line| line.0 < through) {
                let row = &self.text[line.0..line.1];
                if json_may_have_value(row, "\"kind\"", &kind)
                    && !BARTERED.iter().any(|mark| row.contains(mark))
                {
                    edits.push(self.without(line));
                }
            }
        }
    }

    /// Take out the tiles that the kept snapshot holds: all before `covered`.
    fn drop_merged_tiles(&self, covered: usize, oldest: u32, edits: &mut Vec<Edit>) {
        let Some(tiles) = self.hits.get("\"tiles\"") else {
            return;
        };
        let first = tiles
            .lines
            .partition_point(|line| line.0 < self.history.through);
        for &line in tiles.lines[first..]
            .iter()
            .take_while(|line| line.0 < covered)
        {
            let tile = serde_json::from_str::<Tile>(&self.text[line.0..line.1]);
            if tile.is_ok_and(|tile| tile.kind == "tiles" && tile.turn < oldest) {
                edits.push(self.without(line));
            }
        }
    }

    fn retire(&mut self, oldest: u32, ledgers: &mut [&mut u64]) {
        self.history.marked = false;
        let n = self
            .history
            .pending
            .iter()
            .take_while(|b| b.turn < oldest)
            .count();
        let boards: Vec<_> = self.history.pending.drain(..n).collect();
        let through = boards
            .last()
            .map_or(self.history.through, |board| board.end);
        let mut edits = self.cut_boards(boards, through, oldest);
        let seen = self.cut_answered(through, &mut edits);
        if n == 0 && edits.is_empty() {
            return;
        }
        if n > 0 {
            self.drop_settled(through, &mut edits);
        }
        let cut = SNAPSHOT_PREFIX.with(|cell| {
            let mut slot = cell.borrow_mut();
            let prefix = slot
                .as_mut()
                .filter(|p| p.generation == self.generation && p.path == self.path);
            if let Some(prefix) = &prefix {
                self.drop_merged_tiles(prefix.covered.min(through), oldest, &mut edits);
            }
            let cut = Cut::new(edits, self.text.len());
            if let Some(prefix) = prefix {
                prefix.covered = cut.moved(prefix.covered);
            }
            cut
        });
        self.history.through = cut.moved(through);
        self.dedications.seen = cut.moved(seen);
        let Some(start) = cut.edits.first().map(|edit| edit.start) else {
            return;
        };
        let text = std::rc::Rc::make_mut(&mut self.text);
        cut.apply(text);

        // Readers can be dormant for several turns. Translate each cursor,
        // including a cursor midway through the retired turn, independently.
        for cursor in ledgers {
            **cursor = cut.moved(**cursor as usize) as u64;
        }
        for board in &mut self.history.pending {
            board.start = cut.moved(board.start);
            board.end = cut.moved(board.end);
        }
        self.history.decoded.retain_mut(|cached| {
            if cached.state.turn < oldest {
                return false;
            }
            cached.range.0 = cut.moved(cached.range.0);
            cached.range.1 = cut.moved(cached.range.1);
            true
        });
        // The boards keep their climate, no blow is ever taken out, and the
        // previews that go have been read (`previewed_cards::Kept`).
        self.deaths.seen = cut.moved(self.deaths.seen);
        self.climate.seen = cut.moved(self.climate.seen);
        self.previews.seen = cut.moved(self.previews.seen);
        // Who was really used and who won a competition is known by now, and
        // the cut rows no longer say.
        if let Some(prizes) = &mut self.prizes {
            prizes.seen = cut.moved(prizes.seen);
        }
        if let Some(people) = &mut self.people {
            people.read.rows = cut.moved(people.read.rows);
            people.read.states = cut.moved(people.read.states);
        }
        self.requested_state = None;
        // A row is the same row in its new place, so nobody searches it again.
        follow(&mut self.turn_hints, start, &cut, |turns| {
            for turn in turns {
                *turn = (cut.moved(turn.0), cut.moved(turn.1));
            }
        });
        follow(&mut self.combat_hints, start, &cut, |_| ());
        // Retiring a sweep can change the row number of every later tile.
        self.tile_boards = Default::default();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.receipt_states = None;
        }
        for (needle, hit) in &mut self.hits {
            if hit.scanned <= start {
                continue;
            }
            hit.scanned = cut.moved(hit.scanned);
            let first = hit.lines.partition_point(|row| row.0 < start);
            if first == hit.lines.len() {
                continue;
            }
            let lines = std::rc::Rc::make_mut(&mut hit.lines);
            let mut kept = first;
            for i in first..lines.len() {
                if let Some(row) = cut.row(lines[i], needle) {
                    lines[kept] = row;
                    kept += 1;
                }
            }
            lines.truncate(kept);
        }
        let through = self.history.through;
        self.recent
            .follow(text, through, cut.end(), |at| cut.moved(at));
    }
}

/// Retain the current turn and every frame that could still answer a pending order.
pub fn compact_embedded_history(oldest: u32, ledgers: &mut [&mut u64]) {
    EVENTS_READ.with(|cell| {
        if let Some(read) = cell.borrow_mut().as_mut() {
            read.retire(oldest, ledgers);
        }
    });
}

#[cfg(test)]
mod tests;
