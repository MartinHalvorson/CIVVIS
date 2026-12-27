//! Unit tests for Wonder Engineer recognition (all 5 wonder-production /
//! wonder-purchase Engineers), non-idle queue pausing, and preserving Engineer
//! Wonders through `strategic_production` rescoring.

use super::*;
use crate::game::LiveGreatPersonActivationNeed;

fn wonder_engineer_board(individual: &str) -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 94_307, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.at_war.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("desert");
        tile.feature = None;
        tile.hills = false;
        tile.river_edges = [false; 6];
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.wonder = None;
        tile.owner_city = None;
    }
    g.current = 0;
    let founder = g.spawn_test_unit("settler", 0, (10, 8));
    g.apply(0, &Action::FoundCity { unit: founder }).unwrap();
    let cid = g.player_city_ids(0)[0];
    let techs: Vec<Name> = g.rules.techs.keys().cloned().collect();
    let civics: Vec<Name> = g.rules.civics.keys().cloned().collect();
    g.players[0].techs.extend(techs);
    g.players[0].civics.extend(civics);
    g.players[0].gold = 2000.0;
    g.players[0].gold_per_turn = 40.0;
    g.cities.get_mut(&cid).unwrap().pop = 6;
    g.players[0]
        .live_great_person_activation_needs
        .push(LiveGreatPersonActivationNeed {
            kind: "engineer".into(),
            individual: Some(individual.into()),
            required_district: None,
            ..Default::default()
        });
    (g, cid)
}

#[test]
fn all_five_wonder_engineers_are_recognized_and_pause_deferrable_buildings() {
    for name in [
        "imhotep",
        "isidore_of_miletus",
        "filippo_brunelleschi",
        "gustave_eiffel",
        "shah_jahan",
    ] {
        let (mut g, cid) = wonder_engineer_board(name);
        let need = &g.players[0].live_great_person_activation_needs[0];
        assert!(
            BasicAi::is_wonder_engineer(&g, need),
            "{name} must be recognized as a Wonder Engineer"
        );
        // Even when the city is busy building an ordinary Granary (not idle),
        // the activation planner pauses it to start a Wonder rather than
        // stranding the Engineer for dozens of turns.
        g.cities.get_mut(&cid).unwrap().queue = vec![Item::Building {
            building: crate::name!("granary"),
        }];
        let ai = BasicAi::new();
        assert!(
            ai.prioritize_live_great_person_activation(&mut g, 0),
            "{name} should start a Wonder by pausing a deferrable building"
        );
        assert!(
            matches!(g.cities[&cid].queue.first(), Some(Item::Wonder { .. })),
            "{name} should queue a Wonder, not an Industrial Zone"
        );
    }
}

#[test]
fn live_wonder_engineer_wonder_survives_strategic_production_rescoring() {
    let (mut g, cid) = wonder_engineer_board("imhotep");
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.preempt_margin = 1.25;
    assert!(ai.base.prioritize_live_great_person_activation(&mut g, 0));
    let wonder = g.cities[&cid].queue[0].clone();
    assert!(matches!(wonder, Item::Wonder { .. }));
    assert_eq!(g.item_invested_production(cid, &wonder), 0.0);

    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    // Without live_gp_wonder_commitment, a Science seat with 0 buildings in
    // this city scored the Wonder at -10,000 and immediately replaced it with
    // a Campus or Granary on the exact same turn.
    ai.advanced_production(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&wonder),
        "Imhotep's newly queued Wonder must survive strategic_production rescoring"
    );
}

#[test]
fn legacy_frozen_rival_keeps_original_wonder_veto() {
    let (mut g, cid) = wonder_engineer_board("imhotep");
    let mut legacy = AdvancedAi::targeting(VictoryTarget::Science);
    legacy.rival_rules_frozen = true;
    legacy.preempt_margin = 1.25;
    assert!(legacy
        .base
        .prioritize_live_great_person_activation(&mut g, 0));
    let wonder = g.cities[&cid].queue[0].clone();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    legacy.advanced_production(&mut g, 0, &plan);
    assert_ne!(
        g.cities[&cid].queue.first(),
        Some(&wonder),
        "frozen rival chairs preserve legacy wonder scoring"
    );
}
