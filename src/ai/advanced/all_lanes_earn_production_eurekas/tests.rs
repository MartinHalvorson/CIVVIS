use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn all_lanes_production_eurekas_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("all-lanes-earn-production-eurekas", |ai| {
        ai.all_lanes_earn_production_eurekas
    });
}

#[test]
fn diplomacy_seat_pays_mine_eureka_premium_and_claims_second_workshop_while_frozen_stays_unchanged()
{
    let mut g = Game::new_full(2, 24, 16, 81_202, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.district = None;
    }
    g.board_written();
    let cid = g.found_city_for(0, (8, 8), None);
    let cid2 = g.found_city_for(0, (14, 8), None);
    for pos in [(9, 8), (8, 9), (7, 8)] {
        if let Some(t) = g.map.tiles.get_mut(&pos) {
            t.hills = true;
            t.owner_city = Some(cid);
        }
        if !g.cities[&cid].owned_tiles.contains(&pos) {
            g.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
        }
    }
    // 2 Mines already built; 3rd Mine unlocks Apprenticeship Eureka (+1 Prod/Mine).
    if let Some(t) = g.map.tiles.get_mut(&(9, 8)) {
        t.improvement = Some(name!("mine"));
    }
    if let Some(t) = g.map.tiles.get_mut(&(8, 9)) {
        t.improvement = Some(name!("mine"));
    }
    g.players[0].techs.insert(name!("mining"));
    let _builder = g.spawn_unit(0, "builder", (7, 8));
    g.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Diplomacy);
    ai.enable_all_lanes_earn_production_eurekas();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();

    assert!(
        ai.all_lanes_production_eureka_builder_premium(&g, (7, 8), "mine") > 10.0,
        "Diplomacy seat should pay Apprenticeship Mine Eureka premium"
    );
    assert_eq!(
        frozen.all_lanes_production_eureka_builder_premium(&g, (7, 8), "mine"),
        0.0
    );

    // Part 2: 1 Workshop built, 2nd Workshop claims Industrialization Eureka.
    g.players[0].techs.insert(name!("apprenticeship"));
    crate::game::install_test_district(&mut g, cid, "industrial_zone");
    crate::game::install_test_district(&mut g, cid2, "industrial_zone");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(name!("workshop"));
    g.cities.get_mut(&cid2).unwrap().queue.clear();
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid2,
        crate::rules::Yields {
            production: 45.0,
            ..Default::default()
        },
    );
    g.board_written();

    let mut frozen_g = g.clone();
    let plan = frozen.assess(&frozen_g, 0);
    frozen.claim_all_lanes_production_eurekas(&mut frozen_g, 0, &plan);
    assert!(frozen_g.cities[&cid2].queue.is_empty());

    let plan = ai.assess(&g, 0);
    ai.claim_all_lanes_production_eurekas(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&cid2].queue.first(),
        Some(&Item::Building {
            building: name!("workshop"),
        })
    );
}
