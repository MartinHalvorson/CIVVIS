use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn liquidity_buys_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("liquidity-buys-builders-and-production-buildings", |ai| {
        ai.liquidity_buys_builders_and_production_buildings
    });
}

fn liquidity_board() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 77_303, 250, 0, false);
    g.units.clear();
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
    }
    g.board_written();
    let cid = g.found_city_for(0, (8, 8), None);
    g.players[0].techs.insert(name!("apprenticeship"));
    crate::game::install_test_district(&mut g, cid, "industrial_zone");
    let cpos = g.cities[&cid].pos;
    for pos in g.cities[&cid].owned_tiles.clone() {
        if pos != cpos {
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                if tile.district.is_none() {
                    tile.improvement = Some(name!("farm"));
                }
            }
        }
    }
    g.board_written();
    g.cities.get_mut(&cid).unwrap().pop = 7;
    g.players[0].gold = 1_500.0;
    g.players[0].gold_per_turn = 30.0;
    (g, cid)
}

#[test]
fn peacetime_surplus_buys_workshop_above_reserve_and_frozen_stays_unchanged() {
    let (mut g, cid) = liquidity_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_liquidity_buys_builders_and_production_buildings();

    // Frozen chair makes no purchase.
    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let plan = frozen.assess(&frozen_g, 0);
    assert!(!frozen.liquidity_buys_builders_and_production_buildings(
        &mut frozen_g,
        0,
        &plan,
        400.0
    ));
    assert!(!frozen_g.cities[&cid].buildings.contains(&name!("workshop")));

    // Enabled planning seat buys the Workshop strictly above the 400 Gold reserve.
    let plan = ai.assess(&g, 0);
    assert!(ai.liquidity_buys_builders_and_production_buildings(&mut g, 0, &plan, 400.0));
    assert!(g.cities[&cid].buildings.contains(&name!("workshop")));
    assert!(g.players[0].gold >= 400.0 - 1e-6);
}

#[test]
fn liquidity_stands_down_at_war_or_below_reserve() {
    let (mut g, cid) = liquidity_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_liquidity_buys_builders_and_production_buildings();

    // High reserve blocks purchase.
    let plan = ai.assess(&g, 0);
    assert!(!ai.liquidity_buys_builders_and_production_buildings(&mut g, 0, &plan, 1_490.0));
    assert!(!g.cities[&cid].buildings.contains(&name!("workshop")));

    // Major war blocks purchase even with abundant Gold.
    g.at_war.insert((0, 1));
    let plan = ai.assess(&g, 0);
    assert!(!ai.liquidity_buys_builders_and_production_buildings(&mut g, 0, &plan, 200.0));
    assert!(!g.cities[&cid].buildings.contains(&name!("workshop")));
}
