//! Research priority and context regressions for the first-capital army.
use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

fn fixture(on: bool) -> (Game, AdvancedAi, StrategicPlan) {
    let mut g = Game::new_full(2, 48, 30, 50_580, 250, 0, true);
    g.players[0].civ = "Macedon".to_string();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    for pos in [(8, 8), (8, 16), (14, 16)] {
        g.found_city_for(0, pos, None);
    }
    g.found_city_for(1, (22, 8), None);
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    g.players[0].techs.extend([
        crate::name!("mining"),
        crate::name!("masonry"),
        crate::name!("animal_husbandry"),
        crate::name!("archery"),
    ]);
    g.players[0].research = None;
    g.game_speed = crate::setup::GameSpeed::Online;
    g.turn = 25;
    g.current = 0;
    g.at_war.clear();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.skip_opening_book();
    // The prior stepping stone has ended, as Nalanda did when its suzerain appeared.
    ai.city_state_stone_named = true;
    if on {
        ai.enable_research_follows_the_first_capital();
    }
    ai.maintain_conquest_opening();
    assert!(ai.conquest_opening.is_some());
    assert!(ai.city_state_stone_research_goal(&g, 0).is_none());
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 3,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, ai, plan)
}

#[test]
fn research_follows_the_first_capital_defaults_off_in_both_controllers() {
    opt_in_off_in_both_controllers("research-follows-the-first-capital", |ai| {
        ai.research_follows_the_first_capital
    });
}

#[test]
fn the_named_capital_keeps_the_unique_melee_beeline_after_the_stone_ends() {
    for on in [false, true] {
        let (mut g, ai, plan) = fixture(on);
        ai.advanced_research(&mut g, 0, &plan);
        assert_eq!(
            g.players[0].research.as_deref(),
            Some(if on { "bronze_working" } else { "pottery" })
        );
    }
}

#[test]
fn the_breakers_technology_still_precedes_the_melee_line() {
    let (mut g, ai, plan) = fixture(true);
    g.players[0].techs.remove(&crate::name!("masonry"));
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("masonry"));
}

#[test]
fn a_technology_already_in_flight_finishes() {
    let (mut g, ai, plan) = fixture(true);
    g.players[0].research = Some("sailing".to_string());
    ai.advanced_research(&mut g, 0, &plan);
    assert_eq!(g.players[0].research.as_deref(), Some("sailing"));
}
