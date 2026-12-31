//! Whose Liang goes round, by which titles, and what she leaves behind.

use super::*;
use crate::setup::BaseRuleset;

/// Ten majors on grass; two cities of ours, the second the larger.
fn table() -> (Game, u32, u32) {
    let mut options = crate::game::GameOptions::new(10, 76, 48, 713_019, 250, 0);
    options.barbarians = false;
    options.base_ruleset = BaseRuleset::CplPractice;
    let mut g = Game::new_with(options);
    for unit in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(unit);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        (tile.feature, tile.resource) = (None, None);
        (tile.improvement, tile.wonder) = (None, None);
    }
    let small = g.found_city_for(0, (5, 4), None);
    let large = g.found_city_for(0, (5, 9), None);
    g.cities.get_mut(&small).unwrap().pop = 4;
    g.cities.get_mut(&large).unwrap().pop = 7;
    let player = &mut g.players[0];
    player.civ = "Rome".to_string();
    player.civics.insert(crate::name!("games_recreation"));
    (player.counters).insert("district_governor_titles".to_string(), 3);
    (player.counters).insert("exp_liang".to_string(), 1);
    g.current = 0;
    g.turn = 60;
    g.board_written();
    (g, small, large)
}

fn magnus_has_his_title(g: &mut Game) {
    let titles = ["industrialist"];
    let state = crate::game::GovernorState {
        city: None,
        assigned_turn: 0,
        disabled_until: 0,
        promotions: titles.map(String::from).into_iter().collect(),
    };
    (g.players[0].governor_roster).insert("magnus".to_string(), state);
}

fn seat(g: &Game) -> Option<u32> {
    g.players[0].governor_roster.get("liang")?.city
}

#[test]
fn she_lays_a_park_in_the_largest_city_and_moves_on() {
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let (mut g, small, large) = table();
    assert!(!ai.park_title(&mut g, 0), "Magnus comes first");
    magnus_has_his_title(&mut g);
    g.players[0]
        .counters
        .insert("district_governor_titles".to_string(), 6);
    for _ in 0..3 {
        assert!(ai.park_title(&mut g, 0));
    }
    assert!(!ai.park_title(&mut g, 0), "three titles and no more");
    assert_eq!(seat(&g), Some(large));
    ai.park_round(&mut g, 0);
    assert_eq!(seat(&g), Some(large), "she stays until the Park stands");

    let ground = AdvancedAi::park_ground(&g, large).unwrap();
    let builder = g.spawn_unit("builder", 0, ground);
    g.turn += 6;
    let mut ai = ai;
    assert_eq!(ai.park_builder_step(&mut g, 0, builder), Some(true));
    let laid = g.map.tiles[&ground].improvement;
    assert_eq!(laid, Some(crate::name!("city_park")));
    ai.park_round(&mut g, 0);
    assert_eq!(seat(&g), Some(small));
}

#[test]
fn a_seat_without_the_coin_or_on_culture_leaves_her_out() {
    let (mut g, ..) = table();
    magnus_has_his_title(&mut g);
    let culture = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(!culture.park_title(&mut g, 0));
    g.players[0].counters.remove("exp_liang");
    let science = AdvancedAi::targeting(VictoryTarget::Science);
    assert!(!science.park_title(&mut g, 0));
}

#[test]
fn by_the_second_coin_she_comes_before_magnus() {
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let (mut g, _, large) = table();
    assert!(!ai.park_title(&mut g, 0));
    (g.players[0].counters).insert("exp_liang_first".to_string(), 1);
    assert!(ai.park_title(&mut g, 0));
    assert_eq!(seat(&g), Some(large));
}

/// A Builder lays nothing over a Farm, so the Farm goes first and the Park follows on the
/// Builder's next turn, for one charge.
#[test]
fn a_farm_on_the_only_flat_ground_makes_way_for_the_park() {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    let (mut g, _, large) = table();
    magnus_has_his_title(&mut g);
    (g.players[0].counters).insert("district_governor_titles".to_string(), 6);
    for _ in 0..3 {
        assert!(ai.park_title(&mut g, 0));
    }
    for pos in g.cities[&large].owned_tiles.clone() {
        if pos != g.cities[&large].pos {
            g.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("farm"));
        }
    }
    let ground = AdvancedAi::park_ground(&g, large).unwrap();
    let builder = g.spawn_unit("builder", 0, ground);
    let charges = g.units[&builder].charges;
    g.turn += 6;
    assert_eq!(ai.park_builder_step(&mut g, 0, builder), Some(true));
    assert_eq!(g.map.tiles[&ground].improvement, None);
    let unit = g.units.get_mut(&builder).unwrap();
    (unit.moves_left, unit.acted) = (2.0, false);
    assert_eq!(ai.park_builder_step(&mut g, 0, builder), Some(true));
    let laid = g.map.tiles[&ground].improvement;
    assert_eq!(laid, Some(crate::name!("city_park")));
    let left = g.units.get(&builder).map_or(0, |unit| unit.charges);
    assert_eq!(charges - left, 1);
}
