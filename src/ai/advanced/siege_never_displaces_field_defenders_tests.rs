use super::*;

#[test]
fn siege_never_displaces_field_defenders_is_opt_in() {
    assert!(!BasicAi::new().siege_never_displaces_field_defenders);
    super::test_support::opt_in_off_in_both_controllers(
        "siege-never-displaces-field-defenders",
        |ai| ai.siege_never_displaces_field_defenders_on(),
    );
}

fn classical_engineering_board() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 42_140, 300, 0, false);
    g.units.clear();
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
    }
    let cap = g.found_city_for(0, (6, 8), None);
    let _enemy = g.found_city_for(1, (14, 8), None);
    g.cities.get_mut(&cap).unwrap().queue.clear();
    // Unlock Archery (Archer 25 ranged) and Engineering (Catapult 35 bombard),
    // before Machinery (Crossbowman).
    for tech in [
        "mining",
        "pottery",
        "animal_husbandry",
        "archery",
        "masonry",
        "wheel",
        "engineering",
    ] {
        g.players[0].techs.insert(Name::new(tech));
    }
    g.players[0].gold = 600.0;
    (g, cap)
}

#[test]
fn best_military_and_gold_buy_pick_archer_over_catapult_when_enabled() {
    let (mut g, cap) = classical_engineering_board();
    let off = BasicAi::new();
    assert_eq!(
        off.best_military(&g, 0, cap, Some(true)).as_deref(),
        Some("catapult"),
        "stock best_military mistakes Catapult (35 bombard) for a ranged defender"
    );

    let mut on = BasicAi::new();
    on.siege_never_displaces_field_defenders = true;
    assert_eq!(
        on.best_military(&g, 0, cap, Some(true)).as_deref(),
        Some("archer"),
        "gene keeps Catapult out of field ranged selection"
    );

    assert!(on.buy_gold_military(&mut g, 0, &[cap], 0.0, true));
    assert!(
        g.units
            .values()
            .any(|u| u.owner == 0 && u.kind == crate::name!("archer")),
        "emergency Gold purchase buys an Archer rather than a Catapult"
    );
}

#[test]
fn advanced_production_value_does_not_veto_archer_when_catapult_is_unlocked() {
    let (g, cap) = classical_engineering_board();
    let plan = StrategicPlan {
        strategy: GrandStrategy::Recovery,
        target_player: Some(1),
        target_city: None,
        threatened_city: Some(cap),
        desired_cities: 4,
        assessed_turn: 60,
    };
    let counts = EmpireCounts::default();
    let archer = Item::Unit {
        unit: crate::name!("archer"),
    };
    let catapult = Item::Unit {
        unit: crate::name!("catapult"),
    };

    let off = AdvancedAi::targeting(VictoryTarget::Religion);
    let archer_off = off.production_value(&g, 0, cap, &archer, &plan, &counts);
    assert!(
        archer_off <= -1_000.0,
        "stock production_value vetoes Archer once Engineering/Catapult is known: {archer_off}"
    );

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Religion);
    frozen.enable_siege_never_displaces_field_defenders();
    frozen.set_rival_rules_frozen();
    let archer_frozen = frozen.production_value(&g, 0, cap, &archer, &plan, &counts);
    assert!(
        (archer_frozen - archer_off).abs() < 1e-9,
        "frozen rival chair stays bit-identical to stock ({archer_frozen} vs {archer_off})"
    );

    let mut on = AdvancedAi::targeting(VictoryTarget::Religion);
    on.enable_siege_never_displaces_field_defenders();
    let archer_on = on.production_value(&g, 0, cap, &archer, &plan, &counts);
    let catapult_on = on.production_value(&g, 0, cap, &catapult, &plan, &counts);
    assert!(
        archer_on > 0.0 && archer_on > catapult_on,
        "with gene ON, threatened Recovery city scores Archer ({archer_on}) well above Catapult ({catapult_on})"
    );
}
