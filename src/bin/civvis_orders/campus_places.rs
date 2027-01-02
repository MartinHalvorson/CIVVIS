//! Seats a citizen in a Campus, as a player does in Manage Citizens.
//!
//! The planner writes down how many it wants in each
//! (`src/ai/advanced/campus_places.rs`). Civilization VI takes one citizen at a
//! time: `PlotInfo.lua` `OnClickCitizen` sends `CityCommandTypes.MANAGE` with the
//! district's plot. The governor then places the others anew. One order a city a
//! turn, and the next board shows whether the citizen sits there.

use super::{IssuedOrder, Order, Verdict};
use civvis::game::Game;
use civvis::mirror::{StateCity, StateSnapshot};
use std::collections::BTreeMap;

const CAMPUSES: [&str; 3] = ["DISTRICT_CAMPUS", "DISTRICT_OBSERVATORY", "DISTRICT_SEOWON"];

fn seated(city: &StateCity, district: &str) -> usize {
    let jobs = city.specialists.iter().flatten();
    jobs.filter(|job| *job == district).count()
}

/// The orders of the turn's first board. `cid_of` gives the planned board's city for
/// each of the host's.
pub(super) fn choose(
    planned: &Game,
    cid_of: &BTreeMap<i64, u32>,
    state: &StateSnapshot,
) -> Vec<Order> {
    if state.frame != 0 {
        return Vec::new();
    }
    let wanted = &planned.players[0].specialist_locks;
    let cities = state.cities.iter();
    cities
        .filter_map(|city| {
            let seats = wanted.get(cid_of.get(&city.id)?)?;
            let campus = city
                .districts
                .iter()
                .find(|d| CAMPUSES.contains(&d.kind.as_str()) && d.complete && !d.pillaged)?;
            city.specialists.as_ref()?;
            (seats.get("campus").copied().unwrap_or(0) > seated(city, &campus.kind)).then(|| {
                Order {
                    kind: "seat_citizen",
                    subject: Some(city.id),
                    verb: Some(campus.kind.clone()),
                    pos: Some((campus.x, campus.y)),
                }
            })
        })
        .collect()
}

pub(super) fn verify(
    order: &IssuedOrder,
    before: &StateSnapshot,
    after: &StateSnapshot,
) -> Verdict {
    let jobs = |state: &StateSnapshot| {
        let city = state.cities.iter().find(|c| Some(c.id) == order.subject)?;
        let seats = seated(city, order.verb.as_deref()?);
        Some(city.specialists.as_ref().map(|_| seats))
    };
    match (jobs(before).flatten(), jobs(after)) {
        (_, None) => Verdict::Failed("city_gone".to_owned()),
        (Some(was), Some(Some(is))) if is > was => Verdict::Verified,
        (Some(_), Some(Some(_))) => Verdict::Failed("citizen_not_seated".to_owned()),
        _ => Verdict::Unverifiable,
    }
}

#[cfg(test)]
#[path = "campus_places/tests.rs"]
mod tests;
