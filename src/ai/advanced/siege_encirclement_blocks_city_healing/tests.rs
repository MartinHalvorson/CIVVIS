use std::collections::BTreeSet;

use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn siege_encirclement_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("siege-encirclement-blocks-city-healing", |ai| {
        ai.siege_encirclement_blocks_city_healing
    });
}

#[test]
fn two_front_slots_encircle_opposite_hexes_and_frozen_stays_none() {
    let mut g = Game::new_full(2, 24, 16, 81_101, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.board_written();
    let _home = g.found_city_for(0, (5, 8), None);
    let enemy = g.found_city_for(1, (10, 8), None);
    let target = g.cities[&enemy].pos;
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));

    let pool: BTreeSet<Pos> = g.nbrs(target).into_iter().collect();
    assert_eq!(pool.len(), 6);

    let stock = AdvancedAi::targeting(VictoryTarget::Domination);
    assert_eq!(
        stock.siege_encirclement_front_slots(&g, 0, target, (5, 8), &[], &pool, |_| true, 2),
        None
    );

    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_siege_encirclement_blocks_city_healing();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert_eq!(
        frozen.siege_encirclement_front_slots(&g, 0, target, (5, 8), &[], &pool, |_| true, 2),
        None
    );

    let slots = ai
        .siege_encirclement_front_slots(&g, 0, target, (5, 8), &[], &pool, |_| true, 2)
        .expect("should produce 2 encirclement slots");
    assert_eq!(slots.len(), 2);
    assert_eq!(
        g.wdist(slots[0], slots[1]),
        2,
        "2 front units on flat grassland should take opposite hexes to cover all 6 ring tiles: {slots:?}"
    );
}
