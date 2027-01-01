//! What the agents were thinking, for observers only.
//!
//! The spectator can already see what a civilization *did* — the event log
//! reports the outcome and the war log keeps the account. Neither says why.
//! An agent that razes a city, drops a policy card, or refuses an alliance is
//! working from numbers it compared a moment earlier, and until now those
//! numbers existed only inside one stack frame.
//!
//! A [`Journal`] is the sink the agents write those comparisons into. Nothing
//! here is read back by the simulation: a journal that records nothing plays
//! exactly the same game as one that records everything, which is what makes
//! it safe to leave the recording off everywhere except the seats a person is
//! actually watching.
//!
//! Three properties do the work:
//!
//! - **Off is free.** A journal with no sink is one `Option` test, and the
//!   [`think!`](crate::think) macro puts the `format!` calls *inside* that test, so a
//!   headless tournament never builds a string it will not keep.
//! - **A clone records nothing.** Cloning an agent is how a rollout is made
//!   (`StrategicAi` clones its inner agent to play out a hypothetical), and a
//!   hypothetical agent's thoughts are not what the observer is watching.
//!   `Journal`'s `Clone` therefore returns a silent journal rather than a
//!   second handle on the same sink. Sharing a sink on purpose — the agent
//!   with its own `BasicAi` layer, or a whole table of seats — goes through
//!   [`Journal::handle`], which says so at the call site.
//! - **The ring is bounded twice.** A cap on the whole log keeps a long game's
//!   memory flat, and a separate per-turn budget stops one pathological turn
//!   from evicting every other civilization's reasoning out of the window the
//!   observer is reading.
//! - **A civilization says a thing once a turn.** An agent asks the same
//!   question for every unit it moves, and used to write the same answer down
//!   each time: from turn 120 of a site game 4 notes in 5 were repeats, and
//!   the ring reached back 9 turns (2026-12-24).
//!
//! Measured 2026-07-27, interleaved best-of-three on a box at load 30 (single
//! measurements on this machine swing by half, so anything not interleaved is
//! measuring the load):
//!
//! - **Off it is free.** Ten full soak games, `origin/main` against this:
//!   198.6s and 198.4s of simulation, and byte-identical results — the same
//!   winner, turn, army, wars and plan census on every seed. Nothing here
//!   reaches the simulation, and that is what proves it.
//! - **On it is nearly free too.** A five-player watched table recording every
//!   level ran 1,500 turns in 2.909s against 2.906s silent: +0.1%, which is
//!   noise. The record is a few hundred bytes a decision and a bounded push.
//!
//! What a game actually produces, over 204 turns of a six-player world: a
//! median of 27 thoughts a turn and a worst turn of 70, about 270 bytes each.
//! That is the few kilobytes per turn the `/state` delta was designed around.

use std::collections::VecDeque;
use std::hash::BuildHasher;
use std::sync::{Arc, Mutex};

use crate::fast_map::FastSet;
use crate::Pos;

/// How deep in the decision hierarchy a thought sits. The observer filters on
/// this: a viewer who wants to follow the shape of a game reads `Strategy`
/// alone, and one auditing a specific move reads everything.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Empire-level intent: the grand strategy, the victory lane, who the
    /// campaign is against, what is threatening home. A handful per turn.
    Strategy = 0,
    /// A committed choice — a tech started, a card slotted, a city's
    /// production set, a war declared, a settle site claimed.
    Decision = 1,
    /// The working underneath a choice: candidates that were scored and
    /// rejected, individual unit steps, per-tile comparisons.
    Detail = 2,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Strategy => "strategy",
            Level::Decision => "decision",
            Level::Detail => "detail",
        }
    }
}

/// Which part of the agent was thinking. These are the passes
/// `AdvancedAi::take_turn` runs, grouped the way an observer would ask about
/// them rather than the way the code is laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Topic {
    /// Grand strategy, victory lane, campaign target, threat assessment.
    Strategy,
    /// Technologies and civics.
    Research,
    /// Government form and governors.
    Government,
    /// Policy cards.
    Policies,
    /// City production: units, buildings, districts, projects, wonders.
    Cities,
    /// Settling, settler and builder movement, tile improvements.
    Expansion,
    /// War and peace, force groups, attacks, unit posture, promotions.
    Military,
    /// Deals, alliances, envoys, congress votes, espionage.
    Diplomacy,
    /// Gold: purchases, trade routes, patronage.
    Economy,
    /// Religion: pantheons, beliefs, missionaries, faith spending.
    Faith,
}

