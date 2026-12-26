//! If a ship has just hit a closed border, let the next board show the
//! coast from the last charted point of its new walk. The host still checks
//! that destination, including whether moving there would declare war.

use super::super::Order;
use super::Ledger;
use civvis::game::Game;
use civvis::hex::offset_to_axial;
use civvis::mirror::{Snapshot, StateSnapshot, StateUnit};

type Plot = (i32, i32);

pub(super) struct Stop {
    pub turn: u32,
    pub frame: u32,
    pub unit: i64,
    pub from: Plot,
}

/// Only the order refusal has the issuing frame and origin. The companion
/// war_refused line alone can close its plot but cannot shorten a walk.
pub(super) fn stop(line: &[u8]) -> Option<Stop> {
    let event: serde_json::Value = serde_json::from_slice(line).ok()?;
    if event["kind"] != "order_refused"
        || event["verb"] != "MOVE_TO"
        || !event["why"].as_str()?.starts_with("would_declare_war:")
    {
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
        for ship in &state.units {
            let from = (ship.x, ship.y);
            let Some(&frame) = self.stops.get(&(state.turn, ship.id, from)) else {
                continue;
            };
            if frame >= state.frame
                || ship.hp < 75.0
                || ship.moves <= 0.0
                || ship.formation_count != 1
                || !ship
                    .class
                    .as_deref()
                    .is_some_and(|class| class.starts_with("PROMOTION_CLASS_NAVAL_"))
                || state
                    .units
                    .iter()
                    .any(|u| u.id != ship.id && (u.x, u.y) == from)
            {
                continue;
            }
            if let Some(tail) = uncharted_tail(ship, orders, state, map, g) {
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
    ship: &StateUnit,
    orders: &[Order],
    state: &StateSnapshot,
    map: &Snapshot,
    g: &Game,
) -> Option<std::ops::Range<usize>> {
    let ours = |o: &Order| o.kind == "unit" && o.subject == Some(ship.id);
    let first = orders.iter().position(ours)?;
    let end = orders.iter().rposition(ours)? + 1;
    let walk = &orders[first..end];
    if walk.len() < 2
        || walk
            .iter()
            .any(|o| !ours(o) || o.verb.as_deref() != Some("MOVE_TO") || o.pos.is_none())
        || map.is_revealed(walk.last()?.pos?)
    {
        return None;
    }
    let mut at = (ship.x, ship.y);
    for (i, order) in walk.iter().enumerate() {
        let to = order.pos?;
        let Some(plot) = map.plot(to) else {
            if i == 0
                || at == (ship.x, ship.y)
                || state.units.iter().any(|u| (u.x, u.y) == at)
                || orders
                    .iter()
                    .any(|o| o.kind == "unit" && !ours(o) && o.pos == Some(at))
                || !quiet_water(state, g, at)
            {
                return None;
            }
            return Some(first + i..end);
        };
        if !plot.w
            || plot.o != -1
            || !plot.vis
            || g.wdist(offset_to_axial(at.0, at.1), offset_to_axial(to.0, to.1)) != 1
        {
            return None;
        }
        at = to;
    }
    None
}

/// Never turn a transit tile near a visible enemy into an overnight stop.
fn quiet_water(state: &StateSnapshot, g: &Game, at: Plot) -> bool {
    let distance = |x, y| g.wdist(offset_to_axial(x, y), offset_to_axial(at.0, at.1));
    let mut units = state
        .hostiles
        .iter()
        .chain(state.rivals.iter().flat_map(|r| &r.units))
        .chain(state.minors.iter().flat_map(|r| &r.units));
    if units.any(|u| {
        let d = distance(u.x, u.y);
        d == 0
            || ((u.combat > 0.0 || u.ranged > 0.0)
                && d <= u.max_moves.unwrap_or(3.0).ceil() as i32 + u.range.unwrap_or(2))
    }) {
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
    !cities.any(|c| distance(c.x, c.y) <= 2)
}
