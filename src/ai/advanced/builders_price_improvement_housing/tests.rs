use super::*;

#[test]
fn builders_price_improvement_housing_is_reversible_and_off_by_default() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.builders_price_improvement_housing);
    ai.enable_builders_price_improvement_housing();
    assert!(ai.builders_price_improvement_housing);
    ai.disable_builders_price_improvement_housing();
    assert!(!ai.builders_price_improvement_housing);
}

#[test]
fn housing_capped_early_city_prices_farm_housing_across_all_lanes() {
    let mut g = Game::new_full(2, 24, 16, 74_001, 200, 0, false);
    g.current = 0;
    let settler = g
        .player_unit_ids(0)
        .into_iter()
        .find(|u| g.units[u].kind == "settler")
        .unwrap();
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let cap = g.player_city_ids(0)[0];
    let centre = g.cities[&cap].pos;
    let farm_pos = g.nbrs(centre)[0];
    // Push city right onto its Housing cap (headroom <= 0.0 -> -75% growth cliff).
    let housing = g.city_housing(&g.cities[&cap]).ceil() as i32;
    g.cities.get_mut(&cap).unwrap().pop = housing;
    let farm_spec = &g.rules.improvements["farm"];

    let off = AdvancedAi::new();
    assert_eq!(
        off.improvement_housing_relief_bonus(
            &g,
            0,
            farm_pos,
            Some(&g.cities[&cap]),
            farm_spec,
            None
        ),
        0.0
    );

    let mut on = AdvancedAi::new();
    on.enable_builders_price_improvement_housing();
    let capped_bonus = on.improvement_housing_relief_bonus(
        &g,
        0,
        farm_pos,
        Some(&g.cities[&cap]),
        farm_spec,
        None,
    );
    assert!(
        capped_bonus >= 15.0,
        "Housing-capped city should strongly price +0.5 Housing Farm (got {capped_bonus})"
    );

    // A city with ample Housing headroom (> 3.0) gets zero distortion.
    g.cities
        .get_mut(&cap)
        .unwrap()
        .buildings
        .insert(crate::name!("granary"));
    g.cities.get_mut(&cap).unwrap().pop = 1;
    let ample_bonus = on.improvement_housing_relief_bonus(
        &g,
        0,
        farm_pos,
        Some(&g.cities[&cap]),
        farm_spec,
        None,
    );
    assert_eq!(
        ample_bonus, 0.0,
        "Ample-Housing city should not distort Farm scoring"
    );
}
