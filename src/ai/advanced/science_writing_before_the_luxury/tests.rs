use super::*;
use crate::ai::advanced::{GrandStrategy, StrategicPlan};
use crate::name::Name;

fn opening() -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new_full(2, 40, 24, 936012, 500, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    g.players[0].civ = "Korea".to_string();
    let capital = g.found_city_for(0, (6, 12), None);
    g.found_city_for(0, (12, 12), None);
    g.found_city_for(1, (25, 12), None);
    g.spawn_test_unit("warrior", 0, (6, 12));
    g.spawn_test_unit("archer", 0, (12, 12));
    g.spawn_test_unit("builder", 0, (6, 12));
    g.players[0]
        .techs
        .extend(["mining", "animal_husbandry", "archery", "pottery"].map(Name::new));
    let coffee = g.cities[&capital]
        .owned_tiles
        .iter()
        .copied()
        .find(|p| *p != g.cities[&capital].pos)
        .unwrap();
    g.map.tiles.get_mut(&coffee).unwrap().resource = Some(crate::name!("coffee"));
    g.at_war.clear();
    g.current = 0;
    g.turn = 24;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_connect_the_luxury();
    ai.enable_campus_unlock_every_lane();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan)
}

fn first_city_opening() -> (Game, AdvancedAi, StrategicPlan) {
    let (mut g, ai, plan) = opening();
    let second = g.player_city_ids(0)[1];
    g.cities.get_mut(&second).unwrap().owner = 1;
    (g, ai, plan)
}
