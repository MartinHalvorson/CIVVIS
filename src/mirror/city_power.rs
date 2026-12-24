//! The Power each of our cities has, as the host reports it.
//!
//! A turn of ours burns fuel in `Game::process_power`, which fills
//! `Player::city_power`. The board is rebuilt at a turn the host has already
//! processed, so nothing filled it, and a city was judged by its renewable
//! Power alone: every city that ran on Coal, Oil or Uranium read as dark.
//! Over the newest long game of 41 leaders to 2026-12-22, the powered half of
//! each Factory (3), Electronics Factory (4) and Research Lab (5) was missing
//! from the model in every city the host called `fully_powered`. The host's
//! city totals covered it (`apply_observed_host_metrics` adds the difference),
//! so it showed only where the model prices a change: the next Lab or Factory
//! was worth half of what the host pays.

use super::state::StateCityPower;
use super::HostStepCtx;

/// Before `observed_host_metrics`: the correction is what the model still
/// misses once it knows which cities are powered.
pub(super) fn apply(ctx: &mut HostStepCtx<'_>) {
    let supplies: Vec<(u32, f64)> = ctx
        .state
        .cities
        .iter()
        .filter_map(|observed| {
            // By plot: the host numbers cities per player (`step_district_progress`).
            let id = ctx
                .game
                .city_at(crate::hex::offset_to_axial(observed.x, observed.y))?;
            let city = ctx.game.cities.get(&id).filter(|city| city.owner == 0)?;
            let supply = supply(observed.power.as_ref()?, ctx.game.city_power_demand(city))?;
            Some((id, supply))
        })
        .collect();
    let held = &mut ctx.game.players[0].city_power;
    held.clear();
    for (id, supply) in supplies {
        held.insert(id, supply);
    }
}

/// The supply that gives our city the host's verdict. Our own demand can differ
/// from the host's `required`, and `Game::city_is_powered` compares with ours.
/// `None` for an export without the reading: the renewables answer, as before.
fn supply(power: &StateCityPower, demand: f64) -> Option<f64> {
    let reading = |value: Option<f64>| value.filter(|n| n.is_finite() && *n >= 0.0);
    let delivered = reading(power.free)? + reading(power.temporary)?;
    Some(match power.fully_powered? {
        // A running project powers its city for as long as it runs, and
        // `Game::city_power_supply` reads that off the queue. Without it the
        // city has only what was delivered.
        true if power.fully_powered_by_active_project == Some(true) => delivered,
        true => delivered.max(demand),
        false => delivered.min((demand - 1.0).max(0.0)),
    })
}

#[cfg(test)]
mod tests;