impl Topic {
    pub fn as_str(self) -> &'static str {
        match self {
            Topic::Strategy => "strategy",
            Topic::Research => "research",
            Topic::Government => "government",
            Topic::Policies => "policies",
            Topic::Cities => "cities",
            Topic::Expansion => "expansion",
            Topic::Military => "military",
            Topic::Diplomacy => "diplomacy",
            Topic::Economy => "economy",
            Topic::Faith => "faith",
        }
    }

    /// The label the observer's topic filter shows. Kept beside `as_str` so
    /// the wire name and the human name cannot drift apart.
    pub fn label(self) -> &'static str {
        match self {
            Topic::Strategy => "Grand strategy",
            Topic::Research => "Research & civics",
            Topic::Government => "Government",
            Topic::Policies => "Policy cards",
            Topic::Cities => "City production",
            Topic::Expansion => "Expansion & land",
            Topic::Military => "War & units",
            Topic::Diplomacy => "Diplomacy",
            Topic::Economy => "Gold & trade",
            Topic::Faith => "Religion",
        }
    }

    /// Every topic, in the order the filter lists them.
    pub const ALL: [Topic; 10] = [
        Topic::Strategy,
        Topic::Research,
        Topic::Government,
        Topic::Policies,
        Topic::Cities,
        Topic::Expansion,
        Topic::Military,
        Topic::Diplomacy,
        Topic::Economy,
        Topic::Faith,
    ];
}

/// A rule key as prose.
///
/// Everything the engine names itself by is a snake_case key — `code_of_laws`,
/// `divine_spark`, `battering_ram` — and a sentence built out of those reads
/// like a config file. The log is the one place in CIVVIS a person reads these
/// keys in running text, so they lose their underscores on the way in. The
/// case is left alone: these appear mid-sentence, and a Title Cased noun in
/// the middle of a lower-case clause is worse than the underscore was.
pub fn plain(key: &str) -> String {
    key.replace('_', " ")
}

/// One thing an agent decided, and the reason it gave.
#[derive(Clone, Debug, PartialEq)]
pub struct Thought {
    /// Monotonic within a game. The observer polls with the last id it holds
    /// and is sent only what came after it.
    pub id: u64,
    pub turn: u32,
    pub player: usize,
    pub topic: Topic,
    pub level: Level,
    /// What was decided, in one line.
    pub headline: String,
    /// Why — the numbers that were compared, the runner-up, the constraint
    /// that bound. Empty when the headline is the whole of it.
    pub detail: String,
    /// Where on the map this happened, when it happened somewhere.
    pub focus: Option<Pos>,
}

/// How many thoughts a game keeps. At the observed rate of a few hundred a
/// turn this is roughly the last twenty turns, which is what "watch the AI
/// think, turn by turn" needs; older reasoning is reported as dropped rather
/// than silently forgotten.
const RING_CAPACITY: usize = 6000;

/// How many thoughts one civilization may record in one of its turns. A turn
/// that somehow produced thousands would otherwise push every other
/// civilization's reasoning out of the window before anyone could read it.
const TURN_BUDGET: usize = 600;

struct Log {
    turn: u32,
    player: usize,
    next_id: u64,
    /// Thoughts evicted by the ring, so the observer can say its history is
    /// truncated instead of quietly showing a shorter game.
    dropped: u64,
    /// Civilization-turns cut short by the per-turn budget. Counted
    /// separately from `dropped`: this is one agent being unusually noisy, not
    /// the observer falling behind the whole game.
    truncated_turns: u64,
    spent_this_turn: usize,
    /// Whether this turn has already been counted against `truncated_turns`.
    truncated: bool,
    /// The hash of every thought of this turn. Only ever asked whether it
    /// holds one: its order is nobody's to read.
    said: FastSet<u64>,
    ceiling: Level,
    thoughts: VecDeque<Thought>,
}

