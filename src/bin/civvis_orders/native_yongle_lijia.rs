//! Use the native Food project to bring one safe Yongle city to ten citizens.
//!
//! The host offered Lijia in every city in civvis-t7-20261204T065233Z, but the
//! project is not in the standalone ruleset. Jiaodong gained its eleventh
//! Housing at t164, sat at nine citizens with 20–25 Production for another
//! 19 turns, and never reached ten before the rival t183 Science win.
//! Firaxis's RulersOfChina project and Expansion 2 leader data give Food at
//! half production while the project runs, and at ten Population the city
//! gains 1 Science, 1 Culture, and 2 Gold per citizen. Price the next growth
//! tick, not completion of a host-quoted project that takes 150+ turns.

use super::Order;
use civvis::hex::offset_to_axial;
use civvis::mirror::{LiveMirror, StateCity, StateSnapshot};
use civvis::Pos;
use std::collections::BTreeMap;

const FOOD_PROJECT: &str = "PROJECT_LIJIA_FOOD";
const POPULATION_TARGET: i32 = 10;
const MAX_FOOD_TURNS: u32 = 5;
const HOSTILE_RADIUS: i32 = 4;

/// A new, explicitly nonessential job may wait. Military builds, walls,
/// repairs, housing, Theater work and any already-running ordinary queue do
/// not give up production for Lijia.
fn discretionary(verb: &str) -> bool {
    matches!(
        verb,
        "DISTRICT_DIPLOMATIC_QUARTER"
            | "BUILDING_CONSULATE"
            | "BUILDING_CHANCERY"
            | "BUILDING_MARKET"
            | "BUILDING_BANK"
            | "BUILDING_STOCK_EXCHANGE"
    )
}

fn city_is_safe(
    state: &StateSnapshot,
    city: &StateCity,
    distance: &impl Fn(Pos, Pos) -> i32,
) -> bool {
    if city.damage != 0.0
        || !city.loyalty.is_finite()
        || city.loyalty < 75.0
        || !city.loyalty_per_turn.is_finite()
        || city.loyalty_per_turn < 0.0
    {
        return false;
    }
    let centre = offset_to_axial(city.x, city.y);
    !state
        .hostiles
        .iter()
        .chain(
            state
                .rivals
                .iter()
                .filter(|rival| rival.at_war)
                .flat_map(|rival| &rival.units),
        )
        .chain(
            state
                .minors
                .iter()
                .filter(|minor| minor.at_war)
                .flat_map(|minor| &minor.units),
        )
        .any(|unit| {
            (unit.combat > 0.0 || unit.ranged > 0.0)
                && distance(centre, offset_to_axial(unit.x, unit.y)) <= HOSTILE_RADIUS
        })
}

fn growth_quote(city: &StateCity, running: bool) -> Option<u32> {
    if city.pop != POPULATION_TARGET - 1
        || !city
            .housing
            .is_some_and(|housing| housing.is_finite() && housing >= f64::from(city.pop + 2))
        || !city.growth_turns.is_finite()
        || city.growth_turns <= 0.0
        || !city.food.is_finite()
        || city.food < 0.0
        || !city.food_surplus.is_finite()
        || city.food_surplus < 0.0
    {
        return None;
    }
    if running {
        // A previously paused job retains its invested work. Never keep
        // spending past approximately five current Production turns if a
        // real growth tick has failed to arrive.
        if !city.production_progress.is_finite()
            || !city.production.is_finite()
            || !(0.0..=city.production * f64::from(MAX_FOOD_TURNS))
                .contains(&city.production_progress)
        {
            return None;
        }
        // If the native forecast already shows a short arrival, do not
        // add the conversion again. Some host views show the ordinary food
        // rate until the next tick, so a still-long quote gets the same
        // bounded estimate as it did before starting.
        if city.growth_turns <= f64::from(MAX_FOOD_TURNS) {
            return Some(city.growth_turns.ceil() as u32);
        }
    }
    let missing = city.growth_threshold - city.food;
    let boosted_growth = (city.food_surplus + city.production * 0.5) * city.overall_growth_mult;
    if ![
        city.production,
        city.overall_growth_mult,
        missing,
        boosted_growth,
    ]
    .iter()
    .all(|value| value.is_finite() && *value > 0.0)
    {
        return None;
    }
    let turns = (missing / boosted_growth).ceil().max(1.0);
    (turns <= f64::from(MAX_FOOD_TURNS) && (running || city.growth_turns >= turns + 5.0))
        .then_some(turns as u32)
}

