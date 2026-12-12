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
    opt_in_off_in_both_controllers("science-seat-appoints-pingala-first", |ai| {
        ai.science_seat_appoints_pingala_first
    });
}

#[test]
fn opening_titles_reach_researcher_then_return_to_the_expansion_roster() {
    let (mut g, plan) = opening(GrandStrategy::Expansion);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_science_seat_appoints_pingala_first();
    ai.strategic_governors(&mut g, 0, &plan);
    assert!(g.players[0].governor_roster.contains_key("pingala"));
    assert_eq!(
        ai.governor_title_strategy(&g, 0, plan.strategy),
        GrandStrategy::Expansion
    );
    g.players[0].civics.insert(crate::name!("early_empire"));
    ai.strategic_governors(&mut g, 0, &plan);
    let pingala = &g.players[0].governor_roster["pingala"];
    assert!(pingala.promotions.contains("researcher"));
    assert_eq!(pingala.promotions.len(), 1);
}

#[test]
fn the_opening_respects_the_target_lobby_and_recovery() {
    use GrandStrategy::{Expansion, Recovery};
    use VictoryTarget::{Culture, Science};
    for (target, strategy, enabled, science_victory, expected) in [
        (Science, Expansion, false, true, "magnus"),
        (Science, Expansion, true, false, "magnus"),
        (Culture, Expansion, true, true, "magnus"),
        (Science, Recovery, true, true, "victor"),
    ] {
        let (mut g, plan) = opening(strategy);
        g.victory_conditions.science = science_victory;
        let mut ai = AdvancedAi::targeting(target);
        if enabled {
            ai.enable_science_seat_appoints_pingala_first();
        }
        ai.strategic_governors(&mut g, 0, &plan);
        assert!(g.players[0].governor_roster.contains_key(expected));
    }
}
