//! The turns a watched game keeps, so that it can be taken back and moved on.
//!
//! The Simulator's row of buttons (−Era, −10, −1, +1, +10, +Era) goes to a
//! turn by its number, or to the first turn of an era (operator, 2026-12-30:
//! "lest add -era, -10, -1, +1, +10, +era buttons for moving forward and
//! backward the simulation"). A game somebody plays keeps a mark of every turn
//! (`debugger.rs`). A watched one needs far fewer: nobody but the seated
//! agents plays it, the engine is deterministic, and the random stream is part
//! of the game, so a turn between two marks is the mark before it played on.
//! What is kept is therefore a mark every few turns near the one on the table,
//! fewer further off ([`Trail::thin`]), and the first turn of every world era.
//!
//! A mark holds the world and the agents as they sat, because an agent plans
//! from turn to turn and the same world played on by one that has just sat
//! down is another game.
//!
//! Going back lets go of nothing: the marks ahead are what this world plays
//! again, so going on again takes them. They are let go of when something is
//! changed that a mark does not know of ([`Session::trail_parts`]).

use std::collections::{btree_map::Entry, BTreeMap, VecDeque};

use serde_json::{json, Value};

use super::{debugger::memory_in_use, ChronicleState, Session};
use crate::ai::Ai;
use crate::game::{Game, KeptGame, UnitMoveTrail};
use crate::reasoning::{Journal, Thought};
use crate::simultaneous::SimultaneousCensus;

/// A mark is taken on every turn this divides, counted from the first.
const STRIDE: u32 = 5;
/// Ten steps and room for the engine to have read ahead.
const RECENT_TURNS: usize = 12;
/// This many marks up to the turn on the table are kept at [`STRIDE`], wherever
/// in the game that is, so going back a turn at a time plays few of them again.
const DENSE_MARKS: usize = 4;
/// Further off they are kept on every turn this divides.
const COARSE_STRIDE: u32 = 20;
/// The most marks kept of all, the first and the eras' among them. A game
/// played on for ever past its result lets go of the oldest after that.
const MOST_MARKS: usize = 32;
/// The most kept once the tab holds [`MEMORY_LINE`]. A mark is a world of its
/// own, megabytes of it on a big map late in the game.
const FEWEST_MARKS: usize = 8;
const MEMORY_LINE: usize = 3 << 28;
/// The most turns one request plays. The engine answers nothing else until it
/// is done, so the page asks for a long way in pieces.
const PLAY_MOST: u64 = 25;

/// A world as it stood when a turn opened, and who was playing it.
struct Mark {
    turn: u32,
    game: KeptGame,
    /// `None` for an agent that cannot be copied: whoever sits there stays.
    seats: Vec<Option<Box<dyn Ai + Send>>>,
    census: SimultaneousCensus,
}

/// What a watched game keeps of the turns behind it.
#[derive(Default)]
pub(super) struct Trail {
    /// Oldest first, one a turn at most.
    marks: Vec<Mark>,
    /// The first turn of each world era the game has opened, oldest first.
    eras: Vec<(u32, usize)>,
    /// The turns whose results the game was played on past, oldest first.
    results: Vec<u32>,
    /// Only rejoin a replay to the previous line from a mark taken
    /// after the last change to the world or the agents.
    changed: u32,
    preview: Option<Box<UnitPreview>>,
    recent: Recent,
}

/// When a preview goes on the table, keep the table it replaces. A step
/// backwards exchanges the two, so going on again costs no AI turns either.
/// These are consecutive, complete rounds only. Marks still cover the whole game.
#[derive(Default)]
struct Recent {
    past: VecDeque<Box<Round>>,
    future: VecDeque<Box<Round>>,
    /// On a long rewind the steps already taken lie beyond the mark
    /// being replayed. They cannot be used until its last round is known.
    beyond: VecDeque<Box<Round>>,
    partial: bool,
}

/// The world and agents at one end of a round, with the walks and decisions
/// between its ends. In the past this holds the beginning, in the future the end.
struct Round {
    // A backwards step has already paid for this opening. Moving it
    // back into the past uses no more worlds, even on a long return.
    retraced: bool,
    game: Game,
    seats: Vec<Box<dyn Ai + Send>>,
    census: SimultaneousCensus,
    paths: VecDeque<(Cursor, UnitMoveTrail)>,
    thoughts: Vec<Thought>,
    cut: u64,
    journal: Journal,
}

