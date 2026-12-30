//! A rival plans its next turn while the person plays theirs.
//!
//! Nine rivals that think one after another keep a person waiting for most of
//! a round. Most of what a rival decides rests on nothing that happens in
//! between, so the Steam mod asks for its first look early: the board is read
//! during the person's turn and planned as if the rival's own had opened.
//!
//! When it does open, the control mod compares what the plan rests on. If that
//! stands, it carries the orders out at once and the next request goes on from
//! them. If not, it asks with `undo`, and [`Session::take_back`] puts back all
//! that the early look has touched: the answer is the one a rival gives that
//! never planned ahead, to the byte.
//!
//! What was built, learned or offered in between needs no prediction. The
//! early board still shows it under way, the plan leaves it alone, and the
//! control mod asks for a later look at the true board.

use super::*;

/// The session as it was before the early look, with the log's end.
pub(super) struct Before {
    ai: AdvancedAi,
    memory: DecisionMemory,
    host: HostMemory,
    pending: Vec<PendingOrders>,
    /// Only read by the look that follows, so the early one hands it over.
    pub(super) board: Option<LiveMirror>,
    log: mirror::EmbeddedMark,
}

/// The early board as the rival's own turn will find it: rested units and the
/// turn's income.
pub(super) fn open_the_turn(state: &mut StateSnapshot) {
    for unit in &mut state.units {
        if let Some(full) = unit.max_moves {
            unit.moves = full;
        }
        unit.attacks_remaining = unit.attacks_remaining.map(|left| left.max(1));
        unit.fortify_turns += i32::from(unit.fortified);
    }
    let income = |held: i64, per_turn: Option<f64>| {
        let next = held as f64 + per_turn.filter(|rate| rate.is_finite()).unwrap_or(0.0);
        next.max(0.0) as i64
    };
    state.gold = income(state.gold, state.gold_per_turn);
    state.faith = income(state.faith, state.faith_per_turn);
}

impl Session {
    /// Remember everything before an early look. Its board goes into the log
    /// next, as one line and with nothing else.
    pub(in super::super) fn set_aside(&mut self) -> Result<(), String> {
        let log = mirror::mark_embedded_events().ok_or("no board to plan ahead from")?;
        self.before = Some(Box::new(Before {
            ai: self.ai.clone(),
            memory: self.memory.clone(),
            host: self.host.clone(),
            pending: self.pending.clone(),
            board: None,
            log,
        }));
        Ok(())
    }

    /// The turn opened differently. Forget the early look.
    pub(in super::super) fn take_back(&mut self) {
        let Some(before) = self.before.take() else {
            return;
        };
        let before = *before;
        self.ai = before.ai;
        self.memory = before.memory;
        self.host = before.host;
        self.pending = before.pending;
        self.board = before.board;
        mirror::rewind_embedded_events(before.log);
    }

    /// The early orders of `turn` were carried out. True if there were any. The
    /// next board of that turn is the first to show how it opened.
    pub(in super::super) fn went_ahead(&mut self, turn: u32) -> bool {
        let went = self.before.take().is_some();
        if went {
            self.planned = Some(turn);
        }
        went
    }

    /// Whether a turn is planned that has not opened yet.
    pub(in super::super) fn is_ahead(&self) -> bool {
        self.before.is_some()
    }
}
