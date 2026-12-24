//! The game's last turn, in the clocks the standings publish.
//!
//! A game with a turn limit ends on it whatever anybody is doing: the limit
//! crowns the top score, or calls the game off where Score is not one of its
//! victories. Nothing is won on a later turn. A clock reads one road on its
//! own and knows nothing of that, so two things are settled here, after
//! every road has its clock (`AdvancedAi::victory_clocks`):
//!
//! * **No clock runs past the last turn.** A road read as finishing after
//!   the limit is held to the limit: the last turn is the soonest the seat
//!   can still finish it, and the nearest a clock can say to what was read.
//!   Against any end a game can have, a held clock is never further out
//!   than the one it was held from.
//! * **The Score clock belongs to the top score of the table.** The limit
//!   crowns the highest score among every living seat, met or not, so that
//!   is whose clock reads the limit. The forecaster's own rule gives a seat
//!   the clock only once it has met every rival, which a seat at a table of
//!   six seldom has before the middle of the game, and which a rival in a
//!   mirrored game of Civilization VI never has as far as the mirror can
//!   tell: there the seat the limit went on to crown held no Score clock on
//!   any turn.
//!
//! What both take off the recorded games is in
//! `tools/victory_clock_fit/clock_model.json` under `last_turn`, and in
//! `docs/eval/2026-12-23-victory-clock-live-games.md`.
//!
//! Display only: the planner keeps `AdvancedAi::victory_forecasts`, and a
//! world played on past its result has no limit left to hold a clock to.

use super::learned_clock::rivals;
use super::{finite_clock, VictoryEstimate, VictoryTarget};
use crate::game::Game;

/// Whether the turn limit, falling now, would crown this seat on the score
/// the table shows: its team's score is at least every living rival's,
/// whether the seat has met that rival or not. Seats level on score hold
/// the clock together (the limit itself would go on to the tiebreak chain),
/// and a seat with no score at all holds nothing.
fn tops_the_table(g: &Game, pid: usize) -> bool {
    let own = g.team_score_rank_key(pid).0;
    let best = rivals(g, pid)
        .iter()
        .map(|other| g.team_score_rank_key(*other).0)
        .max()
        .unwrap_or(0)
        .max(1);
    g.players[pid].alive && own >= best
}

/// Hold a seat's published clocks to the game's last turn: every road's to
/// the limit at the latest, and the Score road's to the limit exactly, for
/// the seat that tops the table and for nobody else.
pub(super) fn hold(g: &Game, pid: usize, clocks: &mut [VictoryEstimate]) {
    // The limit is the last turn a result is dated on: the count is taken on
    // the wrap past it, which is bookkeeping (`Game::reported_turn`).
    let Some(last) = finite_clock(g) else {
        return;
    };
    for clock in clocks {
        if clock.target == VictoryTarget::Score {
            let held = tops_the_table(g, pid).then_some(last);
            clock.finish_turn = held;
            clock.optimistic_finish_turn = held;
            if held.is_some() {
                clock.confidence = clock.confidence.max(0.3);
                clock.bottleneck = "score_standing".into();
            }
            continue;
        }
        for turn in [&mut clock.finish_turn, &mut clock.optimistic_finish_turn] {
            *turn = turn.map(|turn| turn.min(last));
        }
    }
}

#[cfg(test)]
mod tests;
