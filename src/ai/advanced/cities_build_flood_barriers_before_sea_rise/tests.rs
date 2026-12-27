use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

fn coastal_lowland_board(seed: u64) -> (Game, u32) {
    let mut g = Game::new_full(2, 20, 14, seed, 300, 0, false);
    g.current = 0;
    let center = (9, 6);
    let cid = g.found_city_for(0, center, None);
    let mut owned = vec![center];
    for pos in g.nbrs(center) {
        if let Some(t) = g.map.tiles.get_mut(&pos) {
            t.owner_city = Some(cid);
            t.terrain = crate::name!("grassland");
            t.coastal_lowland = 0;
            t.flooded = false;
            t.submerged = false;
            t.district = None;
            t.district_foundation = None;
            t.wonder = None;
            t.improvement = None;
        }
        owned.push(pos);
    }
    g.cities.get_mut(&cid).unwrap().owned_tiles = owned;
    (g, cid)
}

#[test]
fn cities_build_flood_barriers_before_sea_rise_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("cities-build-flood-barriers-before-sea-rise", |ai| {
        ai.cities_build_flood_barriers_before_sea_rise
    });
}

#[test]
fn flood_barrier_prices_exposed_lowland_districts_and_climate_urgency() {
    let (mut g, cid) = coastal_lowland_board(45_101);
    let nbrs = g.nbrs(g.cities[&cid].pos);
    let pad_pos = nbrs[0];
    let tile2 = nbrs[1];

    g.map.tiles.get_mut(&pad_pos).unwrap().coastal_lowland = 1;
    g.map.tiles.get_mut(&pad_pos).unwrap().district = Some(crate::name!("spaceport"));
    g.map.tiles.get_mut(&tile2).unwrap().coastal_lowland = 2;
    g.map.tiles.get_mut(&tile2).unwrap().improvement = Some(crate::name!("mine"));
    g.players[0].co2_emissions = 100.0;
    g.climate_phase = 1;

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    let barrier = crate::name!("flood_barrier");
    assert_eq!(
        ai.flood_barrier_building_bonus(&g, &g.cities[&cid], barrier),
        0.0
    );

    ai.enable_cities_build_flood_barriers_before_sea_rise();
    let exposed_score = ai.flood_barrier_building_bonus(&g, &g.cities[&cid], barrier);
    assert!(
        exposed_score >= 700.0,
        "Spaceport + Mine on level 1/2 lowlands at climate phase 1 must score strongly: {exposed_score}"
    );

    // Higher phase / active flooding increases urgency further.
    g.map.tiles.get_mut(&pad_pos).unwrap().flooded = true;
    let flooded_score = ai.flood_barrier_building_bonus(&g, &g.cities[&cid], barrier);
    assert!(
        flooded_score > exposed_score,
        "flooded tile must score above unflooded: flooded={flooded_score} exposed={exposed_score}"
    );

    // Non-barrier building and frozen rival both return 0.0.
    assert_eq!(
        ai.flood_barrier_building_bonus(&g, &g.cities[&cid], crate::name!("granary")),
        0.0
    );
    ai.rival_rules_frozen = true;
    assert_eq!(
        ai.flood_barrier_building_bonus(&g, &g.cities[&cid], barrier),
        0.0
    );
}
