//! Team counterattacks against a single opposing side.

use super::*;
use crate::hex::offset_to_axial as at;

fn board() -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(4, 48, 28, 735_003, 500, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    g.current = 0;
    g.turn = 170;
    g.found_city_for(0, at(7, 10), None);
    g.found_city_for(0, at(7, 16), None);
    g.found_city_for(1, at(30, 10), None);
    let target = g.found_city_for(2, at(14, 10), None);
    g.found_city_for(3, at(3, 10), None);
    for (p, team) in [0, 1, 1, 0].into_iter().enumerate() {
        g.players[p].team = Some(team);
        if p != 0 {
            g.record_contact(0, p);
        }
    }
    g.at_war.extend([(0, 1), (0, 2), (1, 3), (2, 3)]);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[0].techs.extend(
        g.rules.tech_ancestors[AIR_SURGE_GOAL_TECH]
            .iter()
            .map(|k| Name::new(k)),
    );
    g.players[0].techs.insert(Name::new(AIR_SURGE_GOAL_TECH));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("aluminum"), 400.0);
    g.players[0].gold = 10000.0;
    for row in [10, 16] {
        g.spawn_test_unit("bomber", 0, at(7, row));
        g.spawn_test_unit("cuirassier", 0, at(8, row));
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_adaptive_early_victory();
    ai.enable_air_surge_2();
    (g, ai, target)
}

#[cfg(any())]
fn a_team_declaration_opens_one_reachable_counter_without_a_new_war() {
    let (g, mut ai, near) = board();
    assert!(ai.air_surge_open(&g, 0));
    ai.maintain_air_surge(&g, 0);
    let plan = ai.air_surge_plan.as_ref().expect("a reachable counter");
    assert_eq!((plan.target_player, plan.objective_city), (2, near));
    assert!(plan.opened_at_war);
    assert_eq!(plan.phase, AirSurgePhase::Exploit);
    assert!(plan.declared_turn.is_none());
}

#[cfg(any())]
fn separate_wars_and_other_victory_plans_keep_the_two_front_limit() {
    let (g, ai, _) = board();
    for reason in [
        "two teams",
        "no team",
        "no partner",
        "science",
        "forced",
        "off",
    ] {
        let (mut g, mut ai) = (g.clone(), ai.clone());
        match reason {
            "two teams" => g.players[2].team = Some(2),
            "no team" => g.players[2].team = None,
            "no partner" => g.players[3].alive = false,
            "science" => ai.retarget(VictoryTarget::Science),
            "forced" => ai.forced_target_player = Some(1),
            "off" => ai.disable_adaptive_early_victory(),
            _ => unreachable!(),
        }
        assert!(!ai.air_surge_open(&g, 0), "{reason}");
    }
}

#[cfg(any())]
fn taking_the_first_city_keeps_the_wing_on_the_same_opposing_team() {
    let (mut g, mut ai, near) = board();
    // Its capture puts the next front in range of a forward base.
    g.found_city_for(1, at(22, 10), None);
    ai.maintain_air_surge(&g, 0);
    let first = ai.air_surge_plan.as_ref().unwrap();
    assert_eq!(first.objective_city, near);
    let started = first.appointed_turn;
    g.turn += 1;
    g.cities.get_mut(&near).unwrap().owner = 0;
    ai.maintain_air_surge(&g, 0);
    let next = ai.air_surge_plan.as_ref().expect("a second reachable city");
    assert_eq!(next.target_player, 1);
    assert!(next.opened_at_war);
    assert_eq!(next.appointed_turn, started);
    assert_eq!(ai.air_surge_census.objectives_captured, 1);
}

#[cfg(any())]
fn an_unseen_reachable_city_does_not_give_the_wing_a_team_objective() {
    let (mut g, ai, near) = board();
    g.players[0].explored.remove(&g.cities[&near].pos);
    assert!(ai.choose_air_surge(&g, 0).is_none());
}

#[cfg(any())]
fn an_early_team_war_needs_the_metal_before_it_can_divert_research() {
    let (mut g, ai, _) = board();
    g.players[0].techs.remove(&Name::new(AIR_SURGE_GOAL_TECH));
    let stock = crate::name!("aluminum");
    g.players[0].strategic_resources.insert(stock, 0.0);
    for uid in g.player_unit_ids(0) {
        if AdvancedAi::air_surge_is_bomber(&g, g.units[&uid].kind) {
            g.remove_unit(uid);
        }
    }
    // These newly founded cities have negligible Science and Production.
    // Isolate the resource check from the independent endgame reserve.
    g.max_turns = 5_000;
    assert!(ai.air_surge_affordable(&g, 0));
    assert!(ai.air_wing_bomber_goal(&g, 0) < AIR_SURGE_LAUNCH_BOMBERS);
    assert!(!ai.air_surge_open(&g, 0));
    g.players[0].strategic_resources.insert(stock, 400.0);
    assert!(ai.air_wing_bomber_goal(&g, 0) >= AIR_SURGE_LAUNCH_BOMBERS);
    assert!(ai.air_surge_open(&g, 0));
    g.players[0].strategic_resources.insert(stock, 0.0);
    g.players[0].techs.insert(Name::new(AIR_SURGE_GOAL_TECH));
    assert!(ai.air_surge_open(&g, 0));
}
