use super::*;

/// Our city at (10, 10) and a rival's at (24, 10) on open grass, the rival
/// with three Swordsmen to our one Warrior.
fn neighbours() -> (Game, AdvancedAi) {
    let mut g = Game::new(2, 44, 26, 75, 250, 0);
    for pid in 0..2 {
        for uid in g.player_unit_ids(pid) {
            g.remove_unit(uid);
        }
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, (10, 10), None);
    g.found_city_for(1, (24, 10), None);
    g.spawn_test_unit("warrior", 0, (10, 10));
    for pos in [(24, 10), (25, 10), (26, 10)] {
        g.spawn_test_unit("swordsman", 1, pos);
    }
    let all: Vec<Pos> = g.map.tiles.keys().copied().collect();
    g.players[0].explored.extend(all);
    g.turn = 40;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.sites_keep_their_distance = true;
    (g, ai)
}

#[test]
fn every_tile_inside_the_reach_costs_and_none_beyond_it() {
    let (g, ai) = neighbours();
    let cities = ai.strong_rival_cities(&g, 0);
    assert_eq!(cities, vec![(24, 10)]);
    for (pos, price) in [((16, 10), 24.0), ((18, 10), 32.0), ((6, 10), 0.0)] {
        assert_eq!(
            AdvancedAi::site_distance_price(&g, pos, &cities),
            price,
            "{pos:?}"
        );
    }
    assert_eq!(AdvancedAi::site_distance_price(&g, (16, 10), &[]), 0.0);
}

#[test]
fn the_site_value_carries_the_price_and_nothing_else_changes() {
    let (g, mut ai) = neighbours();
    let on: Vec<f64> = [(16, 10), (6, 10)]
        .iter()
        .map(|&p| ai.settle_value(&g, 0, p))
        .collect();
    ai.sites_keep_their_distance = false;
    let off: Vec<f64> = [(16, 10), (6, 10)]
        .iter()
        .map(|&p| ai.settle_value(&g, 0, p))
        .collect();
    assert!((off[0] - on[0] - 24.0).abs() < 1e-9, "{off:?} {on:?}");
    assert!((off[1] - on[1]).abs() < 1e-9, "{off:?} {on:?}");
}

#[test]
fn the_scan_prices_a_site_as_the_single_question_does() {
    let (g, mut ai) = neighbours();
    let on = ai.settle_sites(&g, 0, (14, 10), 6);
    ai.sites_keep_their_distance = false;
    let off = ai.settle_sites(&g, 0, (14, 10), 6);
    let cities = [(24, 10)];
    let mut priced = 0;
    for (pos, value) in &on {
        if let Some((_, before)) = off.iter().find(|(other, _)| other == pos) {
            let price = AdvancedAi::site_distance_price(&g, *pos, &cities);
            assert!((before - value - price).abs() < 1e-9, "{pos:?}");
            priced += u32::from(price > 0.0);
        }
    }
    assert!(priced > 3, "{priced}");
}

#[test]
fn a_weaker_rival_an_unknown_city_and_the_gene_off_cost_nothing() {
    let (mut g, mut ai) = neighbours();
    ai.sites_keep_their_distance = false;
    assert!(ai.strong_rival_cities(&g, 0).is_empty());
    ai.sites_keep_their_distance = true;
    if ai.battlefront_observation {
        g.players[0].explored.remove(&(24, 10));
        assert!(ai.strong_rival_cities(&g, 0).is_empty());
        g.players[0].explored.insert((24, 10));
    }
    for uid in g.player_unit_ids(1) {
        g.remove_unit(uid);
    }
    assert!(ai.strong_rival_cities(&g, 0).is_empty());
}
