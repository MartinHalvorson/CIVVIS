//! Simultaneous practice with a player's observation as the entire planning world.

use super::{
    checked_cycle_each, planning_stream, provisional::Slots, Ai, Bindings, Game, OrderReceipt,
    PlannedSeat, PlanningRole, SimultaneousCensus,
};
use std::num::NonZeroUsize;

mod research;

/// Plan each major's turn serially on what that civilization can see after
/// upkeep. A speculative scout move or a third Envoy may be beaten to the
/// tile or the city-state at commitment. Even a second look after such an
/// order must have no unseen terrain or units to reveal. The real board
/// still resolves every submitted order and records the sight it earns.
/// A major also gets a stable guess for every unrevealed Future prerequisite.
///
/// In a simulated CPL FFA, creations in a plan or during the preceding
/// virtual upkeep use provisional ids that depend on the seat and turn.
/// The host alone issues real ids. An unsupported board or an exhausted
/// allocation range aborts the cycle before any orders are committed.
///
/// This is opt-in. The normal simultaneous driver is unchanged. Minor
/// controllers still see the rolling board and submit unrestricted plans.
pub fn step_observed_cycle<A: Ai>(
    g: &mut Game,
    ais: &mut [A],
    census: &mut SimultaneousCensus,
) -> bool {
    observed_cycle(g, ais, census, None, None)
}

/// As [`step_observed_cycle`], but submit at most the first `limit`
/// orders of each major's plan. The controller plans once on its own
/// view. There is no replay on a fresh view or replacement of refused
/// orders. Minor seats and mandatory end-of-turn choices are unchanged.
///
/// The census counts only submitted orders. Its `unit_conflicts` remains
/// an advisory count for the full plan, including any withheld suffix.
pub fn step_observed_cycle_with_limit<A: Ai>(
    g: &mut Game,
    ais: &mut [A],
    census: &mut SimultaneousCensus,
    limit: NonZeroUsize,
) -> bool {
    observed_cycle(g, ais, census, Some(limit), None)
}

/// Run the same observed cycle and append a receipt for every submitted
/// major order, in planning order. `None` submits the whole plan. Receipts
/// exclude withheld orders, minor turns, EndTurn and mandatory resolutions.
/// A skipped submission remains distinct from a refused one.
///
/// These records reconcile the plans of different players after play.
/// Keep them private and out of controllers' observations.
pub fn step_observed_cycle_with_receipts<A: Ai>(
    g: &mut Game,
    ais: &mut [A],
    census: &mut SimultaneousCensus,
    limit: Option<NonZeroUsize>,
    receipts: &mut Vec<OrderReceipt>,
) -> bool {
    observed_cycle(g, ais, census, limit, Some(receipts))
}

fn observed_cycle<A: Ai>(
    g: &mut Game,
    ais: &mut [A],
    census: &mut SimultaneousCensus,
    limit: Option<NonZeroUsize>,
    receipts: Option<&mut Vec<OrderReceipt>>,
) -> bool {
    let Some(slots) = Slots::observed(g) else {
        census.aborted = true;
        return false;
    };
    checked_cycle_each(
        g,
        census,
        receipts,
        slots,
        |seat, rolling, seed, cycle_turn| {
            let ai = &mut ais[seat];
            let plan = if rolling.players[seat].is_major() {
                let saved_rng =
                    std::mem::replace(&mut rolling.rng, planning_stream(seed, cycle_turn, seat));
                rolling.set_planning_role(PlanningRole::Seat);
                let major = record_observed(rolling, seat, ai, slots);
                rolling.set_planning_role(PlanningRole::Rolling);
                rolling.rng = saved_rng;
                let mut major = major?;
                if let Some(cap) = limit {
                    major.actions.truncate(cap.get());
                }
                major
            } else {
                let mut world = rolling.clone();
                world.set_planning_role(PlanningRole::Seat);
                world.rng = planning_stream(seed, cycle_turn, seat);
                PlannedSeat::record(world, seat, ai)
            };
            Some(plan)
        },
    )
}

fn record_observed(
    world: &Game,
    seat: usize,
    ai: &mut impl Ai,
    slots: Slots,
) -> Option<PlannedSeat> {
    // Keep the executor's own receipts out of the planner. The view has an
    // empty log but normally carries the graphs for the end-of-game screen.
    let upkeep = Bindings::from_plan(world, seat, world.log.len());
    // Compare touched ids against their original records at commit. A
    // visible opponent has private fields blanked in the view, which alone
    // would make a hit on an untouched defender look like a conflict.
    let before = world.units.snapshot();
    let mut view = world.player_decision_view(seat);
    show_settler_lens(world, &mut view, seat);
    research::show(&mut view, seat, world.rules.id());
    view.chronicle = Default::default();
    view.log.track_creations();
    let allowance = slots.orders(&mut view, seat);
    let mark = view.log.len();
    ai.take_turn(&mut view, seat);
    if !allowance.contains(&view.next_id) {
        return None;
    }
    let mut plan = PlannedSeat::finish(view, seat, mark, before);
    plan.bindings.include_upkeep(upkeep);
    Some(plan)
}

// The Settler lens is a public reading on revealed land. Recomputing it
// inside a redacted view would discard pressure from unseen cities. Keep
// the pressure, never those cities. See ai::player::take_turn.
fn show_settler_lens(world: &Game, view: &mut Game, seat: usize) {
    let mut lens = view
        .observed_settlement_loyalty
        .take()
        .filter(|reading| reading.player == seat && reading.turn == view.turn)
        .or_else(|| {
            world
                .player_has_settler(seat)
                .then(|| world.board_settler_lens_cached(seat))
        });
    if let Some(reading) = &mut lens {
        let known_land = |&(pos, _): &(crate::Pos, f64)| {
            view.map.get(pos).is_some_and(|tile| {
                tile.terrain != "unknown"
                    && !view.rules.is_water(tile)
                    && view.rules.is_passable(tile)
            })
        };
        if !reading.plots.iter().all(known_land) {
            std::sync::Arc::make_mut(reading).plots.retain(known_land);
        }
    }
    view.observed_settlement_loyalty = lens;
}

#[cfg(test)]
mod tests;