impl Log {
    /// The budget gate. Refusing is what stops one civilization's turn from
    /// evicting every other civilization's reasoning, and the first refusal in
    /// a turn records that the turn is not the whole story.
    fn within_budget(&mut self) -> bool {
        if self.spent_this_turn < TURN_BUDGET {
            return true;
        }
        if !self.truncated {
            self.truncated = true;
            self.truncated_turns += 1;
        }
        false
    }
}

impl Log {
    /// Put a thought at the end of the ring, under the next id.
    fn keep(&mut self, thought: Thought) {
        self.thoughts.push_back(Thought {
            id: self.next_id,
            ..thought
        });
        self.next_id += 1;
        while self.thoughts.len() > RING_CAPACITY {
            self.thoughts.pop_front();
            self.dropped += 1;
        }
    }

    /// An empty log at the same point of the same turn, but for what has been
    /// said in it.
    fn clock(&self) -> Log {
        Log {
            turn: self.turn,
            player: self.player,
            spent_this_turn: self.spent_this_turn,
            truncated: self.truncated,
            ceiling: self.ceiling,
            ..Log::default()
        }
    }
}

impl Default for Log {
    fn default() -> Log {
        Log {
            turn: 0,
            player: 0,
            next_id: 1,
            dropped: 0,
            truncated_turns: 0,
            spent_this_turn: 0,
            truncated: false,
            said: FastSet::default(),
            ceiling: Level::Detail,
            thoughts: VecDeque::new(),
        }
    }
}

/// A handle on one game's reasoning log. Default is off.
///
/// See the module documentation for why `Clone` deliberately does not clone
/// the sink.
#[derive(Default)]
pub struct Journal(Option<Arc<Mutex<Log>>>);

impl Clone for Journal {
    /// A cloned agent is a hypothetical agent. Rollouts clone an agent and
    /// play it forward over a cloned game; those thoughts belong to a future
    /// that will not happen, and mixing them into the observer's log would
    /// report a plan the world never carried out. So a clone is silent, and
    /// deliberate sharing is spelled [`Journal::handle`].
    fn clone(&self) -> Journal {
        Journal(None)
    }
}

impl Journal {
    // Only the in-game decision worker runs without any way to attach
    // a spectator. Its input has no --explain option. Make that visible
    // to the optimizer at each think! call, before it emits the formatting.
    // Native workers and the browser simulator can both have spectators.
    const OBSERVERS: bool = !cfg!(all(target_arch = "wasm32", feature = "embedded-orders"));

    /// A live journal, recording everything up to `Level::Detail`.
    /// The embedded Wasm worker always returns a silent journal.
    pub fn recording() -> Journal {
        if !Self::OBSERVERS {
            return Journal::default();
        }
        Journal(Some(Arc::new(Mutex::new(Log::default()))))
    }

    /// A second handle on the *same* log. This is how one game's seats — and
    /// the layers inside one agent — share a single ordered record.
    pub fn handle(&self) -> Journal {
        Journal(self.0.clone())
    }

    /// Whether anything is listening.
    #[inline]
    pub fn is_recording(&self) -> bool {
        Self::OBSERVERS && self.0.is_some()
    }

    /// Whether a thought at this level would be kept. The [`think!`](crate::think) macro
    /// tests this before formatting anything, so this is also where the
    /// per-turn budget is spent: a refusal here is what marks the acting
    /// civilization's turn as truncated.
    #[inline]
    pub fn wants(&self, level: Level) -> bool {
        if !Self::OBSERVERS {
            return false;
        }
        let Some(log) = &self.0 else { return false };
        let Ok(mut log) = log.lock() else {
            return false;
        };
        level <= log.ceiling && log.within_budget()
    }

    /// [`Self::wants`] for a thought that comes back many times a turn: false once `about`,
    /// which has to settle every word of it, was asked about this turn. [`Self::note`] would
    /// drop the repeat too, but only after it has been written out.
    pub fn wants_first(&self, level: Level, about: impl std::hash::Hash) -> bool {
        if !self.wants(level) {
            return false;
        }
        let Some(log) = &self.0 else { return false };
        let Ok(mut log) = log.lock() else {
            return false;
        };
        let hash = log.said.hasher().hash_one(about);
        log.said.insert(hash)
    }

