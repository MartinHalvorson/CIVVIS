use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// A Science seat at war with Cuirassiers whose Tank waits on Combustion, and
/// Rocketry two steps away (Sanitation, then Chemistry, then Rocketry).
fn board() -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new(2, 24, 16, 21, 250, 0);
    g.players[0].civ = "Rome".to_string();
    g.players[1].civ = "Brazil".to_string();
    let home = g.units[&g.player_unit_ids(0)[0]].pos;
    g.found_city_for(0, home, None);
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
    for _ in 0..3 {
        g.spawn_test_unit("cuirassier", 0, home);
    }
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.world_era = 6;
    g.turn = 140;
    let ai = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 1,
        assessed_turn: 0,
        rush: false,
    };
    (g, ai, plan)
}

fn land(g: &mut Game) {
    g.players[1]
        .science_projects
        .insert("launch_earth_satellite".to_string());
}

fn researched(ai: &mut AdvancedAi, g: &mut Game, plan: &StrategicPlan) -> String {
    g.players[0].research = None;
    ai.advanced_research(g, 0, plan);
    g.players[0]
        .research
        .as_deref()
        .unwrap_or_default()
        .to_string()
}
