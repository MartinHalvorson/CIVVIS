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

use std::collections::{BTreeMap, VecDeque};

use serde_json::{json, Value};

use super::{debugger::memory_in_use, ChronicleState, Session};
use crate::ai::Ai;
use crate::game::{Game, UnitMoveTrail};
use crate::reasoning::{Journal, Thought};
use crate::simultaneous::SimultaneousCensus;

/// A mark is taken on every turn this divides, counted from the first.
const STRIDE: u32 = 5;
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
    game: Game,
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
    preview: Option<Box<UnitPreview>>,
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
        let mut game = session.game.clone();
        game.chronicle.unit_move_trails = Default::default();
        let journal = session.journal.branch();
        Some(Self {
            game,
            seats: seated(&session.ais, &journal)?,
            census: session.simultaneous_census.clone(),
            journal,
            paths: VecDeque::new(),
            said: VecDeque::new(),
            opened: false,
        })
    }

    fn cursor(&self) -> Cursor {
        (self.game.turn, self.game.current)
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
        if span == 0 || !self.keeps_trail() || self.game.is_finished() {
            self.trail.preview = None;
            return;
        }
        let now = (self.game.turn, self.game.current);
        let end = (now.0.saturating_add(span), now.1);
        if self.trail.preview.as_ref().is_none_or(|p| p.cursor() < now) {
            self.trail.preview = UnitPreview::new(self).map(Box::new);
        }
        let Some(preview) = &mut self.trail.preview else {
            return;
        };
        preview.forget_before(now);
        while preview.cursor() < end && !preview.game.is_finished() {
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
        let mut positions = BTreeMap::new();
        let mut paths = Vec::new();
        for &(at, ref trail) in &preview.paths {
            if at >= end {
                break;
            }
            if self.view_player.is_some_and(|pid| pid != trail.owner) {
                continue;
            }
            let Some(unit) = self.game.units.get(&trail.unit) else {
                continue;
            };
            let pos = positions.entry(trail.unit).or_insert(unit.pos);
            if unit.owner != trail.owner || trail.path.first() != Some(pos) {
                continue;
            }
            *pos = *trail.path.last().unwrap();
            paths.push(trail);
        }
        out["unit_future_turns"] = json!(span);
        out["unit_future_paths"] = json!(paths);
    }

    /// Go on to the opening of the next turn without playing it, where the
    /// copy that shows the units' next turn ([`Session::add_unit_paths`]) has
    /// played it already and stands right there. `false` leaves everything as
    /// it was, for the seats to play.
    ///
    /// Whatever changes the world or its agents from outside lets go of the
    /// copy, as it does of the marks ahead ([`Session::trail_parts`]).
    pub(crate) fn take_turn_ahead(&mut self) -> bool {
        let now = (self.game.turn, self.game.current);
        let Some(preview) = &mut self.trail.preview else {
            return false;
        };
        if !preview.opened
            || preview.game.turn != now.0 + 1
            || preview.game.is_finished()
            || self.game.is_finished()
        {
            return false;
        }
        let Some(seats) = seated(&preview.seats, &self.journal) else {
            return false;
        };
        self.trail_begins();
        let Some(preview) = &mut self.trail.preview else {
            return false;
        };
        preview.forget_before(now);
        // The copy plays on, with what it has worked out for itself, and the
        // table has a copy of it.
        let mut game = preview.game.clone();
        game.chronicle.unit_move_trails =
            std::mem::take(&mut self.game.chronicle.unit_move_trails);
        let trails = game.chronicle.unit_move_trails_mut();
        trails.extend(preview.paths.drain(..).map(|(_, path)| path));
        trails.trim();
        self.game = game;
        self.ais = seats;
        self.simultaneous_census = preview.census.clone();
        let mut cut = 0;
        let thoughts = preview.said.drain(..).flat_map(|(_, thoughts, more)| {
            cut += more;
            thoughts
        });
        let thoughts: Vec<_> = thoughts.collect();
        self.journal.join(&preview.journal, thoughts, cut);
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

    /// A turn has just opened. Mark it if it is one to keep.
    pub(super) fn trail_turn_opened(&mut self) {
        if !self.keeps_trail() {
            return;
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
        let mark = Mark {
            turn: self.game.turn,
            game: self.game.clone(),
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
        self.trail.preview = None;
        let turn = self.game.turn;
        self.trail.marks.retain(|mark| mark.turn <= turn);
        self.trail.eras.retain(|(first, _)| *first <= turn);
    }

    /// The game goes on past its result, as it would not have by itself.
    pub(super) fn trail_played_on(&mut self) {
        self.trail.preview = None;
        self.trail.results.push(self.game.turn);
    }

    /// Put a mark on the table: its world, and its agents in their seats.
    fn trail_take(&mut self, at: usize) {
        self.trail.preview = None;
        let mark = &self.trail.marks[at];
        self.game = mark.game.clone();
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
        if let Some(at) = nearest.filter(|at| back || self.trail.marks[*at].turn > turn) {
            self.trail_take(at);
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
