use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

fn board() -> (Game, AdvancedAi, StrategicPlan, u32) {
    let mut g = Game::new(2, 24, 16, 21, 250, 0);
    g.players[0].civ = "Rome".to_string();
    let home = g.units[&g.player_unit_ids(0)[0]].pos;
    let city = g.found_city_for(0, home, None);
    g.cities
        .get_mut(&city)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), home);
    g.cities
        .get_mut(&city)
        .unwrap()
        .buildings
        .extend([crate::name!("library"), crate::name!("university")]);
    let missing = [
        "sanitation",
        "chemistry",
        "rocketry",
        "rifling",
        "refining",
        "steel",
        "combustion",
    ];
    g.players[0].techs = g
        .rules
        .techs
        .keys()
        .copied()
        .filter(|tech| !missing.contains(&tech.as_str()))
        .collect();
    g.players[0].research = None;
    for unit in g.player_unit_ids(0) {
        g.remove_unit(unit);
    }
    for _ in 0..2 {
        g.spawn_test_unit("cuirassier", 0, home);
    }
    g.world_era = 6;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: 0,
        rush: false,
    };
    (g, ai, plan, city)
}
