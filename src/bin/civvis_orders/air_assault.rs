//! Live air-assault batches: drops sorties the export layer would withhold,
//! and ends the batch at the next required observation.

use super::Order;
use civvis::ai::{AdvancedAi, AirCityAssault};
use civvis::mirror::{LiveMirror, Snapshot, StateSnapshot};
use std::collections::{BTreeMap, BTreeSet};

/// A mission the export layer would withhold cannot spend a planned sortie.
pub(super) fn apply_cooldowns(
    g: &mut civvis::game::Game,
    mapped: &BTreeMap<u32, i64>,
    turn: u32,
    refusals: &super::HostOrderRefusals,
) {
    let aircraft: BTreeMap<i64, u32> = mapped
        .iter()
        .filter(|(uid, _)| {
            g.units.get(uid).is_some_and(|unit| {
                unit.owner == 0 && g.rules.units[unit.kind].domain.as_deref() == Some("air")
            })
        })
        .map(|(uid, host)| (*host, *uid))
        .collect();
    let mut blocked = Vec::new();
    // AIR_ATTACK also strikes units and pillages terrain/districts. Iterate
    // exact known orders rather than only city plots or whole aircraft.
    for (kind, verb, subject, pos) in refusals.seen.keys() {
        if kind != "unit" || verb.as_deref() != Some("AIR_ATTACK") {
            continue;
        }
        let (Some(host), Some(offset)) = (subject, pos) else {
            continue;
        };
        let Some(uid) = aircraft.get(host) else {
            continue;
        };
        let target = civvis::hex::offset_to_axial(offset.0, offset.1);
        let request = Order {
            kind: "unit",
            subject: Some(*host),
            verb: verb.clone(),
            pos: Some(*offset),
        };
        if g.map.get(target).is_some() && refusals.withheld(&request, turn).is_some() {
            blocked.push((*uid, target));
        }
    }
    if !blocked.is_empty() {
        let fog = std::sync::Arc::make_mut(&mut g.air_city_fog_only);
        for pair in &blocked {
            fog.remove(pair);
        }
        std::sync::Arc::make_mut(&mut g.blocked_strikes).extend(blocked);
    }
}

pub(super) fn observe(ai: &mut AdvancedAi, snapshot: &Snapshot, state: &StateSnapshot) {
    let visible = snapshot
        .revealed_positions()
        .filter_map(|pos| {
            snapshot
                .plot(pos)
                .filter(|plot| plot.vis)
                .map(|_| civvis::hex::offset_to_axial(pos.0, pos.1))
        })
        .collect();
    ai.observe_air_assault_frame(visible, frames_left(state));
}

fn frames_left(state: &StateSnapshot) -> u32 {
    if state.seat.replan_frames && state.seat.tile_delta && state.seat.moves_at_turn_start {
        state
            .seat
            .replan_frame_limit
            .unwrap_or(0)
            .saturating_sub(state.frame)
    } else {
        0
    }
}

/// End the speculative batch at the next required observation. Per-unit
/// queues cannot order one unit's movement against another unit's sortie.
/// Independent later orders are replanned from the same fresh board too;
/// none can accidentally rely on the city having fallen in speculation.
pub(super) fn defer_followups(
    orders: &mut Vec<Order>,
    assault: Option<&AirCityAssault>,
    snapshot: &Snapshot,
    mapped: &BTreeMap<u32, i64>,
) -> usize {
    let Some(assault) = assault else {
        return 0;
    };
    let target = civvis::hex::axial_to_offset(assault.target.0, assault.target.1);
    let visible = snapshot.plot(target).is_some_and(|plot| plot.vis);
    if assault.aircraft.is_empty() {
        // The wing is reserved and the planner took only the spotting step.
        // No other order can depend on speculative damage or capture, so
        // keep the rest of the army's turn even if the volley and capture
        // spend both remaining observations.
        if visible || !assault.moved_to_spot {
            return 0;
        }
        let Some(host) = assault.cavalry.and_then(|id| mapped.get(&id)) else {
            return 0;
        };
        let spot = civvis::hex::axial_to_offset(assault.spot.0, assault.spot.1);
        if orders.iter().any(|order| {
            order.kind == "unit"
                && order.subject == Some(*host)
                && order.verb.as_deref() == Some("MOVE_TO")
                && order.pos == Some(spot)
        }) {
            request_observation(orders);
        }
        return 0;
    }
    let aircraft: BTreeSet<i64> = assault
        .aircraft
        .iter()
        .filter_map(|uid| mapped.get(uid).copied())
        .collect();
    // Every sortie of the maneuver's own aircraft is the volley, including
    // the ones it flies at the defenders on a breached city's approach
    // (`air_city_assault::air_assault_clear_approach`); only orders that are
    // not this wing's wait for the observed board.
    let is_sortie = |order: &Order| {
        order.kind == "unit"
            && order.verb.as_deref() == Some("AIR_ATTACK")
            && order.pos.is_some()
            && order.subject.is_some_and(|id| aircraft.contains(&id))
    };
    let Some(boundary) = orders.iter().position(is_sortie) else {
        return 0;
    };
    let before = orders.len();
    let mut index = 0;
    orders.retain(|order| {
        let keep = index < boundary || (visible && is_sortie(order));
        index += 1;
        keep
    });
    let deferred = before - orders.len();
    // A rejected move or sortie still needs a fresh board. Without this
    // bounded request, no strike/reveal event could strand the cavalry.
    request_observation(orders);
    deferred
}