impl Round {
    fn exchange(&mut self, session: &mut Session) {
        std::mem::swap(&mut session.game, &mut self.game);
        std::mem::swap(&mut session.ais, &mut self.seats);
        std::mem::swap(&mut session.simultaneous_census, &mut self.census);
    }
}

impl Recent {
    fn limit() -> usize {
        // Leave headroom for the live world, the older marks and the next
        // frame. Linear memory can grow but never shrinks.
        match memory_in_use().unwrap_or(0) >> 20 {
            0..=255 => RECENT_TURNS,
            256..=383 => 4,
            _ => 0,
        }
    }

    /// Space for the return trip, only when the visitor actually goes
    /// back. Leave room for a read ahead and five turns of paths. As the
    /// heap fills, let go of the far end before the usual limits kick in.
    fn return_limit(asked: &Value, mib: usize) -> usize {
        let (turns, ceiling): (usize, usize) = match asked["retain"].as_u64() {
            // A replay between marks can grow the heap by another
            // 30 MiB. Ease back before even a ten-turn trip stops fitting.
            Some(100) if mib >= 224 => (30, 250),
            Some(100) => (100, 250),
            Some(30) => (30, 144),
            _ => return 0,
        };
        (turns + 7).min(ceiling.saturating_sub(mib) * 6)
    }

    /// Keep the opening before the preview moves past it or is let go.
    fn keep(&mut self, preview: &UnitPreview, game: &Game, journal: &Journal) {
        if preview.opened && !self.partial && self.future.len() < Self::limit() {
            let before = self.future.back().map_or(game, |round| &round.game);
            if let Some(round) = preview.round(before, journal) {
                self.future.push_back(round);
            }
        }
    }

    fn clear(&mut self) {
        self.past.clear();
        self.future.clear();
        self.beyond.clear();
    }
}

/// The turn and the seat that is up in it.
type Cursor = (u32, usize);

/// One rolling copy of the watched game. Only the newly requested seats at
/// the far end need playing as the viewer advances. The copy has no marks.
///
/// It is the same game by the same agents, so the turn it has played is the
/// turn the table plays next, and [`Session::take_turn_ahead`] puts it there
/// instead of playing it twice. For that it keeps what the agents thought.
struct UnitPreview {
    game: Game,
    seats: Vec<Box<dyn Ai + Send>>,
    census: SimultaneousCensus,
    journal: Journal,
    /// What each step did, under where it began. A step can cover the entire
    /// round in a simultaneous game.
    paths: VecDeque<(Cursor, UnitMoveTrail)>,
    said: VecDeque<(Cursor, Vec<Thought>, u64)>,
    /// The copy stands where a turn opens, and nobody has played in it.
    opened: bool,
}

impl UnitPreview {
    fn new(session: &Session) -> Option<Self> {
        // A return trip can leave several complete rounds between the
        // table and the end of its paths. Only play what lies beyond.
        let future = &session.trail.recent.future;
        let (game, seats, census, journal) = match future.back() {
            Some(last) => (&last.game, &last.seats, &last.census, &last.journal),
            None => (
                &session.game,
                &session.ais,
                &session.simultaneous_census,
                &session.journal,
            ),
        };
        let mut game = game.clone();
        game.chronicle.unit_move_trails = Default::default();
        let journal = journal.branch();
        Some(Self {
            game,
            seats: seated(seats, &journal)?,
            census: census.clone(),
            journal,
            paths: future
                .iter()
                .flat_map(|round| &round.paths)
                .cloned()
                .collect(),
            said: VecDeque::new(),
            opened: false,
        })
    }

    fn cursor(&self) -> Cursor {
        (self.game.turn, self.game.current)
    }

    /// Keep the round just played, including the state of each agent.
    /// The copy plays on with its working caches. Its walks start empty,
    /// so append just this round's walks to those on the table.
    fn round(&self, before: &Game, journal: &Journal) -> Option<Box<Round>> {
        if !self.opened || self.game.turn != before.turn.checked_add(1)? || before.is_finished() {
            return None;
        }
        let start = (before.turn, before.current);
        let paths: VecDeque<_> = self
            .paths
            .iter()
            .filter(|(at, _)| *at >= start)
            .cloned()
            .collect();
        let mut game = self.game.clone();
        game.chronicle.unit_move_trails = before.chronicle.unit_move_trails.clone();
        let trails = game.chronicle.unit_move_trails_mut();
        trails.extend(paths.iter().map(|(_, path)| path.clone()));
        trails.trim();
        let said = self.said.iter().filter(|(at, ..)| *at >= start);
        let cut = said.clone().map(|(.., cut)| cut).sum();
        let thoughts = said
            .flat_map(|(_, thoughts, _)| thoughts.iter().cloned())
            .collect();
        Some(Box::new(Round {
            retraced: false,
            game,
            seats: seated(&self.seats, journal)?,
            census: self.census.clone(),
            paths,
            thoughts,
            cut,
            journal: self.journal.branch(),
        }))
    }

