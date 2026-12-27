use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn trade_hubs_claim_every_market_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("trade-hubs-claim-every-market-and-lighthouse", |ai| {
        ai.trade_hubs_claim_every_market_and_lighthouse
    });
}

#[test]
fn standing_commercial_hub_claims_market_beyond_three_city_cap_while_frozen_stays_unchanged() {
    let mut g = Game::new_full(2, 24, 16, 82_404, 250, 0, false);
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
    let cid = g.found_city_for(0, (8, 8), None);
    g.players[0].techs.insert(name!("currency"));
    crate::game::install_test_district(&mut g, cid, "commercial_hub");
    g.cities.get_mut(&cid).unwrap().queue.clear();
    std::sync::Arc::make_mut(&mut g.observed_city_yield_adjustments).insert(
        cid,
        crate::rules::Yields {
            production: 30.0,
            ..Default::default()
        },
    );
    g.board_written();

    let market = Item::Building {
        building: name!("market"),
    };
    assert!(g.can_produce(0, cid, &market));

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_trade_hubs_claim_every_market_and_lighthouse();
    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();

    let plan = frozen.assess(&frozen_g, 0);
    frozen.claim_every_trade_hub_building(&mut frozen_g, 0, &plan);
    assert!(frozen_g.cities[&cid].queue.is_empty());

    let plan = ai.assess(&g, 0);
    ai.claim_every_trade_hub_building(&mut g, 0, &plan);
    assert_eq!(g.cities[&cid].queue.first(), Some(&market));
}
