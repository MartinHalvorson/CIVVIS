//! After a closed border stops a walk, a ship can try the charted coast
//! and a Scout can look from an adjacent hill. Only shorten the new path.
//! The host still checks whether the shorter walk would declare war.

use super::super::Order;
use super::Ledger;
use civvis::game::Game;
use civvis::hex::{axial_to_offset, offset_to_axial};
use civvis::mirror::{Snapshot, StateSnapshot, StateUnit};

type Plot = (i32, i32);

#[derive(Clone)]
pub(super) struct Stop {
    pub turn: u32,
    pub frame: u32,
    pub unit: i64,
    pub from: Plot,
    player: usize,
}

/// Only the order refusal has the issuing frame and origin. The companion
/// war_refused line alone can close its plot but cannot shorten a walk.
pub(super) fn stop(line: &[u8]) -> Option<Stop> {
    if !super::has(line, b"order_refused") || !super::has(line, b"would_declare_war:") {
        return None;
    }
    let event: serde_json::Value = serde_json::from_slice(line).ok()?;
    if event["kind"] != "order_refused" || event["verb"] != "MOVE_TO" {
        return None;
    }
    let frame = event["frame"].as_u64()?;
    if event["issued_frame"].as_u64()? > frame {
        return None;
    }
    Some(Stop {
        turn: event["turn"].as_u64()?.try_into().ok()?,
        frame: frame.try_into().ok()?,
        unit: event["unit"].as_i64()?,
        from: serde_json::from_value(event["at"].clone()).ok()?,
        player: event["why"]
            .as_str()?
            .strip_prefix("would_declare_war:")?
            .parse()
            .ok()?,
    })
}

impl Ledger {
    pub(crate) fn charted_approaches(
        &self,
        orders: &mut Vec<Order>,
        state: &StateSnapshot,
        map: &Snapshot,
        g: &Game,
    ) -> usize {
        if state.frame == 0 || self.stops.is_empty() {
            return 0;
        }
        let mut changes = 0;
        for unit in &state.units {
            let Some(stops) = self.stops.get(&(state.turn, unit.id)) else {
                continue;
            };
            let eligible = if unit.kind == "UNIT_SCOUT" {
                unit.class.as_deref() == Some("PROMOTION_CLASS_RECON")
                    && unit.embarked == Some(false)
                    && unit.moves >= 2.0
            } else {
                unit.class
                    .as_deref()
                    .is_some_and(|class| class.starts_with("PROMOTION_CLASS_NAVAL_"))
            };
            if !eligible
                || unit.hp < 75.0
                || unit.moves <= 0.0
                || unit.formation_count != 1
                || state
                    .units
                    .iter()
                    .any(|u| u.id != unit.id && (u.x, u.y) == (unit.x, unit.y))
            {
                continue;
            }
            if let Some(tail) = uncharted_tail(unit, stops, orders, state, map, g) {
                orders.drain(tail);
                changes += 1;
            }
        }
        changes
    }
}

/// Only a contiguous walk with no attack, capture or other follow-up. Stop
/// before the first blind step, never pick a new destination off the path.
fn uncharted_tail(
    unit: &StateUnit,
    stops: &[Stop],
    orders: &[Order],
    state: &StateSnapshot,
    map: &Snapshot,
    g: &Game,
) -> Option<std::ops::Range<usize>> {
    let scouting = unit.kind == "UNIT_SCOUT";
    let ours = |o: &Order| o.kind == "unit" && o.subject == Some(unit.id);
    let first = orders.iter().position(ours)?;
    let end = orders.iter().rposition(ours)? + 1;
    let walk = &orders[first..end];
    let goal = walk.last()?.pos?;
    if walk.len() < 2
        || walk
            .iter()
            .any(|o| !ours(o) || o.verb.as_deref() != Some("MOVE_TO") || o.pos.is_none())
        || map.is_revealed(goal)
    {
        return None;
    }
    // A refusal on one side says little about walking the other way.
    // Require the same rival's charted border within sight of the new
    // destination. Never look up the actual owner of an unrevealed plot.
    let nearby = g.map.disk(offset_to_axial(goal.0, goal.1), 2);
    if !stops.iter().any(|s| {
        s.frame < state.frame
            && s.from == (unit.x, unit.y)
            && state.rivals.iter().any(|r| {
                r.player == s.player
                    && !r.at_war
                    // Not said since #13789, and then shut, as the mirror reads it.
                    && (!scouting || r.enforces_borders != Some(false))
                    && r.open_borders == Some(false)
                    && r.alliance_type.is_none()
            })
            && nearby.iter().any(|&(x, y)| {
                map.plot(axial_to_offset(x, y))
                    .is_some_and(|plot| usize::try_from(plot.o) == Ok(s.player))
            })
    }) {
        return None;
    }
    let mut at = (unit.x, unit.y);
    for (i, order) in walk.iter().enumerate() {
        let to = order.pos?;
        let Some(plot) = map.plot(to) else {
            if i == 0
                || at == (unit.x, unit.y)
                || g.wdist(offset_to_axial(at.0, at.1), offset_to_axial(goal.0, goal.1)) > 2
                || state.units.iter().any(|u| (u.x, u.y) == at)
                || orders
                    .iter()
                    .any(|o| o.kind == "unit" && !ours(o) && o.pos == Some(at))
                || !quiet_stop(state, g, at)
            {
                return None;
            }
            return Some(first + i..end);
        };
        if plot.o != -1
            || !plot.vis
            || g.wdist(offset_to_axial(at.0, at.1), offset_to_axial(to.0, to.1)) != 1
        {
            return None;
        }
        if scouting {
            // Take just the Scout's first step. The adjacent hill must
            // still be in sight and in this or the preceding turn's sweep.
            if i != 0
                || plot.w
                || plot.i
                || !plot.t.as_deref().is_some_and(|t| t.ends_with("_HILLS"))
                || map
                    .plot_observed_since(to, state.turn.saturating_sub(1))
                    .is_none()
            {
                return None;
            }
        } else if !plot.w {
            return None;
        }
        at = to;
    }
    None
}

/// Never turn a transit tile near a visible enemy into an overnight stop.
fn quiet_stop(state: &StateSnapshot, g: &Game, at: Plot) -> bool {
    let distance = |x, y| g.wdist(offset_to_axial(x, y), offset_to_axial(at.0, at.1));
    let exposed = |u: &StateUnit, at_war: bool| {
        let d = distance(u.x, u.y);
        d == 0
            || ((u.combat > 0.0 || u.ranged > 0.0)
                && (d <= 1
                    || (at_war
                        && d <= u.max_moves.unwrap_or(3.0).ceil() as i32 + u.range.unwrap_or(2))))
    };
    if state.hostiles.iter().any(|u| exposed(u, true))
        || state
            .rivals
            .iter()
            .any(|r| r.units.iter().any(|u| exposed(u, r.at_war)))
        || state
            .minors
            .iter()
            .any(|r| r.units.iter().any(|u| exposed(u, r.at_war)))
    {
        return false;
    }
    let mut cities = state
        .rivals
        .iter()
        .filter(|r| r.at_war)
        .flat_map(|r| &r.cities)
        .chain(
            state
                .minors
                .iter()
                .filter(|r| r.at_war)
                .flat_map(|r| &r.cities),
        );
    !cities.any(|c| {
        distance(c.x, c.y) <= 2
            || c.districts.iter().any(|d| {
                d.kind == "DISTRICT_ENCAMPMENT"
                    && d.complete
                    && !d.pillaged
                    && distance(d.x, d.y) <= 2
            })
    })
}
