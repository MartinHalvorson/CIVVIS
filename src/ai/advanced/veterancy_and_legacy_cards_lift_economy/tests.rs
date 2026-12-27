use super::*;

fn setup_legacy_and_veterancy_game() -> (Game, Vec<u32>) {
    let mut g = Game::new_full(2, 24, 16, 911_404, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.cities.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.owner_city = None;
        tile.district = None;
        tile.improvement = None;
        tile.wonder = None;
    }
    g.turn = 110;
    g.players[0]
        .civics
        .insert(crate::name!("military_training"));
    g.players[0].civics.insert(crate::name!("nationalism"));
    g.players[0].policies.insert(crate::name!("gov_monarchy"));
    g.players[0].policies.insert(crate::name!("gov_autocracy"));

    let cap = g.found_city_for(0, (5, 6), Some("Capital".to_string()));
    g.cities.get_mut(&cap).unwrap().pop = 8;
    g.cities
        .get_mut(&cap)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    g.cities
        .get_mut(&cap)
        .unwrap()
        .buildings
        .push(crate::name!("audience_chamber"));
    g.cities.get_mut(&cap).unwrap().queue = vec![Item::Building {
        building: crate::name!("shipyard"),
    }];

    let second = g.found_city_for(0, (12, 6), Some("Port".to_string()));
    g.cities.get_mut(&second).unwrap().pop = 6;
    g.cities
        .get_mut(&second)
        .unwrap()
        .buildings
        .push(crate::name!("walls"));
    (g, vec![cap, second])
}

#[test]
fn off_by_default_and_frozen_parity() {
    let (g, cities) = setup_legacy_and_veterancy_game();
    let mut off = AdvancedAi::new();
    off.victory_planning = true;
    let mut out = Vec::new();
    off.apply_veterancy_and_legacy_cards(&g, 0, &cities, true, &mut out);
    assert!(out.is_empty());

    let mut frozen = AdvancedAi::legacy();
    frozen.victory_planning = true;
    frozen.rival_rules_frozen = true;
    frozen.enable_veterancy_and_legacy_cards_lift_economy();
    frozen.apply_veterancy_and_legacy_cards(&g, 0, &cities, true, &mut out);
    assert!(out.is_empty());
}

#[test]
fn slots_veterancy_national_identity_and_legacy_cards_when_board_pays() {
    let (g, cities) = setup_legacy_and_veterancy_game();
    let mut ai = AdvancedAi::new();
    ai.victory_planning = true;
    ai.enable_veterancy_and_legacy_cards_lift_economy();
    let mut out = Vec::new();
    ai.apply_veterancy_and_legacy_cards(&g, 0, &cities, true, &mut out);
    assert!(
        out.contains(&"veterancy"),
        "expected veterancy for Shipyard build, got {out:?}"
    );
    assert!(
        out.contains(&"national_identity"),
        "expected national_identity during major war, got {out:?}"
    );
    assert!(
        out.contains(&"gov_monarchy"),
        "expected gov_monarchy with 2 walled cities, got {out:?}"
    );
    assert!(
        out.contains(&"gov_autocracy"),
        "expected gov_autocracy with Palace + Plaza building, got {out:?}"
    );
}