    /// Stop recording below this depth. The observer normally filters client
    /// side — it wants the whole record and its own controls — but an
    /// operator running a very long unattended exhibition can raise the floor
    /// here and keep the ring covering more turns.
    pub fn set_ceiling(&self, ceiling: Level) {
        if let Some(log) = &self.0 {
            if let Ok(mut log) = log.lock() {
                log.ceiling = ceiling;
            }
        }
    }

    /// Stamp the context every following thought is recorded under, and start
    /// this civilization's turn budget again. Called once at the top of an
    /// agent's turn; the agents themselves never repeat the turn number or
    /// their own id at a call site.
    #[inline]
    pub fn begin_turn(&self, turn: u32, player: usize) {
        if let Some(log) = &self.0 {
            if let Ok(mut log) = log.lock() {
                log.turn = turn;
                log.player = player;
                log.spent_this_turn = 0;
                log.truncated = false;
                log.said.clear();
            }
        }
    }

    /// Record a thought, once a turn however often the civilization comes back
    /// to it. Prefer the [`think!`](crate::think) macro, which keeps the
    /// formatting out of a game that is not being watched.
    pub fn note(
        &self,
        topic: Topic,
        level: Level,
        headline: String,
        detail: String,
        focus: Option<Pos>,
    ) {
        let Some(log) = &self.0 else { return };
        let Ok(mut log) = log.lock() else { return };
        if level > log.ceiling || !log.within_budget() {
            return;
        }
        let words = (&headline, &detail, topic.as_str(), level.as_str(), focus);
        let hash = log.said.hasher().hash_one(words);
        if !log.said.insert(hash) {
            return;
        }
        log.spent_this_turn += 1;
        let thought = Thought {
            id: 0,
            turn: log.turn,
            player: log.player,
            topic,
            level,
            headline,
            detail,
            focus,
        };
        log.keep(thought);
    }

    /// Everything recorded after `cursor`, the cursor to ask with next time,
    /// and how much has been lost off each end of the ring.
    ///
    /// A cursor from a previous game — the exhibition starts a new world with
    /// a fresh log — is ahead of `next_id`, and is answered with the whole
    /// window rather than with nothing.
    pub fn since(&self, cursor: u64) -> Delta {
        let mut thoughts = Vec::new();
        let delta = self.each_since(cursor, |thought| thoughts.push(thought.clone()));
        Delta { thoughts, ..delta }
    }

    /// [`Journal::since`] for a caller that only reads the thoughts: each is
    /// shown to `read` in order, and the answer carries none of them.
    pub fn each_since(&self, cursor: u64, read: impl FnMut(&Thought)) -> Delta {
        let Some(log) = &self.0 else {
            return Delta::default();
        };
        let Ok(log) = log.lock() else {
            return Delta::default();
        };
        let stale = cursor >= log.next_id;
        // Ids only grow, so the new thoughts are the end of the ring.
        let held = if stale {
            0
        } else {
            log.thoughts.partition_point(|thought| thought.id <= cursor)
        };
        log.thoughts.range(held..).for_each(read);
        Delta {
            cursor: log.next_id.saturating_sub(1),
            reset: stale,
            dropped: log.dropped,
            truncated_turns: log.truncated_turns,
            thoughts: Vec::new(),
        }
    }

    /// Let go of every thought from `turn` on: the game has been taken back
    /// to where that turn opens, and what was thought after is yet to come.
    /// Ids go on from where they were, so a reader's cursor stays good.
    pub fn forget_from(&self, turn: u32) {
        let Some(log) = &self.0 else { return };
        let Ok(mut log) = log.lock() else { return };
        let kept = log.thoughts.partition_point(|thought| thought.turn < turn);
        log.thoughts.truncate(kept);
    }

    /// A log of its own that goes on as this one would, for agents who play
    /// ahead of the game on the table. What is thought there is no part of
    /// this record until the game gets that far ([`Journal::join`]). Silent
    /// when this one is.
    pub fn branch(&self) -> Journal {
        let Some(log) = &self.0 else {
            return Journal::default();
        };
        let Ok(log) = log.lock() else {
            return Journal::default();
        };
        Journal(Some(Arc::new(Mutex::new(Log {
            said: log.said.clone(),
            ..log.clock()
        }))))
    }

