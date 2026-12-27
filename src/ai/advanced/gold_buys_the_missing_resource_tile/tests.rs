use super::super::*;

fn resource_tile_board(gold: f64, turn: u32) -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 32, 20, 936_228, 200, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.at_war.clear();
    g.current = 0;
    let settler = g.spawn_test_unit("settler", 0, (6, 6));
    g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
    let capital = g.player_city_ids(0)[0];
    g.turn = turn;
    g.cities.get_mut(&capital).unwrap().pop = 4;
    g.players[0].gold = gold;
    g.players[0].gold_per_turn = 10.0;
    let center = g.cities[&capital].pos;
    for pos in g.wdisk(center, 3) {
        if pos == center {
            continue;
        }
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            tile.terrain = crate::name!("desert");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.flooded = false;
        }
    }
    let buyable = g
        .wdisk(center, 3)
        .into_iter()
        .filter(|pos| g.plot_purchase_cost(0, capital, *pos).is_some())
        .min()
        .expect("fixture must have a buyable ring-2 tile");
    (g, capital, buyable)
}

#[test]
fn off_by_default_and_legacy_and_frozen_rival_do_not_buy_resource_tiles() {
    let (mut g, _, plot) = resource_tile_board(300.0, 40);
    g.players[0].techs.insert(crate::name!("mining"));
    g.players[0].techs.insert(crate::name!("bronze_working"));
    g.map.tiles.get_mut(&plot).unwrap().resource = Some(crate::name!("iron"));

    let off = AdvancedAi::targeting(VictoryTarget::Science);
    let plan = off.assess(&g, 0);
    assert!(!off.gold_buys_the_missing_resource_tile);
    assert_eq!(off.missing_resource_tile_choice(&g, 0, &plan), None);

    let legacy = AdvancedAi::legacy();
    assert_eq!(legacy.missing_resource_tile_choice(&g, 0, &plan), None);

    let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
    frozen.enable_gold_buys_the_missing_resource_tile();
    frozen.set_rival_rules_frozen();
    assert_eq!(frozen.missing_resource_tile_choice(&g, 0, &plan), None);
}

#[test]
fn buys_revealed_missing_strategic_tile_even_late_or_at_war_and_never_peeks_unrevealed() {
    let (mut g, capital, plot) = resource_tile_board(400.0, 175);
    g.players[0].techs.insert(crate::name!("mining"));
    g.map.tiles.get_mut(&plot).unwrap().resource = Some(crate::name!("iron"));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_gold_buys_the_missing_resource_tile();
    let plan = ai.assess(&g, 0);

    // Without Bronze Working, Iron is unrevealed — must NOT buy (tech-honest).
    assert_eq!(
        ai.missing_resource_tile_choice(&g, 0, &plan),
        None,
        "unrevealed strategic resource must never be bought"
    );

    // Once Bronze Working reveals Iron, buys it even past turn 150 and during major war.
    g.players[0].techs.insert(crate::name!("bronze_working"));
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    let choice = ai.missing_resource_tile_choice(&g, 0, &plan);
    assert!(
        choice.is_some_and(|(_, cid, pos, res)| cid == capital && pos == plot && res == "iron"),
        "expected Iron plot purchase at war past t150, got {choice:?}"
    );
    assert!(ai.production_tile_purchase(&mut g, 0, &plan));
    assert_eq!(g.map.tiles[&plot].owner_city, Some(capital));

    // Once we own an Iron tile (even unimproved), do not buy a second one.
    let second = g
        .wdisk(g.cities[&capital].pos, 3)
        .into_iter()
        .filter(|pos| *pos != plot && g.plot_purchase_cost(0, capital, *pos).is_some())
        .min()
        .unwrap();
    g.map.tiles.get_mut(&second).unwrap().resource = Some(crate::name!("iron"));
    assert_eq!(
        ai.missing_resource_tile_choice(&g, 0, &plan),
        None,
        "already-owned Iron deposit defers buying a second one"
    );
}

#[test]
fn buys_missing_first_copy_luxury_at_peace_and_holds_during_major_war() {
    let (mut g, capital, plot) = resource_tile_board(300.0, 50);
    g.players[0].techs.insert(crate::name!("irrigation"));
    // Make the plot 0-Production Grassland with Silk (gold-buys-the-production-tile skips it).
    {
        let tile = g.map.tiles.get_mut(&plot).unwrap();
        tile.terrain = crate::name!("grassland");
        tile.resource = Some(crate::name!("silk"));
    }
    // Give the capital pop 6 so amenity_balance <= 0.
    g.cities.get_mut(&capital).unwrap().pop = 6;

    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_gold_buys_the_missing_resource_tile();
    let plan = ai.assess(&g, 0);

    // At war with a major, Luxury buys are held for defense.
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    assert_eq!(
        ai.missing_resource_tile_choice(&g, 0, &plan),
        None,
        "luxury tiles are held during major war"
    );
    g.at_war.clear();

    // At peace, buys the missing first-copy Luxury tile.
    let choice = ai.missing_resource_tile_choice(&g, 0, &plan);
    assert!(
        choice.is_some_and(|(_, cid, pos, res)| cid == capital && pos == plot && res == "silk"),
        "expected first-copy Silk purchase at peace, got {choice:?}"
    );
    assert!(ai.production_tile_purchase(&mut g, 0, &plan));
    assert_eq!(g.map.tiles[&plot].owner_city, Some(capital));
}
