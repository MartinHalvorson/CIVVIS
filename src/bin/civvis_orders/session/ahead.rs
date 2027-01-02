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
//! A build with one turn to go is taken for finished ([`foresee`]), and so is a
//! technology that the turn's science completes ([`foresee_research`]). A civic is not:
//! the plan leaves it alone, and in a late turn what it brings is chosen once the plan is
//! made ([`Session::what_comes_next`]). What else was finished, offered or refused in
//! between needs no prediction: the early board still shows it under way, and the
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
    /// What the look before took for done, where no board has shown it yet.
    foreseen: Option<Foreseen>,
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
fn foresee(board: &mut LiveMirror, state: &mut StateSnapshot) -> Vec<(i64, String)> {
    let mut foreseen = Vec::new();
    // Stages of the space race: no other city of this seat can fly them again.
    let mut flown = Vec::new();
    for city in &mut state.cities {
        if !(0.0..=1.0).contains(&city.production_turns) {
            continue;
        }
        let Some(done) = city.producing.clone() else {
            continue;
        };
        let Some(&id) = board.cid_of.get(&city.id) else {
            continue;
        };
        let once = match board.game.cities[&id].queue.first() {
            Some(civvis::game::Item::Project { project }) => {
                !board.game.rules.projects[project].repeatable
            }
            _ => false,
        };
        if !board.game.foresee_finished_build(0, id) {
            continue;
        }
        if once {
            flown.push(done.clone());
        }
        // As the host tells of a city without a build.
        (city.producing, city.producing_hash) = (None, Some(0));
        city.production_progress = -1.0;
        city.production_cost = -1.0;
        city.production_turns = -1.0;
        let built = done.starts_with("BUILDING_");
        if built || done == "PROJECT_REPAIR_OUTER_DEFENSES" {
            if let Some(menu) = &mut city.buildable {
                menu.retain(|row| row.t != done);
            }
        }
        if built {
            city.buildings.push(done.clone());
        }
        foreseen.push((city.id, done));
    }
    for done in flown {
        for menu in state.cities.iter_mut().flat_map(|city| &mut city.buildable) {
            menu.retain(|row| row.t != done);
        }
        if let Some(projects) = &mut state.science_projects {
            projects.push(done);
        }
    }
    foreseen
}

/// The technology that this turn's science completes is known when the turn opens, and
/// the seat chooses the next one now. The control mod says whether it is done by then
/// (`finishing` in `CivvisSoloSeat.lua`), and drops the order where it is still under study
/// after all.
///
/// A board without that word is reckoned by its figures. Over 14 recorded games that was
/// right for 455 of 466 technologies and missed 78: most of those had what the one before
/// them left over, which the host adds a turn later.
fn foresee_research(board: &mut LiveMirror, state: &mut StateSnapshot) -> Option<String> {
    let studied = state.research.clone()?;
    let reckoned = || {
        let quote = state.research_quotes.iter().find(|row| row.t == studied)?;
        Some(quote.c? - quote.p? <= state.science?)
    };
    if !state.research_due.or_else(reckoned)? {
        return None;
    }
    let tech = civvis::name::Name::new(board.game.players[0].research.as_deref()?);
    if !board.game.foresee_finished_research(0, tech) {
        return None;
    }
    state.research = None;
    state.research_progress = 0.0;
    state.research_quotes.retain(|row| row.t != studied);
    state.boosted_techs.retain(|boosted| *boosted != studied);
    state.techs.push(studied.clone());
    Some(studied)
}

/// What the early look of `turn` took for done.
#[derive(Clone)]
pub(super) struct Foreseen {
    turn: u32,
    builds: Vec<Build>,
    learned: Option<String>,
    next: Vec<decision::learned::Next>,
}

/// A city whose `build` was taken for finished, and what its queue was last `asked` for.
#[derive(Clone)]
struct Build {
    city: i64,
    build: String,
    asked: Option<String>,
}

