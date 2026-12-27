use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

fn settle_test_board(seed: u64) -> Game {
    let mut g = Game::new_full(2, 22, 16, seed, 300, 0, false);
    g.current = 0;
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
        tile.district_foundation = None;
        tile.wonder = None;
        tile.owner_city = None;
        tile.river_edges = [false; 6];
    }
    let capital = g.found_city_for(0, (3, 3), None);
    g.cities.get_mut(&capital).unwrap().pop = 4;
    g
}

#[test]
fn settlements_price_inner_ring_and_aqueduct_water_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("settlements-price-inner-ring-and-aqueduct-water", |ai| {
        ai.settlements_price_inner_ring_and_aqueduct_water
    });
}

#[test]
fn plains_hills_new_luxury_and_aqueduct_mountain_outscore_plain_dry_site() {
    let mut g = settle_test_board(44_401);

    // Rich dry site at (12, 6): Plains Hills center (2F2P), Ring-1 Plains Hills Woods,
    // Ring-1 new Luxury (Silk), and a Mountain at (14, 6) making (13, 6) Aqueduct-viable!
    let rich = (12, 6);
    g.map.tiles.get_mut(&rich).unwrap().terrain = crate::name!("plains");
    g.map.tiles.get_mut(&rich).unwrap().hills = true;
    g.map.tiles.get_mut(&(12, 7)).unwrap().terrain = crate::name!("plains");
    g.map.tiles.get_mut(&(12, 7)).unwrap().hills = true;
    g.map.tiles.get_mut(&(12, 7)).unwrap().feature = Some(crate::name!("forest"));
    g.map.tiles.get_mut(&(11, 7)).unwrap().resource = Some(crate::name!("silk"));
    g.map.tiles.get_mut(&(14, 6)).unwrap().terrain = crate::name!("mountain");

    // Plain dry site at (12, 12): flat grassland, no luxury, no aqueduct source.
    let plain = (12, 12);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    let off_rich = ai.settlement_static_value_uncached(&g, 0, rich);
    let off_plain = ai.settlement_static_value_uncached(&g, 0, plain);

    ai.enable_settlements_price_inner_ring_and_aqueduct_water();
    let on_rich = ai.settlement_static_value_uncached(&g, 0, rich);
    let on_plain = ai.settlement_static_value_uncached(&g, 0, plain);

    assert!(
        (on_rich - off_rich) >= 25.0,
        "Plains Hills + Ring-1 prod + new Luxury + Aqueduct Mountain must add strong bonus: on={on_rich} off={off_rich}"
    );
    assert!(
        (on_plain - off_plain).abs() < 1e-6,
        "flat dry site without luxuries or aqueduct source should add 0 bonus: on={on_plain} off={off_plain}"
    );

    // Frozen/legacy rival stays bit-identical.
    ai.rival_rules_frozen = true;
    let frozen_rich = ai.settlement_static_value_uncached(&g, 0, rich);
    assert!(
        (frozen_rich - off_rich).abs() < 1e-6,
        "frozen rival must match off baseline: frozen={frozen_rich} off={off_rich}"
    );
}