    /// Let go of what was done before the table's `now`.
    fn forget_before(&mut self, now: Cursor) {
        while self.paths.front().is_some_and(|(at, _)| *at < now) {
            self.paths.pop_front();
        }
        while self.said.front().is_some_and(|(at, ..)| *at < now) {
            self.said.pop_front();
        }
    }
}

/// The same agents at another table, thinking into its journal. `None` when
/// one of them cannot be copied.
fn seated(ais: &[Box<dyn Ai + Send>], journal: &Journal) -> Option<Vec<Box<dyn Ai + Send>>> {
    ais.iter()
        .map(|ai| {
            let mut ai = ai.fork()?;
            ai.attach_journal(journal.handle());
            Some(ai)
        })
        .collect()
}

impl Trail {
    /// The newest mark at or before `turn`.
    fn before(&self, turn: u32) -> Option<usize> {
        self.marks
            .partition_point(|mark| mark.turn <= turn)
            .checked_sub(1)
    }

    /// The first turn of the era `turn` is in or, on that very turn, of the
    /// era before it.
    fn era_back(&self, turn: u32) -> Option<u32> {
        self.eras
            .iter()
            .rev()
            .map(|(first, _)| *first)
            .find(|first| *first < turn)
    }

    /// Make room, with the game on turn `now`. The first mark, the first turn
    /// of each era, the last mark and the [`DENSE_MARKS`] up to `now` stay, and
    /// of the rest one in every [`COARSE_STRIDE`] turns. Past `most` the
    /// oldest go, whatever they are, but never the first.
    fn thin(&mut self, now: u32, most: usize) {
        let near = self.marks.partition_point(|mark| mark.turn <= now);
        let near = near.saturating_sub(DENSE_MARKS)..near;
        let last = self.marks.len().saturating_sub(1);
        let eras = &self.eras;
        let mut index = 0;
        self.marks.retain(|mark| {
            let kept = index == 0
                || index == last
                || near.contains(&index)
                || mark.turn.is_multiple_of(COARSE_STRIDE)
                || eras.iter().any(|(first, _)| *first == mark.turn);
            index += 1;
            kept
        });
        if self.marks.len() > most {
            let over = self.marks.len() - most;
            self.marks.drain(1..=over);
        }
    }
}

/// Where a request asked to go.
#[derive(Clone, Copy)]
enum Goal {
    Turn(u32),
    /// The first turn of this world era, however long it is in coming.
    Era(usize),
}

impl Session {
    /// Whether this is a game that keeps a trail: one that plays itself, and
    /// is not the picture of a game of Civilization VI played elsewhere.
    fn keeps_trail(&self) -> bool {
        self.params.spectate && self.mirror.is_none()
    }

    /// Each unit's next N turns begin at the seat now up, even when
    /// playback pauses halfway through a round. Count only moves of units
    /// already on the board, from their present positions. In a player's
    /// view no other player's plans are disclosed.
    pub(super) fn add_unit_paths(&mut self, target: &str, out: &mut Value) {
        let Some(span) = super::query_value(target, "paths").and_then(|v| v.parse::<u32>().ok())
        else {
            return;
        };
        let span = span.min(5);
        let beyond = std::mem::take(&mut self.trail.recent.beyond);
        if span == 0 || !self.keeps_trail() || self.game.is_finished() {
            self.trail.preview = None;
            return;
        }
        let now = (self.game.turn, self.game.current);
        // A backwards step from X to X-1 may have had to start at a
        // mark. Its first turn of paths plays back to X. Only then are
        // the saved rounds from X+1 onwards consecutive with the table.
        if beyond
            .front()
            .is_some_and(|first| now.0.checked_add(2) == Some(first.game.turn))
            && self.trail.recent.future.is_empty()
            && !self.trail.recent.partial
        {
            self.preview_until((now.0 + 1, 0));
            if let Some(mut next) = self
                .trail
                .preview
                .as_ref()
                .and_then(|p| p.round(&self.game, &self.journal))
            {
                self.trail.preview = None;
                next.retraced = true;
                self.trail.recent.future.push_back(next);
                self.trail.recent.future.extend(beyond);
            }
        }
        let end = (now.0.saturating_add(span), now.1);
        let future = &self.trail.recent.future;
        if future
            .get(span as usize - 1)
            .is_some_and(|last| (last.game.turn, last.game.current) >= end)
        {
            self.show_paths(future.iter().flat_map(|round| &round.paths), end, span, out);
            return;
        }
        self.preview_until(end);
        if let Some(preview) = &self.trail.preview {
            self.show_paths(&preview.paths, end, span, out);
        }
    }

