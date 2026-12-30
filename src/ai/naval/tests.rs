use super::*;
use crate::game::HostMenuEntry;
use std::sync::Arc;

fn native_port() -> (Game, BasicAi, u32) {
    let mut g = Game::new_full(2, 26, 22, 202612031142, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    let city = g.found_city_for(0, (6, 8), None);
    g.map.tiles.get_mut(&(6, 9)).unwrap().terrain = crate::name!("coast");
    g.cities.get_mut(&city).unwrap().queue.clear();
    g.players[0].techs = g.rules.techs.keys().copied().collect();
    g.players[0]
        .strategic_resources
        .insert(crate::name!("coal"), 20.0);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[1]
        .observed_diplomatic_state
        .insert(0, "UNFRIENDLY".to_owned());
    g.game_speed = crate::setup::GameSpeed::Online;
    let victories = &mut g.victory_conditions;
    victories.domination = true;
    victories.score = true;
    victories.science = false;
    victories.culture = false;
    victories.religious = false;
    victories.diplomatic = false;
    Arc::make_mut(&mut g.host_observed).extend([(6, 8), (6, 9)]);
    Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(city, 0);
    Arc::make_mut(&mut g.observed_military_power).extend([(0, 517.0), (1, 1795.0)]);
    quote(&mut g, city, "unit:ironclad", 190.0, 53.0);
    quote(&mut g, city, "building:walls", 40.0, 11.0);
    let mut ai = BasicAi::new();
    ai.open_water_navy = true;
    (g, ai, city)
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

#[test]
fn unwalled_native_port_leaves_a_slow_unstarted_hull_off_the_peacetime_menu() {
    let (mut g, ai, city) = native_port();
    let hull = crate::name!("ironclad");
    assert!(g.can_produce(0, city, &Item::Unit { unit: hull }));
    assert!(ai.native_unwalled_port_defers_slow_hull(&g, 0, city, hull));
    g.spawn_unit("frigate", 1, (6, 9));
    assert!(ai.native_unwalled_port_defers_slow_hull(&g, 0, city, hull));
    assert_ne!(ai.best_naval_unit(&g, 0, city), Some(hull));

    quote(&mut g, city, "unit:ironclad", 190.0, 10.0);
    assert!(!ai.native_unwalled_port_defers_slow_hull(&g, 0, city, hull));
    assert_eq!(ai.best_naval_unit(&g, 0, city), Some(hull));
}

#[test]
fn paid_work_a_walled_town_active_war_and_peaceful_relations_keep_the_hull() {
    let hull = crate::name!("ironclad");
    for what in [
        "walled",
        "paid",
        "naval_war",
        "friendly",
        "no_quote",
        "modeled",
    ] {
        let (mut g, ai, city) = native_port();
        match what {
            "walled" => {
                Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(city, 100);
            }
            "paid" => {
                g.cities
                    .get_mut(&city)
                    .unwrap()
                    .production_progress
                    .insert("unit:ironclad".to_owned(), 70.0);
            }
            "naval_war" => {
                g.at_war.insert((0, 1));
            }
            "friendly" => {
                g.players[1]
                    .observed_diplomatic_state
                    .insert(0, "FRIENDLY".to_owned());
            }
            "no_quote" => {
                Arc::make_mut(&mut g.host_buildable)
                    .get_mut(&city)
                    .unwrap()
                    .remove("building:walls");
            }
            "modeled" => g.host_observed = Arc::default(),
            _ => unreachable!(),
        }
        assert!(
            !ai.native_unwalled_port_defers_slow_hull(&g, 0, city, hull),
            "{what}"
        );
    }
}

#[test]
fn pooled_waterway_charts_reuses_same_board_and_invalidates_on_explore_or_tile_change() {
    let mut g = Game::new_full(2, 20, 14, 20261230, 120, 0, false);
    g.units.clear();
    g.players[0].explored.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
    }
    let sea_tiles = [(4, 5), (5, 5), (6, 5), (7, 5), (8, 5)];
    for pos in sea_tiles {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("coast");
    }
    // Unexplored 5-tile open coast: chartable across separate WaterwayCharts instances.
    assert!(WaterwayCharts::new(&g, 0).can_chart_from(&g, [(4, 5)]));
    let first_gen = {
        let mut c = WaterwayCharts::new(&g, 0);
        assert!(c.can_chart_from(&g, [(8, 5)]));
        c.active_comp_gen
    };
    let reused_gen = {
        let mut c = WaterwayCharts::new(&g, 0);
        assert!(c.can_chart_from(&g, [(6, 5)]));
        c.active_comp_gen
    };
    assert_eq!(
        first_gen, reused_gen,
        "unchanged board and explored set should reuse the cached component generation"
    );

    // Exploring all 5 sea tiles must invalidate the stamp and report false.
    g.players[0].explored.extend(sea_tiles);
    let after_explore_gen = {
        let mut c = WaterwayCharts::new(&g, 0);
        assert!(!c.can_chart_from(&g, [(4, 5)]));
        c.active_comp_gen
    };
    assert_ne!(reused_gen, after_explore_gen);
    assert!(!WaterwayCharts::new(&g, 0).can_chart_from(&g, [(8, 5)]));

    // Opening an adjacent unexplored coast tile must invalidate via TileGridWeak and report true.
    g.map.tiles.get_mut(&(9, 5)).unwrap().terrain = crate::name!("coast");
    assert!(WaterwayCharts::new(&g, 0).can_chart_from(&g, [(4, 5)]));
}
