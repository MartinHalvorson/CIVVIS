use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

fn flat_board(seed: u64) -> (Game, u32) {
    let mut g = Game::new_full(2, 18, 14, seed, 300, 0, false);
    g.current = 0;
    g.players[0].civ = "Rome".to_string();
    let center = (8, 6);
    for dx in -4..=4 {
        for dy in -4..=4 {
            let p = (center.0 + dx, center.1 + dy);
            if let Some(t) = g.map.tiles.get_mut(&p) {
                t.terrain = crate::name!("grassland");
                t.hills = false;
                t.feature = None;
                t.resource = None;
                t.district = None;
                t.district_foundation = None;
                t.wonder = None;
                t.river_edges = [false; 6];
            }
        }
    }
    let cid = g.found_city_for(0, center, None);
    let mut owned = Vec::new();
    for dx in -2..=2 {
        for dy in -2..=2 {
            let p = (center.0 + dx, center.1 + dy);
            if g.wdist(center, p) <= 2 && g.map.get(p).is_some() {
                owned.push(p);
                if let Some(t) = g.map.tiles.get_mut(&p) {
                    t.owner_city = Some(cid);
                }
            }
        }
    }
    g.cities.get_mut(&cid).unwrap().owned_tiles = owned;
    g.cities.get_mut(&cid).unwrap().pop = 10;
    (g, cid)
}

#[test]
fn districts_price_neighbor_adjacency_lifts_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("districts-price-neighbor-adjacency-lifts", |ai| {
        ai.districts_price_neighbor_adjacency_lifts
    });
}

#[test]
fn entertainment_complex_prefers_plot_beside_standing_theater_square() {
    let (mut g, cid) = flat_board(44_201);
    let theater_pos = (9, 6);
    g.map.tiles.get_mut(&theater_pos).unwrap().district = Some(crate::name!("theater_square"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("theater_square"), theater_pos);

    let beside = (9, 7);
    let isolated = (6, 6);
    assert_eq!(g.wdist(theater_pos, beside), 1);
    assert!(g.wdist(theater_pos, isolated) >= 2);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    assert_eq!(
        ai.neighbor_adjacency_lift_bonus(
            &g,
            0,
            crate::name!("entertainment_complex"),
            beside,
            GrandStrategy::Culture,
        ),
        0.0,
        "gene off must return 0.0"
    );

    ai.enable_districts_price_neighbor_adjacency_lifts();
    let lift_beside = ai.neighbor_adjacency_lift_bonus(
        &g,
        0,
        crate::name!("entertainment_complex"),
        beside,
        GrandStrategy::Culture,
    );
    let lift_isolated = ai.neighbor_adjacency_lift_bonus(
        &g,
        0,
        crate::name!("entertainment_complex"),
        isolated,
        GrandStrategy::Culture,
    );
    assert!(
        lift_beside > lift_isolated + 40.0,
        "Entertainment Complex beside Theater Square must earn +2 Culture lift ({lift_beside} vs {lift_isolated})"
    );
}

#[test]
fn government_plaza_prices_existing_district_cluster_and_rationalism_threshold() {
    let (mut g, cid) = flat_board(44_202);
    // Put a Campus at (9, 6) surrounded by 3 Mountains (+3 raw Science, 1 short of +4!).
    let campus_pos = (9, 6);
    g.map.tiles.get_mut(&campus_pos).unwrap().district = Some(crate::name!("campus"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("campus"), campus_pos);
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(crate::name!("library"));
    for mpos in [(10, 6), (10, 5), (9, 5)] {
        g.map.tiles.get_mut(&mpos).unwrap().terrain = crate::name!("mountain");
    }

    let beside_campus = (9, 7);
    let far_edge = (6, 6);
    assert_eq!(g.wdist(campus_pos, beside_campus), 1);
    assert!(g.wdist(campus_pos, far_edge) >= 2);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_districts_price_neighbor_adjacency_lifts();

    let lift_beside = ai.neighbor_adjacency_lift_bonus(
        &g,
        0,
        crate::name!("government_plaza"),
        beside_campus,
        GrandStrategy::Science,
    );
    let lift_far = ai.neighbor_adjacency_lift_bonus(
        &g,
        0,
        crate::name!("government_plaza"),
        far_edge,
        GrandStrategy::Science,
    );
    assert!(
        lift_beside > lift_far + 60.0,
        "Government Plaza pushing +3 Campus across +4 threshold must outrank isolated site ({lift_beside} vs {lift_far})"
    );

    // Frozen/legacy rival must still read 0.0.
    ai.rival_rules_frozen = true;
    assert_eq!(
        ai.neighbor_adjacency_lift_bonus(
            &g,
            0,
            crate::name!("government_plaza"),
            beside_campus,
            GrandStrategy::Science,
        ),
        0.0
    );
}

#[test]
fn expand_menu_admits_best_neighbor_synergy_plot() {
    let (mut g, cid) = flat_board(44_203);
    g.cities.get_mut(&cid).unwrap().pop = 7;
    g.players[0].civics.insert(crate::name!("games_recreation"));
    let theater_pos = (9, 6);
    g.map.tiles.get_mut(&theater_pos).unwrap().district = Some(crate::name!("theater_square"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(crate::name!("theater_square"), theater_pos);

    let mut items = vec![Item::District {
        district: crate::name!("entertainment_complex"),
        pos: (6, 6),
    }];
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_districts_price_neighbor_adjacency_lifts();
    ai.neighbor_adjacency_expand_menu(&g, 0, cid, &mut items, GrandStrategy::Culture);
    assert!(
        items.iter().any(|item| matches!(
            item,
            Item::District { district, pos }
                if *district == crate::name!("entertainment_complex")
                    && g.wdist(*pos, theater_pos) == 1
        )),
        "menu expansion must admit an Entertainment Complex plot adjacent to the standing Theater Square: {items:?}"
    );
}
