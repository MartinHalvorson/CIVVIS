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

/// The orders of the turn's first board. `city_ids` gives the host's name for each
/// city of the planned one.
pub(super) fn choose(
    planned: &Game,
    city_ids: &BTreeMap<u32, i64>,
    state: &StateSnapshot,
) -> Vec<Order> {
    if state.frame != 0 {
        return Vec::new();
    }
    let wanted = planned.players[0].specialist_locks.iter();
    wanted
        .filter_map(|(cid, seats)| {
            let id = *city_ids.get(cid)?;
            let city = state.cities.iter().find(|city| city.id == id)?;
            let campus = city
                .districts
                .iter()
                .find(|d| CAMPUSES.contains(&d.kind.as_str()) && d.complete && !d.pillaged)?;
            city.specialists.as_ref()?;
            (seats.get("campus").copied().unwrap_or(0) > seated(city, &campus.kind)).then(|| {
                Order {
                    kind: "seat_citizen",
                    subject: Some(id),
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
    let city = |state: &StateSnapshot| {
        let mut cities = state.cities.iter();
        let city = cities.find(|city| Some(city.id) == order.subject)?;
        city.specialists.as_ref()?;
        Some(seated(city, order.verb.as_deref()?))
    };
    match (city(before), city(after)) {
        (Some(was), Some(is)) if is > was => Verdict::Verified,
        (Some(_), Some(_)) => Verdict::Failed("citizen_not_seated".to_owned()),
        _ => Verdict::Unverifiable,
    }
}

#[cfg(test)]
#[path = "campus_places/tests.rs"]
mod tests;
