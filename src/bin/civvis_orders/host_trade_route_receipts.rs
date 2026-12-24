//! A Trader can start a route and lose it before the next turn. A replan
//! can also name a different destination while the first request is pending.
//! Verify the observed route independently of survival or request timing.

use super::{host_move_postconditions::same_seat, own_unit, Verdict};
use civvis::mirror::StateSnapshot;

pub(super) fn verify(
    id: i64,
    destination: Option<(i32, i32)>,
    before: &StateSnapshot,
    after: &StateSnapshot,
    states: &[StateSnapshot],
) -> Verdict {
    let (Some(trader), Some(want)) = (own_unit(before, id), destination) else {
        return Verdict::Unverifiable;
    };
    let origin = (trader.x, trader.y);
    if trader.kind != "UNIT_TRADER"
        || origin == want
        || before.trade_routes.iter().any(|route| route.trader == id)
    {
        return Verdict::Unverifiable;
    }

    // A route can end on the same interturn as a capture. Only count
    // observations after this request and for the issuing player. City
    // ids are player-local, so compare the plots from MAKE_TRADE_ROUTE.
    let later = states
        .iter()
        .filter(|state| state.turn == before.turn && state.frame > before.frame);
    let mut elsewhere = false;
    let mut unknown = false;
    for state in later.chain(std::iter::once(after)) {
        if !same_seat(&before.seat, &state.seat) {
            continue;
        }
        for route in state.trade_routes.iter().filter(|r| r.trader == id) {
            if route.origin_x < 0
                || route.origin_y < 0
                || route.destination_x < 0
                || route.destination_y < 0
            {
                // Older exports sometimes have a Trader id alone.
                unknown = true;
            } else if (route.origin_x, route.origin_y) == origin
                && (route.destination_x, route.destination_y) == want
            {
                return Verdict::Verified;
            } else {
                elsewhere = true;
            }
        }
    }
    if unknown || !same_seat(&before.seat, &after.seat) {
        Verdict::Unverifiable
    } else if elsewhere {
        Verdict::Failed("different_route".into())
    } else {
        Verdict::Failed("no_route".into())
    }
}

#[cfg(test)]
#[path = "host_trade_route_receipts/tests.rs"]
mod tests;
