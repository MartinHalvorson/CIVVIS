//! A city's governor cannot use an idle tile assigned to the city next
//! door. Offer one such tile when it dominates a citizen's current job
//! and the donor still has an equally good free tile for its next citizen.

use super::{IssuedOrder, Order, Verdict};
use civvis::hex;
use civvis::mirror::{Snapshot, StateCity, StateSnapshot};
use civvis::rules::Yields;

type PlotPos = (i32, i32);

fn covers(a: Yields, b: Yields) -> bool {
    a.food >= b.food
        && a.production >= b.production
        && a.gold >= b.gold
        && a.culture >= b.culture
        && a.science >= b.science
        && a.faith >= b.faith
}

fn workers(city: &StateCity) -> impl Iterator<Item = &civvis::mirror::StateWorkedPlot> {
    city.worked
        .iter()
        .flatten()
        .filter(|p| (p.x, p.y) != (city.x, city.y))
}

fn stable(city: &StateCity, orders: &[Order]) -> bool {
    city.id >= 0
        && city.pop > 0
        && city.loyalty >= 90.0
        && city.damage == 0.0
        && city.wall_damage == 0.0
        && city.food_surplus >= 0.0
        && workers(city).count() == city.pop as usize
        && !orders
            .iter()
            .any(|o| o.kind == "city_focus" && o.subject == Some(city.id))
}

fn range(city: &StateCity, pos: PlotPos, width: i32) -> i32 {
    hex::wdistance(
        hex::offset_to_axial(city.x, city.y),
        hex::offset_to_axial(pos.0, pos.1),
        width,
    )
}

/// Positions in the three workable rings. Use fresh observations
/// of the purchase city and the plot's six actual yields throughout.
fn idle(
    city: &StateCity,
    snapshot: &Snapshot,
    state: &StateSnapshot,
    orders: &[Order],
) -> Vec<(PlotPos, i64, Yields)> {
    let center = hex::offset_to_axial(city.x, city.y);
    hex::disk(center, 3)
        .into_iter()
        .filter_map(|(q, r)| {
            let (x, y) = hex::axial_to_offset(q, r);
            let pos = (x.rem_euclid(state.seat.lap(snapshot.width)), y);
            let p = snapshot.plot_observed_since(pos, state.turn)?;
            if !p.vis
                || p.o != state.seat.local_player
                // A Lighthouse or Shipyard bonus belongs to just one city.
                || p.w
                || p.i
                || p.p
                || p.np
                || p.wo.is_some()
                || p.d.is_some()
                || p.flooded == Some(true)
                || p.submerged == Some(true)
                || orders.iter().any(|o| o.pos == Some(pos))
            {
                return None;
            }
            let id = p.oc?;
            let owner = state.cities.iter().find(|c| c.id == id)?;
            if (owner.x, owner.y) == pos
                || state
                    .cities
                    .iter()
                    .flat_map(workers)
                    .any(|w| (w.x, w.y) == pos)
            {
                return None;
            }
            Some((pos, id, p.host_yields()?))
        })
        .collect()
}

pub(super) fn choose(
    snapshot: &Snapshot,
    state: &StateSnapshot,
    orders: &[Order],
) -> Option<Order> {
    if !state.seat.plot_swap
        || !state.seat.tile_delta
        || state.seat.local_player < 0
        || state.frame != 0
        || state.cities.len() < 2
        || snapshot.width <= 6
        || orders.iter().any(|o| o.kind == "swap_plot")
    {
        return None;
    }
    let mut best = None;
    let mut best_gain = 0.0;
    for city in &state.cities {
        if city.pop > 6 || !stable(city, orders) {
            continue;
        }
        let offered = city.swap_plots.as_deref();
        if offered == Some(&[]) {
            continue;
        }
        let options = idle(city, snapshot, state, orders);
        for &(pos, from, new) in &options {
            if from == city.id
                || offered.is_some_and(|plots| !plots.contains(&pos))
                || options
                    .iter()
                    .any(|&(_, id, y)| id == city.id && covers(y, new))
            {
                continue;
            }
            let gain = workers(city)
                .filter_map(|p| {
                    let old = p.yields?;
                    if !covers(new, old) {
                        return None;
                    }
                    // An extra Food by itself has little value at the housing cap.
                    let food = if city.housing.is_some_and(|h| h > f64::from(city.pop)) {
                        new.food - old.food
                    } else {
                        0.0
                    };
                    Some(food + new.production - old.production)
                })
                .fold(0.0, f64::max);
            if gain < 1.0 || gain <= best_gain {
                continue;
            }
            let donor = state.cities.iter().find(|c| c.id == from)?;
            // City-specific bonuses to the tile need not cross the border.
            if !stable(donor, orders)
                || donor.wonders.iter().any(|w| {
                    matches!(
                        w.kind.as_str(),
                        "BUILDING_PETRA"
                            | "BUILDING_CHICHEN_ITZA"
                            | "BUILDING_ST_BASILS_CATHEDRAL"
                            | "BUILDING_MAUSOLEUM_HALICARNASSUS"
                            | "BUILDING_HUEY_TEOCALLI"
                    )
                })
            {
                continue;
            }
            // A fourth-ring plot cannot cost the donor a citizen job.
            // Otherwise move only from larger cities, so a pair cannot
            // shuffle a spare back and forth on successive turns.
            if range(donor, pos, state.seat.lap(snapshot.width)) <= 3
                && (donor.pop <= city.pop
                    || !donor.growth_turns.is_finite()
                    || donor.growth_turns <= 3.0
                    || !idle(donor, snapshot, state, orders)
                        .iter()
                        .any(|&(other, id, y)| id == from && other != pos && covers(y, new)))
            {
                continue;
            }
            best_gain = gain;
            best = Some(Order {
                kind: "swap_plot",
                subject: Some(city.id),
                verb: Some(format!("FROM={from}")),
                pos: Some(pos),
            });
        }
    }
    best
}

pub(super) fn verify(
    order: &IssuedOrder,
    before: &StateSnapshot,
    after: &StateSnapshot,
    tiles: &Snapshot,
) -> Verdict {
    let (Some(pos), Some(id)) = (order.pos, order.subject) else {
        return Verdict::Unverifiable;
    };
    let Some(plot) = tiles
        .plot_later_in_turn(pos, before.turn, before.frame)
        .or_else(|| tiles.plot_observed_since(pos, before.turn.saturating_add(1)))
    else {
        return Verdict::Unverifiable;
    };
    if plot.o == before.seat.local_player
        && plot.oc == Some(id)
        && after.cities.iter().any(|c| c.id == id)
    {
        Verdict::Verified
    } else {
        Verdict::Failed("plot_not_transferred".to_owned())
    }
}

#[cfg(test)]
#[path = "native_plot_swap/tests.rs"]
mod tests;
