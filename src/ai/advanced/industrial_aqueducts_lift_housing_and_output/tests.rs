use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn industrial_aqueducts_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("industrial-aqueducts-lift-housing-and-output", |ai| {
        ai.industrial_aqueducts_lift_housing_and_output
    });
}

#[test]
fn aqueduct_prefers_iz_adjacent_site_and_claims_proactively_while_frozen_stays_unchanged() {
    let mut g = Game::new_full(2, 24, 16, 81_303, 250, 0, false);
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
    // Give the city a mountain to the east so multiple Aqueduct sites around (8,8) are legal.
    let mountain = (10, 8);
    if let Some(t) = g.map.tiles.get_mut(&mountain) {
        t.terrain = name!("mountain");
    }
    // Also place a mountain to the west for a lexicographically smaller legal Aqueduct site.
    let west_mountain = (6, 8);
    if let Some(t) = g.map.tiles.get_mut(&west_mountain) {
        t.terrain = name!("mountain");
    }
    for pos in [(7, 8), (9, 8), (9, 7), (10, 7)] {
        if let Some(t) = g.map.tiles.get_mut(&pos) {
            t.owner_city = Some(cid);
        }
        if !g.cities[&cid].owned_tiles.contains(&pos) {
            g.cities.get_mut(&cid).unwrap().owned_tiles.push(pos);
        }
    }
    // Install an Industrial Zone at (9, 7) adjacent to the east Aqueduct candidate (9, 8),
    // while (7, 8) is lexicographically smaller (.min()) with no IZ neighbor.
    if let Some(t) = g.map.tiles.get_mut(&(9, 7)) {
        t.district = Some(name!("industrial_zone"));
    }
    g.cities
        .get_mut(&cid)
        .unwrap()
        .districts
        .insert(name!("industrial_zone"), (9, 7));
    g.cities.get_mut(&cid).unwrap().pop = 4;
    g.players[0].techs.insert(name!("engineering"));
    g.players[0].techs.insert(name!("apprenticeship"));
    g.cities.get_mut(&cid).unwrap().queue.clear();
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 35.0,
            ..Default::default()
        },
    );
    g.board_written();

    let aqueduct = BasicAi::civ_district(&g, 0, "aqueduct");
    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_industrial_aqueducts_lift_housing_and_output();

    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();

    let chosen_stock = frozen.best_industrial_aqueduct_site(&g, 0, cid, aqueduct);
    let chosen_synergy = ai.best_industrial_aqueduct_site(&g, 0, cid, aqueduct);
    assert_eq!(chosen_synergy, Some((9, 8)));
    assert_ne!(
        chosen_stock, chosen_synergy,
        "lexicographical .min() should differ from IZ-adjacent site (9,8)"
    );

    let plan = frozen.assess(&frozen_g, 0);
    frozen.claim_industrial_synergy_aqueduct(&mut frozen_g, 0, &plan);
    assert!(frozen_g.cities[&cid].queue.is_empty());

    let plan = ai.assess(&g, 0);
    ai.claim_industrial_synergy_aqueduct(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&Item::District {
            district: aqueduct,
            pos: (9, 8),
        })
    );
}
