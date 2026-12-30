//! Keep a managed Production focus across the gap between space builds.
//! The city can finish its Satellite before the turn opens. Releasing the
//! governor here and asking for it back after starting the Moon Landing
//! moved citizens twice in one turn on a recorded board.

use super::{citizen_growth, Order, StateSnapshot};
use civvis::mirror::StateCity;

fn ready(city: &StateCity) -> bool {
    city.producing.is_none()
        && city.producing_hash == Some(0)
        && city.production_focus_managed == Some(true)
        && city.production_favored == Some(true)
        && city.production_disfavored == Some(false)
        && city.food_favored == Some(false)
        && city.food_disfavored == Some(false)
        && city.food_focus_managed == Some(false)
        && city.food_focus_release_blocked == Some(false)
        && city.food_surplus.is_finite()
        && city.food_surplus >= citizen_growth::SPACE_CITY_MIN_FOOD
        && city.damage == 0.0
}

fn starts_space_build(orders: &[Order], id: i64) -> bool {
    let mut launch = false;
    let mut focus = false;
    for order in orders.iter().filter(|o| o.subject == Some(id)) {
        match order.kind {
            "produce" if !launch && citizen_growth::is_space_build(order.verb.as_deref()) => {
                launch = true;
            }
            "city_focus" if !focus => focus = true,
            "produce" | "produce_next" | "city_focus" => return false,
            _ => {}
        }
    }
    launch
}

/// Check the surviving production order. A deferred build cannot protect an
/// idle queue. If the host rejects a launch or workers leave a food deficit,
/// CivvisProductionFocus.settleEndTurn still releases the preference.
pub(super) fn keep_for_launch(
    orders: &mut Vec<Order>,
    state: &StateSnapshot,
    enabled: bool,
) -> usize {
    if !enabled {
        return 0;
    }
    let before = orders.len();
    for index in (0..before).rev() {
        let order = &orders[index];
        if order.kind != "city_focus" || order.verb.as_deref() != Some("RELEASE_PRODUCTION") {
            continue;
        }
        let Some(id) = order.subject else { continue };
        if state.cities.iter().any(|c| c.id == id && ready(c)) && starts_space_build(orders, id) {
            orders.remove(index);
        }
    }
    before - orders.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CITY: i64 = 65536;
    const MOON: &str = "PROJECT_LAUNCH_MOON_LANDING";
    fn between_launches() -> StateSnapshot {
        StateSnapshot {
            turn: 190,
            cities: vec![StateCity {
                id: CITY,
                producing_hash: Some(0),
                production: 78.0,
                production_favored: Some(true),
                production_disfavored: Some(false),
                production_focus_managed: Some(true),
                food_favored: Some(false),
                food_disfavored: Some(false),
                food_focus_managed: Some(false),
                food_focus_release_blocked: Some(false),
                food_surplus: 4.0,
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn order(kind: &'static str, id: i64, verb: &str) -> Order {
        Order {
            kind,
            subject: Some(id),
            verb: Some(verb.into()),
            pos: None,
        }
    }

    fn release() -> Order {
        order("city_focus", CITY, "RELEASE_PRODUCTION")
    }

    #[test]
    fn satellite_to_moon_keeps_workers_and_the_rest_of_the_batch() {
        let mut state = between_launches();
        state.cities[0].food_surplus = citizen_growth::SPACE_CITY_MIN_FOOD;
        for build in citizen_growth::SPACE_BUILDS {
            let mut batch = vec![
                order("city_focus", CITY + 1, "RELEASE_PRODUCTION"),
                release(),
                order("produce", CITY, build),
                order("produce_next", CITY + 1, "UNIT_SETTLER"),
            ];
            let expected: Vec<_> = batch
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != 1)
                .map(|(_, o)| o.to_json())
                .collect();
            assert_eq!(keep_for_launch(&mut batch, &state, false), 0);
            assert_eq!(keep_for_launch(&mut batch, &state, true), 1, "{build}");
            assert_eq!(
                batch.iter().map(Order::to_json).collect::<Vec<_>>(),
                expected
            );
            assert_eq!(keep_for_launch(&mut batch, &state, true), 0);
        }
    }

    #[test]
    fn launch_cannot_override_a_food_or_ownership_guard() {
        for change in 0..15 {
            let mut state = between_launches();
            let c = &mut state.cities[0];
            match change {
                0 => c.food_surplus = -1.0,
                1 => c.food_surplus = 1.99,
                2 => c.food_surplus = f64::NAN,
                3 => c.food_surplus = f64::INFINITY,
                4 => c.damage = 1.0,
                5 => c.production_focus_managed = Some(false),
                6 => c.production_favored = None,
                7 => c.production_disfavored = Some(true),
                8 => c.food_favored = Some(true),
                9 => c.food_disfavored = None,
                10 => c.food_focus_managed = Some(true),
                11 => c.food_focus_release_blocked = Some(true),
                12 => c.producing = Some("UNIT_SETTLER".into()),
                13 => c.producing_hash = None,
                _ => c.producing_hash = Some(-1),
            }
            let mut batch = vec![release(), order("produce", CITY, MOON)];
            assert_eq!(
                keep_for_launch(&mut batch, &state, true),
                0,
                "case {change}"
            );
        }
    }

    #[test]
    fn requires_one_immediate_uncontested_launch_in_this_city() {
        let state = between_launches();
        let launch = || order("produce", CITY, MOON);
        for mut batch in [
            vec![release()],
            vec![release(), order("produce", CITY + 1, MOON)],
            vec![release(), order("produce_next", CITY, MOON)],
            vec![release(), order("produce", CITY, "UNIT_BUILDER")],
            vec![release(), launch(), launch()],
            vec![release(), order("produce_next", CITY, MOON), launch()],
            vec![release(), launch(), order("city_focus", CITY, "FAVOR_FOOD")],
            vec![order("city_focus", CITY, "RELEASE_FOOD"), launch()],
        ] {
            assert_eq!(keep_for_launch(&mut batch, &state, true), 0);
        }
    }
}