    /// Everything held, taken out of the log: the thoughts in order, and how
    /// many turns were cut short since this was last asked.
    pub fn take(&self) -> (Vec<Thought>, u64) {
        let Some(log) = &self.0 else {
            return Default::default();
        };
        let Ok(mut log) = log.lock() else {
            return Default::default();
        };
        let cut = std::mem::take(&mut log.truncated_turns);
        (log.thoughts.drain(..).collect(), cut)
    }

    /// The game has got to where `ahead` ([`Journal::branch`]) had: what was
    /// thought on the way ([`Journal::take`]) is said here, under the next ids
    /// of this record, and it goes on from where that one stands.
    pub fn join(&self, ahead: &Journal, thoughts: impl IntoIterator<Item = Thought>, cut: u64) {
        let (Some(log), Some(ahead)) = (&self.0, &ahead.0) else {
            return;
        };
        let (Ok(mut log), Ok(ahead)) = (log.lock(), ahead.lock()) else {
            return;
        };
        for thought in thoughts {
            log.keep(thought);
        }
        let said = ahead.said.clone();
        *log = Log {
            next_id: log.next_id,
            dropped: log.dropped,
            truncated_turns: log.truncated_turns + cut,
            thoughts: std::mem::take(&mut log.thoughts),
            said,
            ..ahead.clock()
        };
    }

