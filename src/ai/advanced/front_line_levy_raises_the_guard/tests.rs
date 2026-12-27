use super::*;

#[test]
fn front_line_levy_raises_the_guard_is_opt_in() {
    assert!(!BasicAi::new().front_line_levy_raises_the_guard);
    super::super::test_support::opt_in_off_in_both_controllers(
        "front-line-levy-raises-the-guard",
        |ai| ai.front_line_levy_raises_the_guard_on(),
    );
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_front_line_levy_raises_the_guard();
    frozen.set_rival_rules_frozen();
    let mut g = Game::new_full(2, 24, 16, 42_136, 300, 0, false);
    g.at_war.insert((0, 1));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 40,
    };
    assert_eq!(frozen.front_line_levy_urgency(&g, 0, &plan, 50.0), None);
}

fn levy_board() -> (Game, usize, usize) {
    let mut g = Game::new_full(2, 48, 20, 42_136, 300, 2, false);
    g.units.clear();
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    let home = g.found_city_for(0, (6, 8), None);
    let _enemy = g.found_city_for(1, (14, 8), None);
    let near_cs = 2usize;
    let far_cs = 3usize;
    assert!(g.players[near_cs].is_city_state());
    assert!(g.players[far_cs].is_city_state());
    g.found_city_for(near_cs, (10, 8), None);
    // Width is 48 with cylindrical x-wrap, so x=30 is 24 hexes from x=6 in both directions.
    g.found_city_for(far_cs, (30, 8), None);
    g.players[0].envoys.clear();
    g.players[1].envoys.clear();
    g.players[0].envoys.push((near_cs, 3));
    g.players[0].envoys.push((far_cs, 3));
    g.players[0].gold = 1200.0;
    g.at_war.insert((0, 1));
    g.cities.get_mut(&home).unwrap().queue.clear();
    (g, near_cs, far_cs)
}

#[test]
fn front_line_levy_skips_faraway_and_single_unit_city_states() {
    let (mut g, near_cs, far_cs) = levy_board();
    // Far CS has 3 strong swordsmen (high strength/cost), near CS has only 1 warrior.
    g.spawn_unit("swordsman", far_cs, (30, 9));
    g.spawn_unit("swordsman", far_cs, (29, 8));
    g.spawn_unit("swordsman", far_cs, (31, 8));
    g.spawn_unit("warrior", near_cs, (10, 9));

    let mut ai = BasicAi::new();
    ai.front_line_levy_raises_the_guard = true;
    // Far CS is >16 hexes away and near CS has <2 units: neither should be levied.
    assert_eq!(ai.front_line_levy_target(&g, 0, 900.0), None);

    // Add a second unit to near CS so it meets the 2-unit / 45-strength bar.
    g.spawn_unit("swordsman", near_cs, (11, 8));
    assert_eq!(ai.front_line_levy_target(&g, 0, 900.0), Some(near_cs));
}

#[test]
fn non_conquest_lane_levies_when_outgunned_and_skips_overkill() {
    let (mut g, _, _) = levy_board();
    g.spawn_unit("swordsman", 1, (14, 9));
    g.spawn_unit("swordsman", 1, (15, 8));
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 60,
    };

    let off = AdvancedAi::targeting(VictoryTarget::Science);
    assert_eq!(off.front_line_levy_urgency(&g, 0, &plan, 30.0), None);

    let mut on = AdvancedAi::targeting(VictoryTarget::Science);
    on.enable_front_line_levy_raises_the_guard();
    assert_eq!(on.front_line_levy_urgency(&g, 0, &plan, 30.0), Some(true));
    // With >2x enemy military power and no threatened city, hold the Gold.
    let huge_power = g.military_power(1) * 3.0 + 100.0;
    assert_eq!(on.front_line_levy_urgency(&g, 0, &plan, huge_power), None);
}
