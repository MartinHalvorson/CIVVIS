//! Preserve native Spy coverage between a verified departure and arrival.

use super::{IssuedOrder, Order, SpyLossLedger};
use civvis::{game::Game, hex::offset_to_axial, mirror::StateSnapshot};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

// Base/Assets/Gameplay/Data/UnitOperations.xml sets travel to three
// Standard turns. A host arrival replaces the original Spy with a new ID.
const SPY_TRAVEL_STANDARD: u32 = 3;
const TRAVEL: &str = "SPY_TRAVEL_NEW_CITY";

/// A promotion can spend the Spy's movement. In civvis-t12-20261222T154244Z
/// the host refused travel twice on turn 150 after the promotion, then the
/// same Spy left on turn 151. Hold just the travel request on a replan.
/// Leave the planner's choice intact and keep the unsent destination out of
/// the departure ledger. Older exports cannot tell us the remaining moves.
pub(super) fn hold_spent_departures(orders: &mut Vec<Order>, state: &StateSnapshot) -> usize {
    if state.frame == 0 || !state.seat.moves_at_turn_start {
        return 0;
    }
    let before = orders.len();
    orders.retain(|order| {
        if order.kind != "unit" || order.verb.as_deref() != Some(TRAVEL) {
            return true;
        }
        !state.units.iter().any(|unit| {
            Some(unit.id) == order.subject && unit.kind == "UNIT_SPY" && unit.moves == 0.0
        })
    });
    before - orders.len()
}

#[derive(Clone, Debug)]
struct Trip {
    issued: u32,
    departed: Option<u32>,
    destination: (i32, i32),
    owner: usize,
    ambiguous: bool,
    already_there: BTreeSet<i64>,
}

#[derive(Clone, Default)]
pub(super) struct Posts {
    trips: BTreeMap<i64, Trip>,
    last_turn: Option<u32>,
}

fn foreign_owner(state: &StateSnapshot, destination: (i32, i32)) -> Option<usize> {
    state
        .rivals
        .iter()
        .find(|rival| {
            rival
                .cities
                .iter()
                .any(|city| (city.x, city.y) == destination)
        })
        .map(|rival| rival.player)
}

fn spot_spies(
    state: &StateSnapshot,
    owner: usize,
    destination: (i32, i32),
) -> impl Iterator<Item = i64> + '_ {
    state.units.iter().filter_map(move |unit| {
        let city = unit.spy_city.as_ref()?;
        (unit.kind == "UNIT_SPY" && city.player == owner && (city.x, city.y) == destination)
            .then_some(unit.id)
    })
}

impl Posts {
    pub(super) fn needs_readback(&self) -> bool {
        self.trips.values().any(|trip| trip.departed.is_none())
    }

    pub(super) fn note_orders(&mut self, state: &StateSnapshot, orders: &[IssuedOrder]) {
        for order in orders {
            if order.kind != "unit" || order.verb.as_deref() != Some(TRAVEL) {
                continue;
            }
            let (Some(unit), Some(destination)) = (order.subject, order.pos) else {
                continue;
            };
            let Some(owner) = foreign_owner(state, destination) else {
                continue;
            };
            if !state
                .units
                .iter()
                .any(|row| row.id == unit && row.kind == "UNIT_SPY")
            {
                continue;
            }
            // The departure receipt carries the actor but no destination.
            // Competing orders before it disappears cannot prove a posting.
            let ambiguous = self.trips.get(&unit).is_some_and(|old| {
                old.departed.is_none()
                    && (old.ambiguous || old.destination != destination || old.owner != owner)
            });
            self.trips.insert(
                unit,
                Trip {
                    issued: state.turn,
                    departed: None,
                    destination,
                    owner,
                    ambiguous,
                    already_there: spot_spies(state, owner, destination).collect(),
                },
            );
        }
    }

    pub(super) fn observe(&mut self, state: &StateSnapshot, ledger: &SpyLossLedger) {
        if self.last_turn.is_some_and(|last| state.turn < last) {
            self.trips.clear();
        }
        self.last_turn = Some(state.turn);
        self.trips.retain(|&unit, trip| {
            // A rejected order does not hold a city. Require both the named
            // departure event and an authoritative board without the old ID.
            if trip.departed.is_none() && !state.units.iter().any(|row| row.id == unit) {
                trip.departed = ledger.spy_departure(unit, trip.issued, state.turn);
            }
            if trip.departed.is_none() {
                return state.turn <= trip.issued.saturating_add(1);
            }
            if trip.ambiguous {
                return false;
            }
            // An occupant already present before departure is not an arrival.
            !spot_spies(state, trip.owner, trip.destination)
                .any(|id| !trip.already_there.contains(&id))
                && foreign_owner(state, trip.destination).is_none_or(|owner| owner == trip.owner)
                && !state
                    .cities
                    .iter()
                    .any(|city| (city.x, city.y) == trip.destination)
        });
    }

    pub(super) fn apply(&mut self, game: &mut Game) {
        // A one-turn observation grace covers frame and turn boundaries.
        // Discard the reservation if a disappeared Spy never reappears.
        let duration = game
            .standard_duration(SPY_TRAVEL_STANDARD)
            .saturating_add(1);
        self.trips.retain(|_, trip| {
            trip.departed
                .is_none_or(|turn| game.turn < turn.saturating_add(duration))
        });
        // Keep plans keyed to coordinates until this view assigns city IDs.
        let posts = self
            .trips
            .values()
            .filter(|trip| trip.departed.is_some())
            .filter_map(|trip| {
                let (x, y) = trip.destination;
                let city = game.city_at(offset_to_axial(x, y))?;
                (game.cities[&city].owner != civvis::game::MIRRORED_SEAT).then_some(city)
            })
            .collect();
        if *game.host_inbound_spy_posts != posts {
            *Arc::make_mut(&mut game.host_inbound_spy_posts) = posts;
        }
    }
}

#[cfg(test)]
#[path = "spy_travel_posts/tests.rs"]
mod tests;
