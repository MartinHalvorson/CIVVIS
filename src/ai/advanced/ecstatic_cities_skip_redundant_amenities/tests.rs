use super::*;

#[test]
fn ecstatic_cities_skip_redundant_amenities_is_opt_in() {
    super::super::test_support::opt_in_off_in_both_controllers(
        "ecstatic-cities-skip-redundant-amenities",
        |ai| ai.ecstatic_cities_skip_redundant_amenities,
    );
    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_ecstatic_cities_skip_redundant_amenities();
    frozen.set_rival_rules_frozen();
    assert!((frozen.amenity_surplus_weight(6) - 1.0).abs() < 1e-9);
}

#[test]
fn amenity_weight_tapers_above_happy_and_zeroes_at_ecstatic_cushion() {
    let off = AdvancedAi::targeting(VictoryTarget::Science);
    assert!((off.amenity_surplus_weight(7) - 1.0).abs() < 1e-9);

    let mut on = AdvancedAi::targeting(VictoryTarget::Science);
    on.enable_ecstatic_cities_skip_redundant_amenities();
    assert!((on.amenity_surplus_weight(-2) - 1.0).abs() < 1e-9);
    assert!((on.amenity_surplus_weight(0) - 1.0).abs() < 1e-9);
    assert!((on.amenity_surplus_weight(2) - 1.0).abs() < 1e-9);
    assert!((on.amenity_surplus_weight(3) - 0.55).abs() < 1e-9);
    assert!((on.amenity_surplus_weight(4) - 0.55).abs() < 1e-9);
    assert!((on.amenity_surplus_weight(5) - 0.15).abs() < 1e-9);
    assert!((on.amenity_surplus_weight(6) - 0.0).abs() < 1e-9);
    assert!((on.amenity_surplus_weight(9) - 0.0).abs() < 1e-9);
}

#[test]
fn ecstatic_capital_lowers_local_arena_score() {
    let mut g = Game::new_full(2, 24, 16, 42_138, 300, 0, false);
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .expect("settler");
    let cap = g.found_city_for(0, g.units[&settler].pos, None);
    g.remove_unit(settler);
    // Set the capital to +6 Ecstatic via the engine's amenity adjustment hook.
    let modeled = g.city_amenity_surplus(&g.cities[&cap]);
    std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(cap, 6 - modeled);
    assert_eq!(g.city_amenity_surplus(&g.cities[&cap]), 6);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Science,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: 60,
    };
    let counts = EmpireCounts::default();
    let arena = Item::Building {
        building: crate::name!("arena"),
    };

    let off = AdvancedAi::targeting(VictoryTarget::Science);
    let score_off = off.production_value(&g, 0, cap, &arena, &plan, &counts);

    let mut on = AdvancedAi::targeting(VictoryTarget::Science);
    on.enable_ecstatic_cities_skip_redundant_amenities();
    let score_on = on.production_value(&g, 0, cap, &arena, &plan, &counts);

    assert!(
        score_on < score_off * 0.65,
        "Ecstatic +6 capital should cut local Arena score sharply: off={score_off}, on={score_on}"
    );
}