    /// How many thoughts the log is currently holding.
    pub fn len(&self) -> usize {
        match &self.0 {
            None => 0,
            Some(log) => log.lock().map(|log| log.thoughts.len()).unwrap_or(0),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// One answer to "what has been thought since I last asked".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Delta {
    /// The id to ask with next time.
    pub cursor: u64,
    /// The reader's cursor named a log this is not — a new world. Everything
    /// it holds should be discarded before these thoughts are added.
    pub reset: bool,
    pub dropped: u64,
    pub truncated_turns: u64,
    pub thoughts: Vec<Thought>,
}

/// Record one thought, formatting nothing when nobody is watching.
///
/// ```ignore
/// think!(journal, Research, Decision, "Researching {tech}");
/// think!(journal, Policies, Decision, "Slotted {card}";
///        "worth {value:.0} against {runner_up} at {second:.0}");
/// think!(journal, Military, Detail, "{unit} attacks {city}";
///        "{odds:.0}% to win"; pos);
/// ```
///
/// The three sections are headline, reason, and where on the map it happened,
/// separated by `;`. Only the headline is required.
#[macro_export]
macro_rules! think {
    ($journal:expr, $topic:ident, $level:ident, $head:literal $(, $ha:expr)* $(,)?) => {
        if $journal.wants($crate::reasoning::Level::$level) {
            $journal.note(
                $crate::reasoning::Topic::$topic,
                $crate::reasoning::Level::$level,
                format!($head $(, $ha)*),
                String::new(),
                None,
            );
        }
    };
    ($journal:expr, $topic:ident, $level:ident,
     $head:literal $(, $ha:expr)* ; $why:literal $(, $wa:expr)* $(,)?) => {
        if $journal.wants($crate::reasoning::Level::$level) {
            $journal.note(
                $crate::reasoning::Topic::$topic,
                $crate::reasoning::Level::$level,
                format!($head $(, $ha)*),
                format!($why $(, $wa)*),
                None,
            );
        }
    };
    ($journal:expr, $topic:ident, $level:ident,
     $head:literal $(, $ha:expr)* ; $why:literal $(, $wa:expr)* ; $focus:expr $(,)?) => {
        if $journal.wants($crate::reasoning::Level::$level) {
            $journal.note(
                $crate::reasoning::Topic::$topic,
                $crate::reasoning::Level::$level,
                format!($head $(, $ha)*),
                format!($why $(, $wa)*),
                Some($focus),
            );
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thought_asked_about_first_is_kept_once_a_turn() {
        let journal = Journal::recording();
        let mut kept = Vec::new();
        for turn in 1..=2 {
            journal.begin_turn(turn, 0);
            for (city, name) in [(1, "Rome"), (2, "Ostia"), (1, "Rome"), (3, "Rome")] {
                if journal.wants_first(Level::Detail, ("needs", city)) {
                    think!(journal, Faith, Detail, "{} needs nothing", name);
                }
            }
            kept.push(journal.since(0).thoughts.len());
        }
        assert_eq!(kept, [2, 4]);
        assert!(!Journal::default().wants_first(Level::Strategy, 1));
        journal.set_ceiling(Level::Decision);
        assert!(!journal.wants_first(Level::Detail, ("needs", 9)));
    }

    #[test]
    fn a_journal_that_is_off_keeps_nothing() {
        let journal = Journal::default();
        assert!(!journal.is_recording());
        assert!(!journal.wants(Level::Strategy));
        think!(journal, Strategy, Strategy, "never recorded");
        assert!(journal.is_empty());
        assert_eq!(journal.since(0), Delta::default());
    }

    #[test]
    fn a_cloned_agents_journal_is_silent_so_rollouts_do_not_pollute_the_log() {
        let journal = Journal::recording();
        journal.begin_turn(4, 1);
        think!(journal, Strategy, Strategy, "the world");
        let rollout = journal.clone();
        rollout.begin_turn(4, 1);
        think!(rollout, Strategy, Strategy, "a future that will not happen");
        assert!(!rollout.is_recording());
        assert_eq!(journal.len(), 1);
        assert_eq!(journal.since(0).thoughts[0].headline, "the world");
    }

    #[test]
    fn what_was_thought_ahead_joins_the_record_as_if_thought_here() {
        let (journal, plain) = (Journal::recording(), Journal::recording());
        let opening = |journal: &Journal| {
            journal.begin_turn(1, 0);
            think!(journal, Cities, Detail, "a granary");
        };
        // The rest of that seat's turn, and another's that is cut short.
        let rest = |journal: &Journal| {
            think!(journal, Cities, Detail, "a granary");
            think!(journal, Cities, Detail, "a monument");
            journal.begin_turn(1, 1);
            for order in 0..=TURN_BUDGET {
                think!(journal, Military, Detail, "order {order}");
            }
        };
        let after = |journal: &Journal| {
            think!(journal, Military, Detail, "one more for that seat");
            journal.begin_turn(2, 0);
            think!(journal, Cities, Detail, "a granary");
        };
        opening(&journal);
        opening(&plain);
        let ahead = journal.branch();
        assert!(ahead.is_empty());
        rest(&ahead);
        rest(&plain);
        assert_eq!(journal.len(), 1, "it is not here before the game is");
        let (thoughts, cut) = ahead.take();
        assert!(ahead.is_empty());
        journal.join(&ahead, thoughts, cut);
        assert_eq!(journal.since(0), plain.since(0));
        after(&journal);
        after(&plain);
        assert_eq!(journal.since(0), plain.since(0));
        assert!(ahead.is_empty(), "nobody writes there for this one");
        // A silent journal has nothing to branch.
        assert!(!Journal::default().branch().is_recording());
    }

    #[test]
    fn a_handle_shares_the_one_ordered_record() {
        let journal = Journal::recording();
        let layer = journal.handle();
        journal.begin_turn(7, 2);
        think!(journal, Strategy, Strategy, "outer");
        think!(layer, Cities, Decision, "inner");
        let delta = journal.since(0);
        assert_eq!(delta.thoughts.len(), 2);
        // The shared log is one clock: the layer's thought is stamped with the
        // turn and player the outer agent opened, not with a context of its
        // own.
        assert!(delta.thoughts.iter().all(|t| t.turn == 7 && t.player == 2));
        assert_eq!(delta.thoughts[1].topic, Topic::Cities);
    }

    #[test]
    fn a_cursor_is_answered_with_only_what_came_after_it() {
        let journal = Journal::recording();
        journal.begin_turn(1, 0);
        think!(journal, Research, Decision, "first");
        let first = journal.since(0);
        assert_eq!(first.thoughts.len(), 1);
        assert!(!first.reset);
        think!(journal, Research, Decision, "second");
        let second = journal.since(first.cursor);
        assert_eq!(second.thoughts.len(), 1);
        assert_eq!(second.thoughts[0].headline, "second");
        // Asking again with nothing new is an empty answer, not a repeat.
        assert!(journal.since(second.cursor).thoughts.is_empty());
    }

    #[test]
    fn a_cursor_from_a_previous_world_is_answered_with_the_whole_window() {
        let journal = Journal::recording();
        journal.begin_turn(1, 0);
        think!(journal, Strategy, Strategy, "a new world's first thought");
        let delta = journal.since(9_000);
        assert!(delta.reset);
        assert_eq!(delta.thoughts.len(), 1);
    }

    #[test]
    fn the_ring_is_bounded_and_says_what_it_dropped() {
        let journal = Journal::recording();
        for turn in 0..(RING_CAPACITY / TURN_BUDGET + 2) {
            journal.begin_turn(turn as u32, 0);
            for thought in 0..TURN_BUDGET {
                think!(journal, Cities, Detail, "thought {thought}");
            }
        }
        assert_eq!(journal.len(), RING_CAPACITY);
        assert!(journal.since(0).dropped > 0);
    }

    #[test]
    fn one_turn_cannot_spend_the_whole_ring() {
        let journal = Journal::recording();
        journal.begin_turn(1, 0);
        for order in 0..(TURN_BUDGET * 3) {
            think!(
                journal,
                Military,
                Detail,
                "order {order} of a very busy turn"
            );
        }
        assert_eq!(journal.len(), TURN_BUDGET);
        assert_eq!(journal.since(0).truncated_turns, 1);
        // The next civilization to act is not starved by it.
        journal.begin_turn(1, 1);
        think!(journal, Strategy, Strategy, "the next seat still thinks");
        assert_eq!(journal.len(), TURN_BUDGET + 1);
    }

    #[test]
    fn a_civilization_says_a_thing_once_a_turn() {
        let journal = Journal::recording();
        journal.begin_turn(1, 0);
        for _ in 0..(TURN_BUDGET * 3) {
            think!(journal, Faith, Detail, "Ostia needs no foreign spread"; "it already follows us");
        }
        assert_eq!(journal.len(), 1);
        assert_eq!(
            journal.since(0).truncated_turns,
            0,
            "repeats spend no budget"
        );
        // Another reason, another place and another depth are other thoughts.
        think!(journal, Faith, Detail, "Ostia needs no foreign spread"; "it is ours");
        think!(journal, Faith, Detail, "Ostia needs no foreign spread"; "it is ours"; (1, 2));
        think!(journal, Faith, Decision, "Ostia needs no foreign spread"; "it is ours");
        assert_eq!(journal.len(), 4);
        // The next civilization says it for itself, and the first one again a turn later.
        for (turn, player) in [(1, 1), (2, 0)] {
            journal.begin_turn(turn, player);
            think!(journal, Faith, Detail, "Ostia needs no foreign spread"; "it already follows us");
        }
        assert_eq!(journal.len(), 6);
    }

    #[test]
    fn the_ceiling_refuses_detail_without_touching_the_levels_above_it() {
        let journal = Journal::recording();
        journal.set_ceiling(Level::Decision);
        journal.begin_turn(1, 0);
        think!(journal, Military, Detail, "a unit step");
        think!(journal, Military, Decision, "a war declaration");
        let delta = journal.since(0);
        assert_eq!(delta.thoughts.len(), 1);
        assert_eq!(delta.thoughts[0].level, Level::Decision);
    }

    #[test]
    fn a_thought_carries_its_reason_and_where_it_happened() {
        let journal = Journal::recording();
        journal.begin_turn(12, 3);
        let site = (4, -2);
        think!(journal, Expansion, Decision, "Settling {:?}", site;
               "worth {:.1}, best of {} sites", 18.5, 6; site);
        let thought = &journal.since(0).thoughts[0];
        assert_eq!(thought.headline, "Settling (4, -2)");
        assert_eq!(thought.detail, "worth 18.5, best of 6 sites");
        assert_eq!(thought.focus, Some((4, -2)));
        assert_eq!(thought.turn, 12);
        assert_eq!(thought.player, 3);
    }

    #[test]
    fn every_topic_and_level_has_a_distinct_wire_name() {
        let mut names: Vec<&str> = Topic::ALL.iter().map(|t| t.as_str()).collect();
        names.sort_unstable();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count);
        assert!(Topic::ALL.iter().all(|t| !t.label().is_empty()));
        assert!(Level::Strategy < Level::Decision && Level::Decision < Level::Detail);
    }
}