impl Session {
    /// Remember everything before an early look. Its board is the log's last row.
    pub(in super::super) fn set_aside(&mut self) -> Result<(), String> {
        let log = mirror::mark_embedded_events().ok_or("no board to plan ahead from")?;
        self.before = Some(Box::new(Before {
            ai: self.ai.clone(),
            memory: self.memory.clone(),
            host: self.host.clone(),
            pending: self.pending.clone(),
            board: None,
            foreseen: self.foreseen.take(),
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
        self.foreseen = before.foreseen;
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

    /// Take what the turn finishes for done ([`foresee`], [`foresee_research`]), and keep
    /// what those queues were asked for before the early look chooses anew.
    pub(super) fn foresee(&mut self, board: &mut LiveMirror, state: &mut StateSnapshot) {
        let done = foresee(board, state);
        let asked = |(city, build)| Build {
            asked: self.memory.ours.get(&city).cloned(),
            city,
            build,
        };
        self.foreseen = Some(Foreseen {
            turn: state.turn,
            builds: done.into_iter().map(asked).collect(),
            learned: foresee_research(board, state),
            next: Vec::new(),
        });
    }

    /// What the seat does next if a civic or a technology is done when the turn that was
    /// planned ahead opens ([`decision::learned::next`]). The control mod sends these
    /// orders only if it is.
    pub(super) fn what_comes_next(
        &mut self,
        board: &mut LiveMirror,
        planned: civvis::game::Game,
        told: (&Snapshot, &StateSnapshot),
        rows: &[Order],
    ) -> Vec<Order> {
        let Some(foreseen) = &mut self.foreseen else {
            return Vec::new();
        };
        let (ai, arm, memory) = (&self.ai, self.options.arm(), &self.memory);
        let (next, then) = decision::learned::next(board, planned, ai, told, arm, memory, rows);
        foreseen.next = next;
        then
    }

    /// The first board after the early look: where a build taken for finished is still
    /// under way, the control mod sent no order. Forget that one was given, or the city
    /// would be taken off a build with a turn to go and the host blamed for a refusal.
    /// The same goes for a technology that is still under study. What was chosen for the
    /// case that one or a civic is done was sent if it is ([`Session::what_comes_next`]).
    ///
    /// That board can be the early one of the next turn, so an early look that is taken
    /// back leaves this to the one that follows it.
    pub(super) fn forget_unsent_orders(&mut self, state: &StateSnapshot) {
        let foreseen = match &self.before {
            Some(before) => before.foreseen.clone(),
            None => self.foreseen.take(),
        };
        let Some(foreseen) = foreseen else {
            return;
        };
        let mut unsent = |kind: &str, subject: Option<i64>| {
            for frame in &mut self.pending {
                if frame.turn == foreseen.turn {
                    (frame.orders).retain(|order| order.kind != kind || order.subject != subject);
                }
            }
        };
        if foreseen.learned.is_some() && foreseen.learned == state.research {
            unsent("research", None);
        }
        for Build { city, build, asked } in foreseen.builds {
            let goes_on = (state.cities.iter())
                .any(|now| now.id == city && now.producing.as_ref() == Some(&build));
            if !goes_on {
                continue;
            }
            match asked {
                Some(asked) => self.memory.ours.insert(city, asked),
                None => self.memory.ours.remove(&city),
            };
            unsent("produce", Some(city));
        }
        let mut frames = self.pending.iter_mut();
        let frame = frames.find(|frame| (frame.turn, frame.frame) == (foreseen.turn, 0));
        let Some(frame) = frame else {
            return;
        };
        for next in foreseen.next {
            let now = [&state.research, &state.civic][usize::from(next.civic)];
            if now.as_ref() != Some(&next.under_way) {
                frame.orders.extend(next.orders);
            }
        }
    }

    /// Whether a turn is planned that has not opened yet.
    pub(in super::super) fn is_ahead(&self) -> bool {
        self.before.is_some()
    }
}

#[cfg(test)]
#[path = "ahead/tests.rs"]
mod tests;
