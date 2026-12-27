//! When we have lost our entire native Spy network late in the Space Race,
//! give one proven captive a chance to return before slower training can help.

use super::{append_captive_ransom_at_budget, Order};
use civvis::game::Game;
use civvis::mirror::{modeled_major_player_count, StateSnapshot};

const FAST_REPLACEMENT_STANDARD_TURNS: u32 = 8;
// Picking up, re-posting and starting an operation take time even if the
// trade is accepted immediately. Do not buy a response to a finished race.
const RESCUE_RUNWAY_STANDARD_TURNS: u32 = 16;

pub(super) fn append(
    game: &Game,
    state: &StateSnapshot,
    orders: &mut Vec<Order>,
    planned_cash: f64,
) -> bool {
    if !planned_cash.is_finite()
        || orders
            .iter()
            .any(|order| matches!(order.kind, "alliance" | "favor_market"))
        || !wanted(game, state, orders)
    {
        return false;
    }
    let prior = orders.len();
    if append_captive_ransom_at_budget(state, orders, None, planned_cash.floor().max(0.0) as i64)
        .is_some()
    {
        return false;
    }
    let subject = orders[prior].subject;
    if orders[..prior]
        .iter()
        .any(|order| matches!(order.kind, "war" | "peace") && order.subject == subject)
    {
        orders.pop();
        return false;
    }
    true
}

fn wanted(game: &Game, state: &StateSnapshot, orders: &[Order]) -> bool {
    if state.frame != 0
        || state.deals.is_some()
        || !game.victory_conditions.science
        || game.difficulty != "deity"
        || game.host_observed.is_empty()
        || modeled_major_player_count(game) != 6
        || game
            .players
            .iter()
            .skip(1)
            .any(|player| !player.is_minor && game.same_team(0, player.id))
        || state.spy_capacity.unwrap_or(0) <= 0
        || state.units.iter().any(|unit| unit.kind == "UNIT_SPY")
        || !game.host_inbound_spy_posts.is_empty()
        || !state
            .rivals
            .iter()
            .any(|rival| !rival.at_war && rival.captives_of_ours.unwrap_or(0) > 0)
    {
        return false;
    }
    let nearby = f64::from(game.standard_duration(FAST_REPLACEMENT_STANDARD_TURNS));
    if state.cities.iter().any(|city| {
        // A Spy in training with unreadable timing is not evidence of a
        // shortage. An observed long build is, especially after Mars.
        if city.producing.as_deref() == Some("UNIT_SPY")
            && (!city.production_turns.is_finite() || city.production_turns <= nearby)
        {
            return true;
        }
        let newly_started = orders.iter().any(|order| {
            order.kind == "produce"
                && order.subject == Some(city.id)
                && order.verb.as_deref() == Some("UNIT_SPY")
        });
        newly_started
            && city.buildable.as_ref().is_none_or(|menu| {
                menu.iter()
                    .any(|item| item.t == "UNIT_SPY" && (!item.p.is_finite() || item.p <= nearby))
            })
    }) {
        return false;
    }
    let clock = |progress: f64, goal: f64, rate: f64| {
        (progress.is_finite()
            && progress >= 0.0
            && goal.is_finite()
            && goal > 0.0
            && rate.is_finite()
            && rate > 0.0)
            .then(|| (goal - progress).max(0.0) / rate)
    };
    let mut rival_has_moon = false;
    let mut fastest_flight = f64::INFINITY;
    for rival in &state.rivals {
        let Some(projects) = &rival.science_projects else {
            continue;
        };
        for project in projects {
            match project.as_str() {
                "PROJECT_LAUNCH_MOON_LANDING" => rival_has_moon = true,
                part if part.starts_with("PROJECT_LAUNCH_MARS_") => rival_has_moon = true,
                "PROJECT_LAUNCH_EXOPLANET_EXPEDITION" => {
                    rival_has_moon = true;
                    let Some(turns) = clock(
                        rival.science_victory_points,
                        rival.science_victory_points_needed,
                        rival.science_victory_points_per_turn,
                    ) else {
                        // An already flying rival with no published clock
                        // cannot justify spending a late treasury.
                        return false;
                    };
                    fastest_flight = fastest_flight.min(turns);
                }
                _ => {}
            }
        }
    }
    if !rival_has_moon
        || fastest_flight <= f64::from(game.standard_duration(RESCUE_RUNWAY_STANDARD_TURNS))
    {
        return false;
    }
    // If our own flying expedition will win first, keep the treasury.
    !clock(
        state.science_victory_points,
        state.science_victory_points_needed,
        state.science_victory_points_per_turn,
    )
    .is_some_and(|ours| ours <= fastest_flight)
}

#[cfg(test)]
#[path = "launch_spy_rescue/tests.rs"]
mod tests;
