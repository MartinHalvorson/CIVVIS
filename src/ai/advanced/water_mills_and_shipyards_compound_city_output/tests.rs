use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn water_mills_and_shipyards_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("water-mills-and-shipyards-compound-city-output", |ai| {
        ai.water_mills_and_shipyards_compound_city_output
    });
}

fn harbor_city_board() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 77_404, 250, 0, false);
    g.units.clear();
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.board_written();
    let cid = g.found_city_for(0, (8, 8), None);
    for pos in [(9, 8), (10, 8), (9, 7)] {
        if let Some(t) = g.map.tiles.get_mut(&pos) {
            t.terrain = name!("coast");
            t.owner_city = Some(cid);
        }
        if !g.cities[&cid].owned_tiles.contains(&pos) {
            g.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
        }
    }
    g.board_written();
    g.players[0].techs.insert(name!("celestial_navigation"));
    g.players[0].techs.insert(name!("mass_production"));
    crate::game::install_test_district(&mut g, cid, "harbor");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(name!("lighthouse"));
    g.cities.get_mut(&cid).unwrap().queue.clear();
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 45.0,
            ..Default::default()
        },
    );
    (g, cid)
}

#[test]
fn peacetime_harbor_city_claims_shipyard_and_frozen_stays_unchanged() {
    let (mut g, cid) = harbor_city_board();
    let shipyard = Item::Building {
        building: name!("shipyard"),
    };
    assert!(g.can_produce(0, cid, &shipyard));

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_water_mills_and_shipyards_compound_city_output();

    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let plan = frozen.assess(&frozen_g, 0);
    frozen.claim_water_mills_and_shipyards(&mut frozen_g, 0, &plan);
    assert!(frozen_g.cities[&cid].queue.is_empty());

    let plan = ai.assess(&g, 0);
    ai.claim_water_mills_and_shipyards(&mut g, 0, &plan);
    assert_eq!(g.cities[&cid].queue.first(), Some(&shipyard));
}

#[test]
fn output_claim_stands_down_at_war_and_spares_campus() {
    let (mut g, cid) = harbor_city_board();
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_water_mills_and_shipyards_compound_city_output();

    let mut war_g = g.clone();
    war_g.at_war.insert((0, 1));
    let plan = ai.assess(&war_g, 0);
    ai.claim_water_mills_and_shipyards(&mut war_g, 0, &plan);
    assert!(war_g.cities[&cid].queue.is_empty());

    g.players[0].techs.insert(name!("writing"));
    g.cities.get_mut(&cid).unwrap().pop = 4;
    g.board_written();
    let campus = BasicAi::first_campus_item(&g, 0, cid).expect("campus");
    g.cities.get_mut(&cid).unwrap().queue = vec![campus.clone()];
    let plan = ai.assess(&g, 0);
    ai.claim_water_mills_and_shipyards(&mut g, 0, &plan);
    assert_eq!(g.cities[&cid].queue.first(), Some(&campus));
}