fn request_observation(orders: &mut Vec<Order>) {
    orders.push(Order {
        kind: "observe",
        subject: None,
        verb: Some("AIR_ASSAULT".into()),
        pos: None,
    });
}

/// Tskhumi, single-20261224T152154Z-p1 T84: the ordinary unit loop bombed
/// a secondary city, then walked its adjacent Musketman toward another city.
/// Test only a sortie that survived host filters. A successful rehearsal buys
/// a fresh board, never an attack or custody of the next plan.
pub(super) fn hold_breach_walk(
    orders: &mut Vec<Order>,
    ai: &AdvancedAi,
    mirror: &LiveMirror,
    state: &StateSnapshot,
    refusals: &super::HostOrderRefusals,
) -> usize {
    if ai.planned_air_city_assault().is_some() || frames_left(state) == 0 {
        return 0;
    }
    let g = &mirror.game;
    for (i, order) in orders.iter().enumerate() {
        let ("unit", Some("AIR_ATTACK"), Some(host), Some(pos)) =
            (order.kind, order.verb.as_deref(), order.subject, order.pos)
        else {
            continue;
        };
        let Some(rival) = state
            .rivals
            .iter()
            .find(|r| r.at_war && r.cities.iter().any(|c| (c.x, c.y) == pos))
        else {
            continue;
        };
        if orders.iter().any(|o| {
            (o.kind == "peace" && o.subject == Some(rival.player as i64))
                || (o.verb.as_deref() == Some("ATTACK") && o.pos == Some(pos))
        }) {
            continue;
        }
        let target = civvis::hex::offset_to_axial(pos.0, pos.1);
        let adjacent = |(x, y)| g.wdist(civvis::hex::offset_to_axial(x, y), target) == 1;
        // Most sorties have no departing melee unit. Do not copy a board
        // or run the assault search until an otherwise sendable walk exists.
        let mut departing = state
            .units
            .iter()
            .filter(|u| {
                u.moves > 0.0
                    && u.attacks_remaining.is_some_and(|n| n > 0)
                    && u.embarked == Some(false)
                    && u.formation_count <= 1
                    && adjacent((u.x, u.y))
                    && mirror
                        .uid_of
                        .get(&u.id)
                        .and_then(|id| g.units.get(id))
                        .is_some_and(|unit| g.rules.units[unit.kind].is_melee_capable())
                    && leaves_breach(orders, i, u, pos, adjacent)
            })
            .peekable();
        if departing.peek().is_none() {
            continue;
        }
        let Some(taker) = predicted_taker(ai, mirror, host, target) else {
            continue;
        };
        let attack = Order {
            kind: "unit",
            subject: Some(taker),
            verb: Some("ATTACK".into()),
            pos: Some(pos),
        };
        if departing.any(|u| u.id == taker) && refusals.withheld(&attack, state.turn).is_none() {
            let before = orders.len();
            orders.retain(|o| o.kind != "unit" || o.subject != Some(taker));
            let held = before - orders.len();
            request_observation(orders);
            return held;
        }
    }
    0
}

/// Never split a move-and-attack, promotion or other job, or block a
/// different unit's ordered step onto the ground about to be vacated.
fn leaves_breach(
    orders: &[Order],
    sortie: usize,
    unit: &civvis::mirror::StateUnit,
    target: (i32, i32),
    adjacent: impl Fn((i32, i32)) -> bool,
) -> bool {
    let mut departing = false;
    for (index, order) in orders.iter().enumerate().filter(|(_, o)| o.kind == "unit") {
        if order.subject == Some(unit.id) {
            if index <= sortie || order.verb.as_deref() != Some("MOVE_TO") {
                return false;
            }
            departing = order.pos.is_some_and(|p| p != target && !adjacent(p));
        } else if order.verb.as_deref() == Some("MOVE_TO") && order.pos == Some((unit.x, unit.y)) {
            return false;
        }
    }
    departing
}

/// Rehearse this single strike in isolation. Reuse the existing maneuver's
/// strategy, emergency, visibility, survival and hold checks. Accept only
/// an immediate capture by the adjacent unit, without another sortie or step.
fn predicted_taker(
    ai: &AdvancedAi,
    mirror: &LiveMirror,
    host: i64,
    target: civvis::Pos,
) -> Option<i64> {
    use civvis::game::Action;
    let g = &mirror.game;
    let cid = g.city_at(target)?;
    if g.cities[&cid].hp <= 1 {
        return None;
    }
    let unit = *mirror.uid_of.get(&host)?;
    let mut after = g.speculative_clone();
    after.apply(0, &Action::AirStrike { unit, target }).ok()?;
    let city = &after.cities[&cid];
    if city.hp > 1 || city.wall_hp > 0 {
        return None;
    }
    let start = after.log.len();
    let mut probe = ai.clone();
    if !probe.resume_observed_air_city_assault(&mut after, 0, target)
        || after.cities.get(&cid)?.owner != 0
    {
        return None;
    }
    let first = after.log.since(start).next()?;
    match first {
        (0, Action::Attack { unit, target: p }) if *p == target => {
            mirror.civ6_of.get(unit).copied()
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "air_assault/tests.rs"]
mod tests;
