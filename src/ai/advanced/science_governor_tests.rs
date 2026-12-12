use super::test_support::opt_in_off_in_both_controllers;
use super::*;

fn opening(strategy: GrandStrategy) -> (Game, StrategicPlan) {
    let mut g = Game::new_full(2, 32, 20, 9157, 250, 0, false);
    let home = g.units[&g.player_unit_ids(0)[0]].pos;
    g.found_city_for(0, home, None);
    g.players[0].civics.insert(crate::name!("state_workforce"));
    let plan = StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, plan)
}

#[test]
fn ships_off() {
    opt_in_off_in_both_controllers("science-pingala-after-provision", |ai| {
        ai.science_pingala_after_provision
    });
}

fn provision_opening() -> (Game, StrategicPlan) {
    let (mut g, plan) = opening(GrandStrategy::Expansion);
    g.found_city_for(0, (10, 10), None);
    g.players[0].civics.insert(crate::name!("early_empire"));
    AdvancedAi::targeting(VictoryTarget::Science).strategic_governors(&mut g, 0, &plan);
    assert!(g.players[0].governor_roster["magnus"]
        .promotions
        .contains("provision"));
    (g, plan)
}

#[test]
fn the_next_two_titles_reach_researcher_before_surplus_logistics() {
    let (mut g, plan) = provision_opening();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_pingala_after_provision();
    // Cross an assessment boundary and spend both saved titles at once.
    g.players[0]
        .counters
        .insert("district_governor_titles".into(), 2);
    ai.strategic_governors(&mut g, 0, &plan);
    let roster = &g.players[0].governor_roster;
    assert!(roster["pingala"].promotions.contains("researcher"));
    assert_eq!(roster["magnus"].promotions.len(), 1);
    g.players[0]
        .counters
        .insert("district_governor_titles".into(), 3);
    ai.strategic_governors(&mut g, 0, &plan);
    assert!(g.players[0].governor_roster["magnus"]
        .promotions
        .contains("surplus_logistics"));
}

#[test]
fn keeps_the_incumbent_for_other_targets_disabled_victories_and_emergencies() {
    use GrandStrategy::{Expansion, Recovery};
    use VictoryTarget::{Culture, Science};
    for (target, strategy, enabled, science_victory) in [
        (Science, Expansion, false, true),
        (Science, Expansion, true, false),
        (Culture, Expansion, true, true),
        (Science, Recovery, true, true),
    ] {
        let (mut g, mut plan) = provision_opening();
        plan.strategy = strategy;
        g.victory_conditions.science = science_victory;
        g.players[0]
            .counters
            .insert("district_governor_titles".into(), 1);
        let mut ai = AdvancedAi::targeting(target);
        if enabled {
            ai.enable_science_pingala_after_provision();
        }
        ai.strategic_governors(&mut g, 0, &plan);
        assert!(g.players[0].governor_roster["magnus"]
            .promotions
            .contains("surplus_logistics"));
    }
}
