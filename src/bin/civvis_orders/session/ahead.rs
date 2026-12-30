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
//! A build with one turn to go is taken for finished ([`foresee`]). What was
//! learned, offered or refused in between needs no prediction: the early board
//! still shows it under way, the plan leaves it alone, and the control mod asks
//! for a later look at the true board.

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

/// What the host counts one more turn on is done when the turn opens. The cities that
/// finish it stand idle on the board and in `state` alike, and choose their next build
/// now, before any unit moves, as on a turn's first look.
///
/// Over 14 recorded games the count was right for 1,982 of 2,020 builds. The control mod
/// drops the order for a city that is still at work (`CivvisSolo.foresaw`).
///
/// Returns those cities.
pub(super) fn foresee(board: &mut LiveMirror, state: &mut StateSnapshot) -> Vec<(i64, String)> {
    let mut foreseen = Vec::new();
    for city in &mut state.cities {
        let Some(done) = (city.producing.clone())
            .filter(|_| (0.0..=1.0).contains(&city.production_turns))
        else {
            continue;
        };
        let stands = (board.cid_of.get(&city.id))
            .is_some_and(|&id| board.game.foresee_finished_build(0, id));
        if !stands {
            continue;
        }
        // As the host tells of a city without a build.
        (city.producing, city.producing_hash) = (None, Some(0));
        city.production_progress = -1.0;
        city.production_cost = -1.0;
        city.production_turns = -1.0;
        if done.starts_with("BUILDING_") {
            if let Some(menu) = &mut city.buildable {
                menu.retain(|row| row.t != done);
            }
            city.buildings.push(done.clone());
        }
        foreseen.push((city.id, done));
    }
    foreseen
}

/// A city whose `build` was taken for finished, and what its queue was last `asked` for.
pub(super) struct Foreseen {
    city: i64,
    build: String,
    asked: Option<String>,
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
        self.foreseen.clear();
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

    /// Keep what the queues of the cities in `done` were asked for before the early look
    /// chooses anew.
    pub(super) fn note_foreseen(&mut self, done: Vec<(i64, String)>) {
        let asked = |(city, build)| Foreseen {
            asked: self.memory.ours.get(&city).cloned(),
            city,
            build,
        };
        self.foreseen = done.into_iter().map(asked).collect();
    }

    /// The first board after the early look: where a build taken for finished is still
    /// under way, the control mod sent no order. Forget that one was given, or the city
    /// would be taken off a build with a turn to go and the host blamed for a refusal.
    pub(super) fn forget_unsent_builds(&mut self, state: &StateSnapshot) {
        for Foreseen { city, build, asked } in std::mem::take(&mut self.foreseen) {
            let goes_on = (state.cities.iter())
                .any(|now| now.id == city && now.producing.as_ref() == Some(&build));
            if !goes_on {
                continue;
            }
            match asked {
                Some(asked) => self.memory.ours.insert(city, asked),
                None => self.memory.ours.remove(&city),
            };
            for frame in &mut self.pending {
                if frame.turn == state.turn {
                    (frame.orders)
                        .retain(|order| order.kind != "produce" || order.subject != Some(city));
                }
            }
        }
    }

    /// Whether a turn is planned that has not opened yet.
    pub(in super::super) fn is_ahead(&self) -> bool {
        self.before.is_some()
    }
}
