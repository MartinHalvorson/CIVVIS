//! Tests for Culture Faith priority and reserve protection.

use super::*;
use crate::game::Action;

fn clear_units(g: &mut Game) {
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
}

fn culture_board() -> (Game, u32, StrategicPlan) {
    let mut g = Game::new_full(3, 32, 20, 94_521, 250, 0, false);
    clear_units(&mut g);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.current = 0;
    g.turn = 170;
    let s0 = g.spawn_test_unit("settler", 0, (6, 8));
    g.apply(0, &Action::FoundCity { unit: s0 }).unwrap();
    let s1 = g.spawn_test_unit("settler", 1, (22, 8));
    g.apply(1, &Action::FoundCity { unit: s1 }).unwrap();
    let s2 = g.spawn_test_unit("settler", 2, (22, 16));
    g.apply(2, &Action::FoundCity { unit: s2 }).unwrap();
    let cap = g.player_city_ids(0)[0];
    let plan = StrategicPlan {
        strategy: GrandStrategy::Culture,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 8,
        assessed_turn: g.turn,
    };
    (g, cap, plan)
}

#[test]
fn planning_culture_keeps_post_cold_war_rock_band_floor_and_prioritizes_tourism_faith() {
    let (mut g, _cap, plan) = culture_board();
    g.players[0].civics.insert(crate::name!("nationalism"));
    g.players[0].civics.insert(crate::name!("cold_war"));
    g.board_written();

    let ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert!(
        ai.planning_culture_faith_reserve(&g, 0, Some(plan.strategy)) > 0.0,
        "planning Culture seat at Cold War must keep a Rock Band Faith floor"
    );
    assert!(
        ai.planning_culture_prioritizes_tourism_faith(&g, 0, &plan),
        "planning Culture seat at Cold War should run culture_spending before religious passes"
    );
    assert!(
        ai.planning_culture_holds_counterweight(&g, 0, &plan, "Buddhism"),
        "planning Culture seat holds non-match-point counterweight Missionaries"
    );

    let mut frozen = ai.clone();
    frozen.rival_rules_frozen = true;
    assert_eq!(
        frozen.planning_culture_faith_reserve(&g, 0, Some(plan.strategy)),
        0.0
    );
    assert!(!frozen.planning_culture_prioritizes_tourism_faith(&g, 0, &plan));
    assert!(!frozen.planning_culture_holds_counterweight(&g, 0, &plan, "Buddhism"));
}

#[test]
fn home_under_pressure_does_not_wipe_culture_rock_band_reserve_short_of_match_point() {
    let (mut g, cap, _plan) = culture_board();
    // Player 0 founded Orthodoxy with a Holy Site + Shrine; player 1 pressures cap with Buddhism
    // (only 1 of 3 civs, nowhere near Religious match point).
    g.players[0].religion = Some("Orthodoxy".into());
    g.players[1].religion = Some("Buddhism".into());
    let hs = (7, 8);
    g.cities
        .get_mut(&cap)
        .unwrap()
        .districts
        .insert(crate::name!("holy_site"), hs);
    g.map.tiles.get_mut(&hs).unwrap().district = Some(crate::name!("holy_site"));
    g.cities
        .get_mut(&cap)
        .unwrap()
        .buildings
        .push(crate::name!("shrine"));
    let c = g.cities.get_mut(&cap).unwrap();
    c.pop = 6;
    c.pressure.insert("Orthodoxy".into(), 400.0);
    c.pressure.insert("Buddhism".into(), 300.0);
    g.players[0].civics.insert(crate::name!("nationalism"));
    g.players[0].civics.insert(crate::name!("cold_war"));
    g.players[0].faith = 450.0;
    g.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.religious_spending_with_reserve(&mut g, 0, false, 600.0);
    assert!(
        !g.units
            .values()
            .any(|u| u.owner == 0 && u.kind == "missionary"),
        "non-match-point home pressure must not drain a Culture seat's Rock Band Faith on Missionaries"
    );
    assert!(
        (g.players[0].faith - 450.0).abs() < 1e-6,
        "Culture Faith bank should remain intact for Rock Bands, left={}",
        g.players[0].faith
    );
}
