use super::*;

#[cfg(any())]
fn siege_never_displaces_field_defenders_is_opt_in() {
    assert!(!BasicAi::new().siege_never_displaces_field_defenders);
    super::test_support::opt_in_off_in_both_controllers(
        "siege-never-displaces-field-defenders",
        |ai| ai.base.siege_never_displaces_field_defenders,
    );
}

fn classical_engineering_board() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 42_140, 300, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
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

#[cfg(any())]
fn best_military_and_gold_buy_pick_archer_over_catapult_when_enabled() {
    let (mut g, cap) = classical_engineering_board();
    let off = BasicAi::new();
    assert_eq!(
        off.best_military(&g, 0, cap, Some(true)).as_deref(),
        Some("catapult"),
        "stock best_military mistakes Catapult (35 bombard) for a ranged defender"
    );

    let mut controller = AdvancedAi::new();
    controller.enable_siege_never_displaces_field_defenders();
    let on = controller.base;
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
