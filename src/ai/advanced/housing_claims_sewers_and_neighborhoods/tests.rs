use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn housing_claims_sewers_and_neighborhoods_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("housing-claims-sewers-and-neighborhoods", |ai| {
        ai.housing_claims_sewers_and_neighborhoods
    });
}

fn housing_board() -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 16, 77_202, 250, 0, false);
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
    g.players[0].techs.insert(name!("sanitation"));
    g.cities.get_mut(&cid).unwrap().pop = 9;
    g.cities.get_mut(&cid).unwrap().queue.clear();
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 35.0,
            ..Default::default()
        },
    );
    (g, cid)
}

#[test]
fn tight_housing_city_claims_sewer_and_frozen_stays_unchanged() {
    let (mut g, cid) = housing_board();
    let sewer = Item::Building {
        building: name!("sewer"),
    };
    assert!(g.can_produce(0, cid, &sewer));
    assert!(g.city_housing_headroom(&g.cities[&cid]) < 1.5);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_housing_claims_sewers_and_neighborhoods();

    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    let plan = frozen.assess(&frozen_g, 0);
    frozen.claim_housing_sewers_and_neighborhoods(&mut frozen_g, 0, &plan);
    assert!(frozen_g.cities[&cid].queue.is_empty());

    let plan = ai.assess(&g, 0);
    ai.claim_housing_sewers_and_neighborhoods(&mut g, 0, &plan);
    assert_eq!(g.cities[&cid].queue.first(), Some(&sewer));
}

#[test]
fn housing_claim_spares_campus_and_recovery_mode() {
    let (mut g, cid) = housing_board();
    g.players[0].techs.insert(name!("writing"));
    let campus = BasicAi::first_campus_item(&g, 0, cid).expect("campus site");
    g.cities.get_mut(&cid).unwrap().queue = vec![campus.clone()];

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_housing_claims_sewers_and_neighborhoods();
    let plan = ai.assess(&g, 0);
    ai.claim_housing_sewers_and_neighborhoods(&mut g, 0, &plan);
    assert_eq!(
        g.cities[&cid].queue.first(),
        Some(&campus),
        "must not displace a Campus head"
    );
}
