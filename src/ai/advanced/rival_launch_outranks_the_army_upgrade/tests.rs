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

#[cfg(any())]
fn ships_off() {
    opt_in_off_in_both_controllers("rival-launch-outranks-the-army-upgrade", |ai| {
        ai.rival_launch_outranks_the_army_upgrade
    });
}

#[cfg(any())]
fn a_rival_launch_takes_the_slot_from_the_tank_path_through_recovery() {
    let (mut g, mut ai, mut plan) = board();
    land(&mut g);
    // Off: the live behaviour, the standing army's Combustion chain first.
    assert_eq!(
        ai.wartime_modernization_tech(&g, 0).as_deref(),
        Some("combustion")
    );
    let off = researched(&mut ai, &mut g, &plan);
    assert!(
        ai.tech_leads_to(&g, &off, "combustion") && !ai.tech_leads_to(&g, &off, "rocketry"),
        "off researches {off}"
    );
    ai.enable_rival_launch_outranks_the_army_upgrade();
    for strategy in [GrandStrategy::Science, GrandStrategy::Recovery] {
        plan.strategy = strategy;
        assert_eq!(researched(&mut ai, &mut g, &plan), "sanitation");
    }
    for tech in ["sanitation", "chemistry"] {
        g.players[0].techs.insert(Name::new(tech));
        let next = researched(&mut ai, &mut g, &plan);
        assert!(
            ai.tech_leads_to(&g, &next, "rocketry"),
            "after {tech}: {next}"
        );
    }
    g.players[0].techs.insert(crate::name!("rocketry"));
    assert_eq!(ai.rival_launch_rocketry_goal(&g, 0), None);
    let after = researched(&mut ai, &mut g, &plan);
    assert!(
        ai.tech_leads_to(&g, &after, "combustion"),
        "with Rocketry known the modernization resumes: {after}"
    );
}

#[cfg(any())]
fn no_landed_launch_or_another_lane_keeps_the_modernization() {
    let (mut g, mut ai, plan) = board();
    ai.enable_rival_launch_outranks_the_army_upgrade();
    assert_eq!(ai.rival_launch_rocketry_goal(&g, 0), None);
    let none = researched(&mut ai, &mut g, &plan);
    assert!(
        ai.tech_leads_to(&g, &none, "combustion"),
        "no rival launch, the modernization keeps the slot: {none}"
    );
    land(&mut g);
    assert_eq!(ai.rival_launch_rocketry_goal(&g, 0), Some("rocketry"));
    assert_eq!(AdvancedAi::rival_launch_leader(&g, 0), Some((1, 1)));
    g.victory_conditions.science = false;
    assert_eq!(ai.rival_launch_rocketry_goal(&g, 0), None);
    g.victory_conditions.science = true;
    ai.retarget(VictoryTarget::Culture);
    assert_eq!(ai.rival_launch_rocketry_goal(&g, 0), None);
}
