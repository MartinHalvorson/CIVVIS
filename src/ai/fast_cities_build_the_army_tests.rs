use super::*;
use crate::game::HostMenuEntry;
use std::sync::Arc;

#[test]
fn fast_cities_build_the_army_is_opt_in() {
    assert!(!BasicAi::new().fast_cities_build_the_army);
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "fast-cities-build-the-army",
        |ai| ai.fast_cities_build_the_army_on(),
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

fn two_city_army_board() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 42_141, 300, 0, false);
    g.units.clear();
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    let core = g.found_city_for(0, (6, 8), None);
    let baby = g.found_city_for(0, (12, 8), None);
    g.cities.get_mut(&core).unwrap().queue.clear();
    g.cities.get_mut(&baby).unwrap().queue.clear();
    g.players[0].techs.insert(crate::name!("machinery"));
    (g, core, baby)
}

#[test]
fn slow_peaceful_satellite_defers_crossbowman_to_fast_core_city() {
    let (mut g, core, baby) = two_city_army_board();
    quote(&mut g, core, "UNIT_CROSSBOWMAN", 180.0, 6.0);
    quote(&mut g, baby, "UNIT_CROSSBOWMAN", 180.0, 45.0);
    let xbow = crate::name!("crossbowman");

    let off = BasicAi::new();
    assert!(!off.slow_city_defers_army_unit(&g, 0, baby, xbow, false));

    let mut on = BasicAi::new();
    on.fast_cities_build_the_army = true;
    assert!(on.slow_city_defers_army_unit(&g, 0, baby, xbow, false));
    assert!(!on.slow_city_defers_army_unit(&g, 0, core, xbow, false));
    // Emergencies and threatened cities never defer.
    assert!(!on.slow_city_defers_army_unit(&g, 0, baby, xbow, true));
    on.plan_threatened_city = Some(baby);
    assert!(!on.slow_city_defers_army_unit(&g, 0, baby, xbow, false));
}
