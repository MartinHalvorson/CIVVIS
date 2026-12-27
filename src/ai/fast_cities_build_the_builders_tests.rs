use super::*;
use crate::game::HostMenuEntry;
use std::sync::Arc;

#[test]
fn fast_cities_build_the_builders_is_opt_in() {
    assert!(!BasicAi::new().fast_cities_build_the_builders);
    crate::ai::advanced::test_support::opt_in_off_in_both_controllers(
        "fast-cities-build-the-builders",
        |ai| ai.fast_cities_build_the_builders_on(),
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

fn two_city_board() -> (Game, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 42_137, 300, 0, false);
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
    (g, core, baby)
}

#[test]
fn slow_baby_city_defers_builder_to_fast_core_city() {
    let (mut g, core, baby) = two_city_board();
    quote(&mut g, core, "unit:builder", 84.0, 3.0);
    quote(&mut g, baby, "unit:builder", 84.0, 29.0);

    let off = BasicAi::new();
    assert!(!off.slow_city_defers_builder(&g, 0, baby));

    let mut on = BasicAi::new();
    on.fast_cities_build_the_builders = true;
    assert!(on.slow_city_defers_builder(&g, 0, baby));
    assert!(!on.slow_city_defers_builder(&g, 0, core));
}

#[test]
fn invested_builder_and_fast_city_are_not_deferred() {
    let (mut g, core, baby) = two_city_board();
    quote(&mut g, core, "unit:builder", 84.0, 3.0);
    quote(&mut g, baby, "unit:builder", 84.0, 12.0);

    let mut on = BasicAi::new();
    on.fast_cities_build_the_builders = true;
    // 12 turns is within the 18-turn delegation threshold.
    assert!(!on.slow_city_defers_builder(&g, 0, baby));

    // Even at 30 turns, once production is already banked, do not abandon it.
    quote(&mut g, baby, "unit:builder", 84.0, 30.0);
    let item = Item::Unit {
        unit: crate::name!("builder"),
    };
    let key = Game::item_progress_key(&item);
    g.cities
        .get_mut(&baby)
        .unwrap()
        .production_progress
        .insert(key, 15.0);
    assert!(!on.slow_city_defers_builder(&g, 0, baby));
}
