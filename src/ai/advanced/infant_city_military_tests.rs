//! Unit tests for delegating 18+ turn peacetime land military builds away from
//! slow infant frontier cities when core production cities train them faster.

use super::*;
use crate::hex::offset_to_axial;

fn core_and_infant_board() -> (Game, u32, u32, StrategicPlan) {
    let mut g = Game::new_full(2, 32, 20, 95_701, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    let core_pos = offset_to_axial(6, 8);
    let infant_pos = offset_to_axial(14, 8);
    let core = g.found_city_for(0, core_pos, None);
    let infant = g.found_city_for(0, infant_pos, None);
    g.found_city_for(1, offset_to_axial(26, 8), None);
    g.current = 0;
    g.turn = 95;
    g.players[0].techs.insert(crate::name!("pottery"));
    g.players[0].techs.insert(crate::name!("apprenticeship"));
    g.players[0].techs.insert(crate::name!("iron_working"));
    g.players[0]
        .strategic_resources
        .insert(crate::name!("iron"), 40.0);

    // Core city: 6 pop with mined hills (~25+ Production/turn -> ~4t Man-at-Arms).
    g.cities.get_mut(&core).unwrap().pop = 6;
    for pos in g.nbrs(core_pos) {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.hills = true;
            tile.improvement = Some(crate::name!("mine"));
        }
    }
    // Infant city: 1 pop on flat grassland (~2 Production/turn -> ~50t Man-at-Arms).
    g.cities.get_mut(&infant).unwrap().pop = 1;
    g.board_written();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    (g, core, infant, plan)
}

#[test]
fn peaceful_infant_city_delegates_slow_man_at_arms_to_core_and_prefers_monument() {
    let (g, core, infant, plan) = core_and_infant_board();
    let man_at_arms = Item::Unit {
        unit: crate::name!("man_at_arms"),
    };
    let monument = Item::Building {
        building: crate::name!("monument"),
    };
    let planning = AdvancedAi::targeting(VictoryTarget::Domination);
    let counts = planning.counts(&g, 0);

    let core_turns = planning.production_build_turns(&g, 0, core, &man_at_arms);
    let infant_turns = planning.production_build_turns(&g, 0, infant, &man_at_arms);
    assert!(
        core_turns <= 12.0 && infant_turns >= 18.0,
        "fixture: core={core_turns:.1}t infant={infant_turns:.1}t"
    );

    let legacy = AdvancedAi::legacy();
    let legacy_maa = legacy.production_value(&g, 0, infant, &man_at_arms, &plan, &counts);
    let planning_maa = planning.production_value(&g, 0, infant, &man_at_arms, &plan, &counts);
    let planning_monument = planning.production_value(&g, 0, infant, &monument, &plan, &counts);
    assert!(
        planning_maa < legacy_maa * 0.5,
        "planning must sharply discount 50-turn infant military builds: planning={planning_maa:.1} legacy={legacy_maa:.1}"
    );
    assert!(
        planning_monument > planning_maa,
        "infant city must pick Monument ({planning_monument:.1}) over 50-turn Man-at-Arms ({planning_maa:.1})"
    );
}

#[test]
fn threatened_or_wartime_infant_city_keeps_full_military_priority() {
    let (mut g, _core, infant, mut plan) = core_and_infant_board();
    let man_at_arms = Item::Unit {
        unit: crate::name!("man_at_arms"),
    };
    let planning = AdvancedAi::targeting(VictoryTarget::Domination);
    let counts = planning.counts(&g, 0);
    let peaceful = planning.production_value(&g, 0, infant, &man_at_arms, &plan, &counts);

    plan.threatened_city = Some(infant);
    let threatened = planning.production_value(&g, 0, infant, &man_at_arms, &plan, &counts);
    assert!(
        threatened > peaceful * 2.0,
        "threatened city must keep full military score: threatened={threatened:.1} peaceful={peaceful:.1}"
    );

    plan.threatened_city = None;
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    let wartime = planning.production_value(&g, 0, infant, &man_at_arms, &plan, &counts);
    assert!(
        wartime > peaceful * 2.0,
        "wartime city must keep full military score: wartime={wartime:.1} peaceful={peaceful:.1}"
    );
}
