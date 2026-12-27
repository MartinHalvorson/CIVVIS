use super::*;

fn promo_board(seed: u64) -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, seed, 200, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
    }
    let home = g.found_city_for(0, crate::hex::offset_to_axial(5, 8), None);
    g.board_written();
    (g, home)
}

#[test]
fn promotions_price_tree_and_board_targets_is_reversible_and_off_by_default() {
    let mut ai = AdvancedAi::new();
    assert!(!ai.promotions_price_tree_and_board_targets);
    ai.enable_promotions_price_tree_and_board_targets();
    assert!(ai.promotions_price_tree_and_board_targets);
    ai.disable_promotions_price_tree_and_board_targets();
    assert!(!ai.promotions_price_tree_and_board_targets);
}

#[test]
fn bomber_picks_close_air_support_over_torpedo_bomber_without_enemy_navy() {
    let (mut g, home) = promo_board(76_001);
    let bomber = g.spawn_unit("bomber", 0, g.cities[&home].pos);
    let choices = [
        crate::name!("close_air_support"),
        crate::name!("torpedo_bomber"),
    ];

    let off = AdvancedAi::new();
    assert_eq!(
        off.choose_board_and_tree_promotion(&g, 0, bomber, GrandStrategy::Conquest, &choices, None),
        None
    );

    let mut on = AdvancedAi::new();
    on.enable_promotions_price_tree_and_board_targets();
    assert_eq!(
        on.choose_board_and_tree_promotion(&g, 0, bomber, GrandStrategy::Conquest, &choices, None),
        Some(crate::name!("close_air_support")),
        "Bomber should pick Close Air Support over Torpedo Bomber on a pure land map"
    );
}

#[test]
fn naval_raider_prefers_wolfpack_over_inflated_boarding_gold_percentage() {
    let (mut g, home) = promo_board(76_002);
    let sub = g.spawn_unit("submarine", 0, g.cities[&home].pos);
    let choices = [crate::name!("boarding"), crate::name!("wolfpack")];

    let mut on = AdvancedAi::new();
    on.enable_promotions_price_tree_and_board_targets();
    assert_eq!(
        on.choose_board_and_tree_promotion(&g, 0, sub, GrandStrategy::Conquest, &choices, None),
        Some(crate::name!("wolfpack")),
        "Tier-4 Wolfpack (+1 attack) must outscore Boarding gold-percentage"
    );
}

#[test]
fn light_cavalry_looks_ahead_from_caparison_to_depredation_pillage_branch() {
    let (mut g, home) = promo_board(76_003);
    let horse = g.spawn_unit("horseman", 0, g.cities[&home].pos);
    let choices = [crate::name!("caparison"), crate::name!("coursers")];

    let mut on = AdvancedAi::new();
    on.enable_promotions_price_tree_and_board_targets();
    let cap_score = on.promotion_tree_and_board_score(
        &g,
        0,
        horse,
        crate::name!("caparison"),
        GrandStrategy::Conquest,
        None,
    );
    let crs_score = on.promotion_tree_and_board_score(
        &g,
        0,
        horse,
        crate::name!("coursers"),
        GrandStrategy::Conquest,
        None,
    );
    assert!(
        cap_score > crs_score,
        "Caparison unlocking 1-MP Depredation should beat Coursers ({cap_score} vs {crs_score})"
    );
    assert_eq!(
        on.choose_board_and_tree_promotion(&g, 0, horse, GrandStrategy::Conquest, &choices, None),
        Some(crate::name!("caparison"))
    );
}