fn before_finish(state: &StateSnapshot, turns: u32, turn_limit: Option<u32>) -> bool {
    let useful_by = turns + 1;
    if turn_limit.is_some_and(|limit| limit.saturating_sub(state.turn) <= useful_by) {
        return false;
    }
    !state.rivals.iter().any(|rival| {
        let (points, goal, rate) = (
            rival.science_victory_points,
            rival.science_victory_points_needed,
            rival.science_victory_points_per_turn,
        );
        points.is_finite()
            && goal.is_finite()
            && rate.is_finite()
            && points >= 0.0
            && goal > 0.0
            && rate > 0.0
            && (goal - points) <= rate * f64::from(useful_by)
            && rival.science_projects.as_ref().is_some_and(|projects| {
                projects
                    .iter()
                    .any(|project| project == "PROJECT_LAUNCH_EXOPLANET_EXPEDITION")
            })
    })
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum FoodOrder {
    Started { city: i64, turns: u32 },
    Held { city: i64, turns: u32 },
}

fn select(
    state: &StateSnapshot,
    orders: &mut Vec<Order>,
    ours: &mut BTreeMap<i64, String>,
    distance: impl Fn(Pos, Pos) -> i32,
    turn_limit: Option<u32>,
) -> Option<FoodOrder> {
    // Work only on a fresh native turn. A replanning frame may already be
    // executing the normal production or an emergency replacement.
    if state.frame != 0 {
        return None;
    }
    let candidate = state
        .cities
        .iter()
        .filter_map(|city| {
            let active = city.producing.as_deref() == Some(FOOD_PROJECT);
            if !active && (city.producing.is_some() || city.producing_hash != Some(0)) {
                return None;
            }
            if state
                .refused_production
                .get(&city.id)
                .is_some_and(|refused| refused.contains(FOOD_PROJECT))
                || (!active
                    && !city.buildable.as_ref().is_some_and(|menu| {
                        menu.iter()
                            .any(|row| row.t == FOOD_PROJECT && row.c.is_finite() && row.c > 0.0)
                    }))
            {
                return None;
            }
            let turns = growth_quote(city, active)?;
            if !city_is_safe(state, city, &distance) || !before_finish(state, turns, turn_limit) {
                return None;
            }
            let mut work = orders.iter().enumerate().filter(|(_, order)| {
                order.subject == Some(city.id)
                    && matches!(
                        order.kind,
                        "produce" | "produce_next" | "purchase" | "purchase_faith"
                    )
            });
            let next = work.next();
            if work.next().is_some() {
                return None;
            }
            let displaced = match next {
                Some((index, order))
                    if order.kind == "produce"
                        && order.verb.as_deref().is_some_and(discretionary) =>
                {
                    Some(index)
                }
                None if active => None,
                _ => return None,
            };
            Some((!active, turns, city.id, displaced))
        })
        .min();
    let (starting, turns, city, displaced) = candidate?;
    if starting {
        let order = &mut orders[displaced?];
        order.verb = Some(FOOD_PROJECT.to_owned());
        order.pos = None;
        ours.insert(city, FOOD_PROJECT.to_owned());
        Some(FoodOrder::Started { city, turns })
    } else {
        if let Some(index) = displaced {
            // Omit only that one reconsideration. The host's already-running
            // project stays queued.
            orders.remove(index);
            ours.insert(city, FOOD_PROJECT.to_owned());
        }
        Some(FoodOrder::Held { city, turns })
    }
}

pub(super) fn prioritize(
    mirror: &LiveMirror,
    state: &StateSnapshot,
    orders: &mut Vec<Order>,
    ours: &mut BTreeMap<i64, String>,
) -> Option<FoodOrder> {
    select(
        state,
        orders,
        ours,
        |a, b| mirror.game.wdist(a, b),
        mirror.game.turn_limit(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CITY: i64 = 131073;

    fn board() -> StateSnapshot {
        // Jiaodong, t165. The project's 177-turn menu price is not the cost
        // of running its per-turn conversion until the threshold.
        serde_json::from_value(json!({
            "turn": 165,
            "frame": 0,
            "cities": [{
                "id": CITY, "x": 18, "y": 34, "pop": 9, "housing": 11,
                "food": 4.07812, "food_surplus": 2, "growth_threshold": 50,
                "growth_turns": 25, "overall_growth_mult": 0.949219,
                "production": 21, "damage": 0, "loyalty": 100, "loyalty_per_turn": 6,
                "producing_hash": 0,
                "buildable": [{"t": FOOD_PROJECT, "c": 3720, "p": 177}]
            }]
        }))
        .unwrap()
    }

    fn production(verb: &str) -> Order {
        Order {
            kind: "produce",
            subject: Some(CITY),
            verb: Some(verb.to_owned()),
            pos: None,
        }
    }

    fn choose(
        state: &StateSnapshot,
        orders: &mut Vec<Order>,
        ours: &mut BTreeMap<i64, String>,
    ) -> Option<FoodOrder> {
        select(state, orders, ours, civvis::hex::distance, Some(250))
    }

    #[test]
    fn a_quoted_four_turn_food_push_beats_a_new_discretionary_quarter() {
        let mut orders = vec![production("DISTRICT_DIPLOMATIC_QUARTER")];
        orders[0].pos = Some((4, 5));
        let mut ours = BTreeMap::new();
        assert_eq!(
            choose(&board(), &mut orders, &mut ours),
            Some(FoodOrder::Started {
                city: CITY,
                turns: 4,
            })
        );
        assert_eq!(orders[0].verb.as_deref(), Some(FOOD_PROJECT));
        assert_eq!(orders[0].pos, None);
        assert_eq!(ours[&CITY], FOOD_PROJECT);
    }

    #[test]
    fn an_existing_food_push_holds_through_a_replan_but_releases_at_ten() {
        let mut state = board();
        let city = &mut state.cities[0];
        city.producing = Some(FOOD_PROJECT.to_owned());
        city.growth_turns = 3.0;
        city.production_progress = 21.0;
        let mut orders = vec![production("BUILDING_CONSULATE")];
        let mut ours = BTreeMap::new();
        assert_eq!(
            choose(&state, &mut orders, &mut ours),
            Some(FoodOrder::Held {
                city: CITY,
                turns: 3,
            })
        );
        assert!(orders.is_empty());
        state.cities[0].pop = 10;
        orders.push(production("BUILDING_CONSULATE"));
        assert_eq!(choose(&state, &mut orders, &mut ours), None);
        assert_eq!(orders[0].verb.as_deref(), Some("BUILDING_CONSULATE"));
    }

    #[test]
    fn no_offer_housing_finished_work_or_defense_take_the_repair_path() {
        let mut state = board();
        let mut orders = vec![production("BUILDING_CONSULATE")];
        let mut ours = BTreeMap::new();
        let offered = state.cities[0].buildable.take();
        assert_eq!(choose(&state, &mut orders, &mut ours), None);
        state.cities[0].buildable = offered;
        state.cities[0].housing = Some(10.0);
        assert_eq!(choose(&state, &mut orders, &mut ours), None);
        state.cities[0].housing = Some(11.0);
        state.cities[0].producing = Some("BUILDING_BANK".to_owned());
        assert_eq!(choose(&state, &mut orders, &mut ours), None);
        state.cities[0].producing = None;
        orders[0] = production("UNIT_FIELD_CANNON");
        assert_eq!(choose(&state, &mut orders, &mut ours), None);
        assert_eq!(orders[0].verb.as_deref(), Some("UNIT_FIELD_CANNON"));
    }

    #[test]
    fn native_danger_or_an_earlier_flight_keeps_the_original_order() {
        let mut state = board();
        let mut orders = vec![production("BUILDING_CONSULATE")];
        let mut ours = BTreeMap::new();
        state.hostiles.push(
            serde_json::from_value(json!({"id": 1, "x": 19, "y": 34, "combat": 50})).unwrap(),
        );
        assert_eq!(choose(&state, &mut orders, &mut ours), None);
        state.hostiles.clear();
        state.rivals.push(
            serde_json::from_value(json!({
                "player": 1, "science_projects": ["PROJECT_LAUNCH_EXOPLANET_EXPEDITION"],
                "science_victory_points": 16, "science_victory_points_needed": 25,
                "science_victory_points_per_turn": 3
            }))
            .unwrap(),
        );
        assert_eq!(choose(&state, &mut orders, &mut ours), None);
    }
}