    fn preview_until(&mut self, end: Cursor) {
        let now = (self.game.turn, self.game.current);
        if self.trail.preview.as_ref().is_none_or(|p| p.cursor() < now) {
            self.trail.preview = UnitPreview::new(self).map(Box::new);
        }
        let Some(preview) = &mut self.trail.preview else {
            return;
        };
        preview.forget_before(now);
        while preview.cursor() < end && !preview.game.is_finished() {
            // Longer paths cross several openings. Save each one just
            // before playing past it, so a five-turn view still plays
            // only one new round when the table advances.
            self.trail.recent.keep(preview, &self.game, &self.journal);
            let at = preview.cursor();
            Self::play_seat(
                &mut preview.game,
                &mut preview.seats,
                self.simultaneous_jobs,
                &mut preview.census,
                self.keeps_rival_yields,
                self.keeps_own_yields,
            );
            let trails = preview.game.chronicle.unit_move_trails_mut();
            preview
                .paths
                .extend(trails.drain(..).map(|path| (at, path)));
            let (thoughts, cut) = preview.journal.take();
            preview.said.push_back((at, thoughts, cut));
            preview.opened = preview.game.turn != at.0;
            if preview.cursor() <= at {
                break;
            }
        }
    }

    fn show_paths<'a>(
        &self,
        walks: impl IntoIterator<Item = &'a (Cursor, UnitMoveTrail)>,
        end: Cursor,
        span: u32,
        out: &mut Value,
    ) {
        let mut positions = BTreeMap::new();
        // A Trader leaves the unit list when its route starts. Anchor its
        // preview on the same tile the map shows, even halfway through a round.
        for route in &self.game.routes {
            if let Some((Some(id), pos)) = self.game.trader_on_route(route) {
                positions.insert(id, (route.owner, pos));
            }
        }
        let mut paths = Vec::new();
        for &(at, ref trail) in walks {
            if at >= end {
                break;
            }
            if self.view_player.is_some_and(|pid| pid != trail.owner) {
                continue;
            }
            let (owner, pos) = match positions.entry(trail.unit) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => {
                    let Some(unit) = self.game.units.get(&trail.unit) else {
                        continue;
                    };
                    entry.insert((unit.owner, unit.pos))
                }
            };
            if *owner != trail.owner || trail.path.first() != Some(pos) {
                continue;
            }
            *pos = *trail.path.last().unwrap();
            paths.push(trail);
        }
        out["unit_future_turns"] = json!(span);
        out["unit_future_paths"] = json!(paths);
    }

    /// Go on to the opening of the next turn without playing it, where the
    /// copy showing the units' paths ([`Session::add_unit_paths`]) or a
    /// previous visit has played it already. `false` leaves everything as
    /// it was, for the seats to play.
    ///
    /// Whatever changes the world or its agents from outside lets go of the
    /// copy, as it does of the marks ahead ([`Session::trail_parts`]).
    pub fn take_turn_ahead(&mut self) -> bool {
        let mut round = if let Some(round) = self.trail.recent.future.pop_front() {
            round
        } else if let Some(round) = self
            .trail
            .preview
            .as_ref()
            .and_then(|preview| preview.round(&self.game, &self.journal))
        {
            round
        } else {
            return false;
        };
        self.trail_begins();
        round.exchange(self);
        self.journal
            .join(&round.journal, round.thoughts.iter().cloned(), round.cut);
        let recent = &mut self.trail.recent;
        // Across a gap one replay covers the whole interval between
        // marks, even when the page asks for it in several pieces.
        let limit = match Recent::limit() {
            RECENT_TURNS if round.retraced => recent.past.len() + 1,
            RECENT_TURNS if !recent.beyond.is_empty() => COARSE_STRIDE as usize,
            normal => normal,
        };
        if !recent.partial && limit != 0 {
            while recent.past.len() >= limit {
                recent.past.pop_front();
            }
            recent.past.push_back(round);
        } else {
            recent.past.clear();
        }
        self.trail_turn_opened();
        true
    }

    /// The world is about to be played on. The first time, it is marked as it
    /// stands: that is where the trail begins, and a page that only draws the
    /// opening world pays nothing for it.
    pub(super) fn trail_begins(&mut self) {
        if self.trail.marks.is_empty() && self.keeps_trail() {
            self.trail.eras = vec![(self.game.turn, self.game.world_era)];
            self.trail_mark();
        }
    }

    /// A single seat is about to move. Its turn can no longer be exchanged
    /// as a whole, even if the visitor switches back to Lightning mid-round.
    pub(super) fn trail_seat(&mut self) {
        self.trail_begins();
        self.trail.recent.future.clear();
        self.trail.recent.beyond.clear();
        self.trail.recent.partial = true;
    }

    /// A turn has just opened. Mark it if it is one to keep.
    pub(super) fn trail_turn_opened(&mut self) {
        if !self.keeps_trail() {
            return;
        }
        if self.trail.recent.partial {
            self.trail.recent.past.clear();
            self.trail.recent.partial = false;
        }
        let (turn, era) = (self.game.turn, self.game.world_era);
        let dawn = self
            .trail
            .eras
            .last()
            .is_none_or(|(first, last)| *first < turn && *last < era);
        if dawn {
            self.trail.eras.push((turn, era));
        }
        // A turn played again after going back has its mark already.
        let held = self
            .trail
            .before(turn)
            .is_some_and(|at| self.trail.marks[at].turn == turn);
        if !held && (dawn || turn.is_multiple_of(STRIDE)) {
            self.trail_mark();
        }
    }

    fn trail_mark(&mut self) {
        let before = self.trail.before(self.game.turn);
        let before = before.map(|at| &self.trail.marks[at].game);
        let mark = Mark {
            turn: self.game.turn,
            game: KeptGame::of(&self.game, before),
            seats: self.ais.iter().map(|ai| ai.fork()).collect(),
            census: self.simultaneous_census.clone(),
        };
        let at = self
            .trail
            .marks
            .partition_point(|kept| kept.turn < mark.turn);
        self.trail.marks.insert(at, mark);
        let tight = memory_in_use().is_some_and(|held| held >= MEMORY_LINE);
        let most = if tight { FEWEST_MARKS } else { MOST_MARKS };
        self.trail.thin(self.game.turn, most);
    }

    /// Something was changed that the marks ahead of this turn were played
    /// without, so they are of another game now.
    pub(super) fn trail_parts(&mut self) {
        self.trail.recent.clear();
        self.trail.preview = None;
        let turn = self.game.turn;
        if !self.trail.marks.is_empty() {
            self.trail.changed = self.trail.changed.max(turn);
        }
        self.trail.marks.retain(|mark| mark.turn <= turn);
        self.trail.eras.retain(|(first, _)| *first <= turn);
    }

    /// The game goes on past its result, as it would not have by itself.
    pub(super) fn trail_played_on(&mut self) {
        self.trail.recent.clear();
        self.trail.preview = None;
        // Coming back across this turn must stop at the original result.
        self.trail.recent.partial = true;
        self.trail.changed = self.trail.changed.max(self.game.turn);
        self.trail.results.push(self.game.turn);
    }

    /// Put a mark on the table: its world, and its agents in their seats.
    fn trail_take(&mut self, at: usize) {
        self.trail.recent = Recent::default();
        self.trail.preview = None;
        let mark = &self.trail.marks[at];
        self.game = mark.game.game();
        self.simultaneous_census = mark.census.clone();
        for (seat, kept) in self.ais.iter_mut().zip(&mark.seats) {
            if let Some(agent) = kept.as_ref().and_then(|agent| agent.fork()) {
                *seat = agent;
                seat.attach_journal(self.journal.handle());
            }
        }
        // From before a result the way on ends at it, until somebody plays on
        // past it again.
        let turn = self.game.turn;
        if let Some(&result) = self.trail.results.iter().find(|result| **result >= turn) {
            self.trail.marks.retain(|mark| mark.turn <= result);
            self.trail.eras.retain(|(first, _)| *first <= result);
            self.trail.results.retain(|result| *result < turn);
        }
        self.chronicle = ChronicleState::from_game(&self.game);
        // What the agents thought from here on has not been thought yet.
        self.journal.forget_from(self.game.turn);
        self.seat_fog();
    }

    /// Where the trail begins and the eras on it, for the page's buttons.
    /// `None` for a game that keeps no trail.
    pub(super) fn trail_json(&self) -> Option<Value> {
        self.keeps_trail().then(|| {
            let first = self
                .trail
                .marks
                .first()
                .map_or(self.game.turn, |mark| mark.turn);
            json!({
                "first": first,
                "eras": self.trail.eras,
                "last_era": self.game.world_era + 1 >= crate::rules::ERA_NAMES.len(),
            })
        })
    }

    /// `POST /seek`: go to another turn of a watched game.
    ///
    /// Asked with one of `by` (turns, back when negative), `era` (-1 or 1),
    /// `to` (a turn) or `to_era` (a world era's number). The nearest mark on
    /// the way is put on the table and the seated agents play on from it, at
    /// most `most` turns in one request. Where that is not far enough the
    /// answer has `done: false`, and its `to` or `to_era` is what to ask next.
    /// Going on ends early where the game does.
    ///
    /// The second half of the answer is whether the world moved.
    pub fn seek(&mut self, asked: &Value) -> (Value, bool) {
        if !self.keeps_trail() {
            return (
                json!({"error": "only a watched CIVVIS game can be taken back or moved on"}),
                false,
            );
        }
        self.trail_begins();
        let from = (self.game.turn, self.game.log.len(), self.game.is_finished());
        let first = self.trail.marks[0].turn;
        let turn = self.game.turn;
        let as_turn = |turn: i64| turn.clamp(i64::from(first), i64::from(u32::MAX)) as u32;
        let goal = if let Some(by) = asked["by"].as_i64() {
            Goal::Turn(as_turn(i64::from(turn).saturating_add(by)))
        } else if let Some(to) = asked["to"].as_i64() {
            Goal::Turn(as_turn(to))
        } else if let Some(era) = asked["to_era"].as_u64() {
            Goal::Era(era as usize)
        } else {
            match asked["era"].as_i64() {
                Some(-1) => Goal::Turn(self.trail.era_back(turn).unwrap_or(first)),
                Some(1) if self.game.world_era + 1 < crate::rules::ERA_NAMES.len() => {
                    Goal::Era(self.game.world_era + 1)
                }
                Some(1) => {
                    return (json!({"error": "this is the last era"}), false);
                }
                _ => {
                    return (
                        json!({"error": "seek needs by, to, era (-1 or 1) or to_era"}),
                        false,
                    );
                }
            }
        };
        // The nearest mark on the way: always the one before a turn behind
        // this one, and one further on only where it saves playing.
        let back = matches!(goal, Goal::Turn(to) if to < turn);
        let nearest = match goal {
            Goal::Turn(to) => self.trail.before(to),
            Goal::Era(era) => {
                let dawn = self.trail.eras.iter().find(|(_, begun)| *begun >= era);
                match dawn {
                    Some((dawn, _)) => self.trail.before(*dawn),
                    None => self.trail.marks.len().checked_sub(1),
                }
            }
        };
        // An arrow asks for the turn next to the one on screen. The
        // engine may already be a picture or two further on.
        let exchanged = match goal {
            Goal::Turn(to) if back => self.rewind_recent(to),
            Goal::Turn(to) if turn.checked_add(1) == Some(to) => self.take_turn_ahead(),
            _ => false,
        };
        if back && exchanged {
            // An exchange adds no worlds. Keep the rounds just rebuilt
            // until another gap needs space, even if that rebuild made
            // the heap grow. Always allow ten steps and their previews.
            let limit = Recent::return_limit(asked, 0).max(RECENT_TURNS + 5);
            self.trail.recent.future.truncate(limit);
        } else if !exchanged {
            if let Some(at) = nearest.filter(|at| back || self.trail.marks[*at].turn > turn) {
                let retain = Recent::return_limit(asked, memory_in_use().unwrap_or(0) >> 20);
                let mark = &self.trail.marks[at];
                let recent = &mut self.trail.recent;
                let beyond = if retain > RECENT_TURNS
                    && matches!(goal, Goal::Turn(to) if to.checked_add(1) == Some(turn))
                    && !recent.partial
                    && !self.game.is_finished()
                    && mark.turn > self.trail.changed
                    && mark.seats.iter().all(Option::is_some)
                {
                    recent.future.truncate(retain - 1);
                    std::mem::take(&mut recent.future)
                } else {
                    VecDeque::new()
                };
                self.trail_take(at);
                self.trail.recent.beyond = beyond;
            }
        }
        // Beyond the recent rounds, play from a mark once. Keep the
        // intervening rounds as they open for the following arrow presses.
        if back && !exchanged && !self.trail_reached(goal) && Recent::limit() > 0 {
            self.trail.preview = UnitPreview::new(self).map(Box::new);
        }
        let most = asked["most"]
            .as_u64()
            .unwrap_or(PLAY_MOST)
            .clamp(1, PLAY_MOST);
        for _ in 0..most {
            if self.trail_reached(goal) || !self.trail_round() {
                break;
            }
        }
        let done = self.trail_reached(goal) || self.game.is_finished();
        // The viewer's dial is the table's, not the mark's. It is put back
        // once the world has got there, and what lies ahead was played under
        // the old one.
        if done {
            if back {
                self.trail.preview = None;
            }
            let dial = self.game.disaster_frequency();
            self.game
                .set_disaster_frequency(self.params.disaster_frequency);
            if self.game.disaster_frequency() != dial {
                self.trail_parts();
            }
        }
        let moved = from != (self.game.turn, self.game.log.len(), self.game.is_finished());
        let mut out = json!({
            "error": Value::Null,
            "seed": self.game.seed,
            "turn": self.game.turn,
            "finished": self.game.is_finished(),
            "done": done,
        });
        match goal {
            Goal::Turn(to) => out["to"] = json!(to),
            Goal::Era(era) => out["to_era"] = json!(era),
        }
        (out, moved)
    }

    /// Put the complete opening at `to` back on the table. Leave everything
    /// alone if getting there would cross a gap in the recent rounds.
    fn rewind_recent(&mut self, to: u32) -> bool {
        let count = (self.game.turn - to) as usize;
        if count > self.trail.recent.past.len() {
            return false;
        }
        // The last round of the visible paths is still on the rolling
        // copy. Keep it too, or a return to this picture plays it again.
        if let Some(preview) = self.trail.preview.take() {
            self.trail.recent.keep(&preview, &self.game, &self.journal);
        }
        for _ in 0..count {
            let mut round = self.trail.recent.past.pop_back().unwrap();
            round.exchange(self);
            // A seat may have moved (or won) since this turn opened.
            // Keep the opening behind it, never a partial round as the
            // way forward.
            if !std::mem::take(&mut self.trail.recent.partial) {
                round.retraced = true;
                self.trail.recent.future.push_front(round);
            }
        }
        self.journal.forget_from(to);
        // The journal can run out before the saved rounds do. Restore
        // the decisions up to this opening from those rounds, in order,
        // one interval at a time. A cut was already counted on the way up.
        let past = &self.trail.recent.past;
        if let Some(last) = past.back().filter(|_| self.journal.is_empty()) {
            let rounds = past.iter().rev().take(COARSE_STRIDE as usize).rev();
            let thoughts = rounds.flat_map(|round| &round.thoughts);
            self.journal.join(
                &last.journal,
                thoughts.filter(|thought| thought.turn < to).cloned(),
                0,
            );
        }
        self.chronicle = ChronicleState::from_game(&self.game);
        true
    }

    fn trail_reached(&self, goal: Goal) -> bool {
        match goal {
            Goal::Turn(to) => self.game.turn >= to,
            Goal::Era(era) => self.game.world_era >= era,
        }
    }

    /// Play until the next turn opens. `false` when none did: the game is
    /// over, or its driver has given it up.
    fn trail_round(&mut self) -> bool {
        let turn = self.game.turn;
        if self.trail.preview.is_some() && self.trail.recent.future.is_empty() {
            self.preview_until((turn.saturating_add(1), 0));
        }
        if self.take_turn_ahead() {
            return true;
        }
        for _ in 0..2 * self.game.players.len() {
            if self.game.is_finished() {
                return false;
            }
            self.step_quietly();
            if self.game.turn != turn {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
#[path = "watched_tests.rs"]
mod tests;
