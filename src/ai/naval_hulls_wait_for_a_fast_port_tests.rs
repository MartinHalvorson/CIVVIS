use super::*;
use crate::game::HostMenuEntry;
use std::sync::Arc;

#[test]
fn naval_hulls_wait_for_a_fast_port_is_opt_in() {
    assert!(!BasicAi::new().naval_hulls_wait_for_a_fast_port);
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "naval-hulls-wait-for-a-fast-port",
        |ai| ai.naval_hulls_wait_for_a_fast_port_on(),
    );
}

fn quote(g: &mut Game, city: u32, item: &str, cost: f64, turns: f64) {
    Arc::make_mut(&mut g.host_buildable)
        .entry(city)
        .or_default()
        .insert(
            item.to_owned(),
            HostMenuEntry {
                cost: Some(cost),
                turns: Some(turns),
            },
        );
}

fn two_port_board() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 26, 22, 202612270325, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    // Paint a strip of coast/ocean so both cities have open water.
    for x in 4..18 {
        for y in 9..13 {
            if let Some(tile) = g.map.tiles.get_mut(&(x, y)) {
                tile.terrain = if y == 9 {
                    crate::name!("coast")
                } else {
                    crate::name!("ocean")
                };
            }
        }
    }
    let slow = g.found_city_for(0, (6, 8), None);
    let fast = g.found_city_for(0, (14, 8), None);
    g.cities.get_mut(&slow).unwrap().queue.clear();
    g.cities.get_mut(&fast).unwrap().queue.clear();
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 20.0);
    g.players[0]
        .strategic_resources
        .insert(crate::name!("oil"), 20.0);
    (g, slow, fast)
}

#[test]
fn slow_town_defers_long_peacetime_hull_and_delegates_to_fast_port() {
    let (mut g, slow, fast) = two_port_board();
    // Keep only Caravel's tech chain so Caravel is not obsoleted by Ironclad/Destroyer.
    g.players[0].techs = [
        crate::name!("sailing"),
        crate::name!("shipbuilding"),
        crate::name!("cartography"),
    ]
    .into_iter()
    .collect();
    let hull = crate::name!("caravel");
    quote(&mut g, slow, "unit:caravel", 160.0, 36.0);
    quote(&mut g, fast, "unit:caravel", 160.0, 8.0);

    let mut off = BasicAi::new();
    off.open_water_navy = true;
    assert!(!off.slow_port_defers_naval_hull(&g, 0, slow, hull));

    let mut on = BasicAi::new();
    on.open_water_navy = true;
    on.naval_hulls_wait_for_a_fast_port = true;
    assert!(on.slow_port_defers_naval_hull(&g, 0, slow, hull));
    assert!(!on.slow_port_defers_naval_hull(&g, 0, fast, hull));

    // Even at 12 turns (< 16 peace limit), slow defers when fast builds in 7 turns.
    quote(&mut g, slow, "unit:caravel", 160.0, 12.0);
    quote(&mut g, fast, "unit:caravel", 160.0, 7.0);
    assert!(on.slow_port_defers_naval_hull(&g, 0, slow, hull));

    // Already-invested hulls are never deferred.
    g.cities
        .get_mut(&slow)
        .unwrap()
        .production_progress
        .insert("unit:caravel".to_owned(), 40.0);
    assert!(!on.slow_port_defers_naval_hull(&g, 0, slow, hull));
}

#[test]
fn peacetime_or_aircraft_free_empire_skips_aircraft_carrier() {
    let (mut g, slow, _fast) = two_port_board();
    // Strip late strategic resources so aircraft_carrier would otherwise compete.
    g.players[0].strategic_resources.clear();
    let mut on = BasicAi::new();
    on.open_water_navy = true;
    on.naval_hulls_wait_for_a_fast_port = true;

    assert!(on.fast_port_skips_carrier(&g, 0, false, 0));
    assert!(on.fast_port_skips_carrier(&g, 0, true, 0));
    assert_ne!(
        on.best_naval_unit(&g, 0, slow),
        Some(crate::name!("aircraft_carrier"))
    );

    // At major war with an aircraft and zero carriers, carrier becomes legal again.
    g.at_war.insert((0, 1));
    assert!(!on.fast_port_skips_carrier(&g, 0, true, 0));
    assert!(on.fast_port_skips_carrier(&g, 0, false, 0));
    assert!(on.fast_port_skips_carrier(&g, 0, true, 1));
}
