//! Buy a short Coal bridge for an already paid native terrestrial station.
//!
//! In Deity civvis-t7-20261124T132043Z-cont1, Debrecen was one turn from
//! finishing its first station on t184, but its plant had no Coal bank and
//! supplied 4 of 5 Power. The completed station raised demand to 10 without
//! raising flight speed. Buda then lost its existing station's acceleration
//! when its second laser pushed demand above supply. Positive nominal Coal
//! income did not keep either city powered. The seller and grid observations
//! below are native facts, not the simulator's prediction of that grid.

use super::{append_resource_buy_order, drop_held_resource_sales, Order, ResourceBuyBudget};
use civvis::ai::{AdvancedAi, GunResourceWant};
#[allow(unused_imports)]
use civvis::chipcheck::ChipCmp as _;
use civvis::game::Game;
use civvis::hex::offset_to_axial;
use civvis::mirror::{StateCity, StateSnapshot};
use std::collections::BTreeSet;

const COAL: &str = "RESOURCE_COAL";
const TERRESTRIAL: &str = "PROJECT_TERRESTRIAL_LASER";
const EXPEDITION: &str = "PROJECT_LAUNCH_EXOPLANET_EXPEDITION";
const LASER_POWER: f64 = 5.0;
const POWER_PER_COAL: f64 = 4.0;
const COAL_REACH: i32 = 6;
const GOLD_RESERVE: i64 = 100;
const ORDER_GOLD_CAP: i64 = 240;

fn native_coal_reaches(state: &StateSnapshot, game: &Game, city: &StateCity) -> bool {
    let target = offset_to_axial(city.x, city.y);
    state.cities.iter().any(|source| {
        const PLANT: &str = "BUILDING_COAL_POWER_PLANT";
        source.buildings.iter().any(|name| name == PLANT)
            && source
                .pillaged_buildings
                .as_ref()
                .is_some_and(|names| names.iter().all(|name| name != PLANT))
            && source.districts.iter().any(|district| {
                matches!(
                    district.kind.as_str(),
                    "DISTRICT_INDUSTRIAL_ZONE" | "DISTRICT_HANSA" | "DISTRICT_OPPIDUM"
                ) && district.complete
                    && !district.pillaged
                    && game.wdist(offset_to_axial(district.x, district.y), target) <= COAL_REACH
            })
    })
}

fn fuel_want(state: &StateSnapshot, game: &Game) -> Option<(i64, GunResourceWant)> {
    if !game.victory_conditions.science
        || !state
            .science_projects
            .as_ref()
            .is_some_and(|stages| stages.iter().any(|name| name == EXPEDITION))
    {
        return None;
    }
    let distance = state.science_victory_points;
    let need = state.science_victory_points_needed;
    let speed = state.science_victory_points_per_turn;
    if ![distance, need, speed].iter().all(|x| x.is_finite()) || distance < 0.0 || speed <= 0.0 {
        return None;
    }
    let remaining = need - distance;
    let rival_finish = state
        .rivals
        .iter()
        .filter_map(|rival| {
            let launched = rival
                .science_projects
                .as_ref()
                .is_some_and(|stages| stages.iter().any(|name| name == EXPEDITION));
            let (distance, need, speed) = (
                rival.science_victory_points,
                rival.science_victory_points_needed,
                rival.science_victory_points_per_turn,
            );
            if !launched
                || ![distance, need, speed].iter().all(|x| x.is_finite())
                || distance < 0.0
                || need <= 0.0
                || speed <= 0.0
            {
                return None;
            }
            Some(((need - distance).max(0.0) / speed).ceil())
        })
        .min_by(f64::total_cmp);
    let coal = *state.strategic_resources.as_ref()?.get(COAL)?;
    if !coal.is_finite() || coal < 0.0 {
        return None;
    }
    let (_, city, amount) = state
        .cities
        .iter()
        .filter_map(|city| {
            let turns = city.production_turns;
            // The first useful movement tick comes after completion. Do not
            // send a fuel quote when the public pace already beats that tick.
            let first_boost = turns.ceil() + 1.0;
            if city.producing.as_deref() != Some(TERRESTRIAL)
                || !city.production_progress.is_finite()
                || city.production_progress <= 0.0
                || !(0.0 < turns && turns <= 2.0)
                || remaining <= speed * first_boost
                || rival_finish.is_some_and(|finish| finish <= first_boost)
                || game
                    .turn_limit()
                    .is_some_and(|end| end.saturating_sub(state.turn) <= first_boost as u32)
            {
                return None;
            }
            let power = city.power.as_ref()?;
            let (free, temporary, required) = (power.free?, power.temporary?, power.required?);
            if power.fully_powered != Some(false)
                || power.fully_powered_by_active_project == Some(true)
                || ![free, temporary, required]
                    .iter()
                    .all(|x| x.is_finite() && *x >= 0.0)
                || free + temporary >= required
                || !native_coal_reaches(state, game, city)
            {
                return None;
            }
            // Carry three turns of this city's non-renewable demand once the
            // station adds five. Today's temporary supply is consumed power,
            // not spare generating capacity. This is a bounded quote, not a
            // claim about how Firaxis will distribute fuel on the next turn.
            let reserve =
                (3.0 * ((required + LASER_POWER - free) / POWER_PER_COAL).ceil()).clamp(3.0, 12.0);
            let amount = (reserve - coal).ceil() as u32;
            (amount >= 3).then_some((turns.ceil(), city.id, amount))
        })
        .min_by(|a, b| a.0.chip_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))?;
    Some((
        city,
        GunResourceWant {
            resource: COAL.to_string(),
            resource_id: "coal".to_string(),
            amount,
            minimum: amount,
            unit: "terrestrial_laser_station".to_string(),
            guns: 1,
            hit: 0.0,
            renewal: false,
        },
    ))
}

pub(super) fn support(
    ai: &AdvancedAi,
    game: &Game,
    state: &StateSnapshot,
    orders: &mut Vec<Order>,
    notes: &mut Vec<String>,
) {
    let Some((city, want)) = fuel_want(state, game) else {
        return;
    };
    drop_held_resource_sales(&BTreeSet::from([COAL.to_owned()]), orders);
    if orders.iter().any(|order| order.kind == "buy") {
        return;
    }
    let reserve = (ai.purchase_upkeep_floor_reading(game, 0).ceil() as i64).max(GOLD_RESERVE);
    // Use only cash left after the board's own purchases. Do not pledge
    // projected income or strategic resources on a speculative restoration.
    let cash = (game.players[0].gold.floor() as i64)
        .min(state.gold)
        .min(reserve.saturating_add(ORDER_GOLD_CAP));
    let amount = want.amount;
    let result = append_resource_buy_order(
        &[want],
        &[],
        state,
        orders,
        &|resource, count| {
            // The model's first-access premium can exceed what we are
            // prepared to pay. Still let the host quote under our ceiling.
            game.strategic_gold_value(0, resource, count)
                .min(ORDER_GOLD_CAP as f64)
        },
        &|_, _, _| 0.0,
        ResourceBuyBudget {
            reserve,
            gold_limit: Some(cash),
            credit_income: false,
            cadence: false,
        },
    );
    if result.is_none() {
        notes.push(format!("native_laser_power_buy={amount} city={city}"));
    }
}

#[cfg(test)]
#[path = "native_laser_power/tests.rs"]
mod tests;
