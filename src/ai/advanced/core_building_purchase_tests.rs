//! Unit tests for all-lane high-ROI core building Gold purchases
//! (`core_building_purchase.rs`).

use super::*;

fn economy_board() -> (Game, u32, StrategicPlan) {
    let mut g = Game::new_full(2, 32, 20, 97_105, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    let cap = g.found_city_for(0, (6, 8), None);
    g.found_city_for(1, (24, 8), None);
    g.current = 0;
    g.turn = 80;
    for tech in [
        "writing",
        "currency",
        "celestial_navigation",
        "education",
        "apprenticeship",
        "pottery",
    ] {
        if g.rules.techs.contains_key(tech) {
            g.players[0].techs.insert(Name::new(tech));
        }
    }
    for civic in ["drama_poetry", "humanism"] {
        if g.rules.civics.contains_key(civic) {
            g.players[0].civics.insert(Name::new(civic));
        }
    }
    g.players[0].gold = 2_000.0;
    g.players[0].gold_per_turn = 30.0;
    g.board_written();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    (g, cap, plan)
}

#[test]
fn market_unlocking_trade_route_outranks_library_across_lanes() {
    let (mut g, cap, plan) = economy_board();
    crate::game::install_test_district(&mut g, cap, "commercial_hub");
    crate::game::install_test_district(&mut g, cap, "campus");
    g.board_written();

    let planning = AdvancedAi::targeting(VictoryTarget::Domination);
    assert!(planning.planning_core_building_purchase(&mut g, 0, &plan));
    assert!(
        g.cities[&cap].buildings.contains(&crate::name!("market")),
        "Market (+1 Trade Route) should be bought first across lanes; got {:?}",
        g.cities[&cap].buildings
    );

    // Next turn, Market is owned -> Campus Library is purchased next.
    assert!(planning.planning_core_building_purchase(&mut g, 0, &plan));
    assert!(
        g.cities[&cap].buildings.contains(&crate::name!("library")),
        "Campus Library should be bought once the Trade Route building stands; got {:?}",
        g.cities[&cap].buildings
    );
}

#[test]
fn culture_seat_prioritizes_amphitheater_and_legacy_stays_untouched() {
    let (mut g, cap, _) = economy_board();
    crate::game::install_test_district(&mut g, cap, "theater_square");
    crate::game::install_test_district(&mut g, cap, "campus");
    g.board_written();
    let culture_plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };

    let mut frozen_board = g.clone();
    assert!(!AdvancedAi::legacy().planning_core_building_purchase(
        &mut frozen_board,
        0,
        &culture_plan
    ));
    assert!(
        !frozen_board.cities[&cap]
            .buildings
            .contains(&crate::name!("amphitheater"))
            && !frozen_board.cities[&cap]
                .buildings
                .contains(&crate::name!("library"))
    );

    let culture = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(culture.planning_core_building_purchase(&mut g, 0, &culture_plan));
    assert!(
        g.cities[&cap]
            .buildings
            .contains(&crate::name!("amphitheater")),
        "Culture seat should buy its Amphitheater before Library; got {:?}",
        g.cities[&cap].buildings
    );
}

#[test]
fn threatened_city_or_tight_treasury_keeps_gold_reserved() {
    let (mut g, cap, mut plan) = economy_board();
    crate::game::install_test_district(&mut g, cap, "campus");
    g.board_written();

    let planning = AdvancedAi::targeting(VictoryTarget::Science);
    plan.threatened_city = Some(cap);
    assert!(!planning.planning_core_building_purchase(&mut g, 0, &plan));

    plan.threatened_city = None;
    g.players[0].gold = 50.0;
    assert!(!planning.planning_core_building_purchase(&mut g, 0, &plan));
    assert!(!g.cities[&cap].buildings.contains(&crate::name!("library")));
}

#[test]
fn major_war_and_recovery_keep_gold_for_military_upgrades() {
    let (mut g, cap, mut plan) = economy_board();
    crate::game::install_test_district(&mut g, cap, "campus");
    g.board_written();
    let planning = AdvancedAi::targeting(VictoryTarget::Science);

    plan.strategy = GrandStrategy::Recovery;
    assert!(!planning.planning_core_building_purchase(&mut g, 0, &plan));

    plan.strategy = GrandStrategy::Expansion;
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.board_written();
    assert!(!planning.planning_core_building_purchase(&mut g, 0, &plan));
    assert!(!g.cities[&cap].buildings.contains(&crate::name!("library")));
}

#[test]
fn outgunned_by_unfriendly_major_raises_deterrence_gold_floor() {
    let (mut g, cap, plan) = economy_board();
    g.players[0].gold = 600.0;
    crate::game::install_test_district(&mut g, cap, "campus");
    let planning = AdvancedAi::targeting(VictoryTarget::Science);
    let calm_floor = planning.planning_core_building_gold_floor(&g, 0, &plan);

    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    let rival_pos = g.cities[&g.player_city_ids(1)[0]].pos;
    for dx in 0..4 {
        g.spawn_unit("knight", 1, (rival_pos.0 + dx, rival_pos.1));
    }
    g.board_written();
    assert!(
        g.military_power(1) >= 1.35 * g.military_power(0).max(1.0),
        "fixture: rival power ({}) should outgun player 0 ({})",
        g.military_power(1),
        g.military_power(0)
    );
    let deterrence_floor = planning.planning_core_building_gold_floor(&g, 0, &plan);
    assert!(
        deterrence_floor >= calm_floor + g.game_speed.scale(300.0) - 1e-6,
        "unfriendly stronger major should add deterrence reserve: calm={calm_floor}, det={deterrence_floor}"
    );
}
