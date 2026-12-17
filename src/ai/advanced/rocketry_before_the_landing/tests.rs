use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// A Science seat at war with Cuirassiers whose Tank waits on Combustion
/// (`missing` beyond the Rocketry chain), in the Industrial era, with no
/// rival landing and no rival pad. The rival knows every technology.
fn board(missing_army: &[&str]) -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new(2, 24, 16, 21, 250, 0);
    g.players[0].civ = "Rome".to_string();
    g.players[1].civ = "Brazil".to_string();
    let home = g.units[&g.player_unit_ids(0)[0]].pos;
    g.found_city_for(0, home, None);
    let mut missing = vec!["sanitation", "chemistry", "rocketry"];
    missing.extend_from_slice(missing_army);
    g.players[0].techs = g
        .rules
        .techs
        .keys()
        .copied()
        .filter(|tech| !missing.contains(&tech.as_str()))
        .collect();
    g.players[1].techs = g.rules.techs.keys().copied().collect();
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
    g.world_era = 5;
    g.turn = 120;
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

const TANK_CHAIN: [&str; 4] = ["rifling", "refining", "steel", "combustion"];

fn researched(ai: &mut AdvancedAi, g: &mut Game, plan: &StrategicPlan) -> String {
    g.players[0].research = None;
    ai.advanced_research(g, 0, plan);
    g.players[0]
        .research
        .as_deref()
        .unwrap_or_default()
        .to_string()
}

/// Seat 1's public technology count, as a live board reports it.
fn public_techs(g: &mut Game, seat: usize, techs: usize) {
    Arc::make_mut(&mut g.observed_public_empire_stats)
        .entry(seat)
        .or_default()
        .techs = Some(techs);
}

#[test]
fn the_bombers_yield_only_their_advanced_flight_slot() {
    let flight = super::super::air_surge::AIR_SURGE_GOAL_TECH;
    assert!(AdvancedAi::rocketry_outranks_the_air_goal(
        Some("rocketry"),
        (None, Some(flight))
    ));
    // Off (no goal), another air step, or a ground recovery hand-off keep it.
    assert!(!AdvancedAi::rocketry_outranks_the_air_goal(
        None,
        (None, Some(flight))
    ));
    assert!(!AdvancedAi::rocketry_outranks_the_air_goal(
        Some("rocketry"),
        (None, Some("industrialization"))
    ));
    assert!(!AdvancedAi::rocketry_outranks_the_air_goal(
        Some("rocketry"),
        (Some(crate::name!("ballistics")), Some("ballistics"))
    ));
}
