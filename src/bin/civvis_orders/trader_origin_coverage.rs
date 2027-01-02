//! Serialize the AI's native Trader origin choice without inventing a route.
use super::Order;
use civvis::{
    ai::AdvancedAi,
    game::Game,
    hex::{axial_to_offset, offset_to_axial},
};
use std::collections::{BTreeMap, BTreeSet};

/// Count held orders and origin changes, in that order. A spent Trader
/// cannot change cities or reserve a market ahead of one that can move.
pub(super) fn prepare(
    ai: &AdvancedAi,
    game: &Game,
    native_units: &BTreeMap<i64, u32>,
    busy: &BTreeSet<i64>,
    orders: &mut Vec<Order>,
    state: &civvis::mirror::StateSnapshot,
) -> (usize, usize) {
    let held = super::spent_traders::hold_routes(orders, state);
    (held, apply(ai, game, native_units, busy, orders))
}

fn apply(
    ai: &AdvancedAi,
    game: &Game,
    native_units: &BTreeMap<i64, u32>,
    busy: &BTreeSet<i64>,
    orders: &mut [Order],
) -> usize {
    let mut covered = BTreeSet::new();
    let mut transfers = 0;
    // The cities where an idle Trader waits or is sent this turn.
    let mut starts: BTreeSet<u32> = (native_units.iter())
        .filter(|(native, _)| !busy.contains(native))
        .filter_map(|(_, uid)| game.units.get(uid))
        .filter(|unit| unit.owner == 0 && unit.kind == "trader")
        .filter_map(|unit| game.city_at(unit.pos))
        .collect();
    for order in orders {
        if order.kind != "unit" || order.verb.as_deref() != Some("TRADE_ROUTE") {
            continue;
        }
        let Some((native, (x, y))) = order.subject.zip(order.pos) else {
            continue;
        };
        if busy.contains(&native) {
            continue;
        }
        let Some(&unit) = native_units.get(&native) else {
            continue;
        };
        let Some(destination) = game.city_at(offset_to_axial(x, y)) else {
            continue;
        };
        if let Some((origin, owner)) =
            ai.native_culture_trade_origin(game, 0, unit, destination, &covered)
        {
            order.verb = Some("TELEPORT_TO_CITY".into());
            let (q, r) = game.cities[&origin].pos;
            order.pos = Some(axial_to_offset(q, r));
            covered.insert(owner); // Do not send two idle Traders to the same missing market.
            transfers += 1;
        } else if let Some(origin) = ai
            .native_science_trade_origin(game, 0, unit, destination)
            .or_else(|| ai.native_wonder_trade_origin(game, 0, unit, destination))
            .or_else(|| ai.native_hub_trade_origin(game, 0, unit, &starts))
        {
            starts.insert(origin);
            order.verb = Some("TELEPORT_TO_CITY".into());
            let (q, r) = game.cities[&origin].pos;
            order.pos = Some(axial_to_offset(q, r));
            transfers += 1;
        } else {
            covered.insert(game.cities[&destination].owner);
        }
    }
    transfers
}

#[cfg(test)]
#[path = "trader_origin_coverage/tests.rs"]
mod tests;
