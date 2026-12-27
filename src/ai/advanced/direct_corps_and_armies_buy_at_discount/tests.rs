use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::name;

#[test]
fn direct_corps_and_armies_is_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("direct-corps-and-armies-buy-at-discount", |ai| {
        ai.direct_corps_and_armies_buy_at_discount
    });
}

#[test]
fn wartime_military_academy_buys_discounted_army_while_frozen_stays_unchanged() {
    let mut g = Game::new_full(2, 24, 16, 82_202, 250, 0, false);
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
    let _enemy = g.found_city_for(1, (16, 8), None);
    g.record_contact(0, 1);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));

    g.players[0].civics.insert(name!("nationalism"));
    g.players[0].civics.insert(name!("mobilization"));
    crate::game::install_test_district(&mut g, cid, "encampment");
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(name!("barracks"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(name!("armory"));
    g.cities
        .get_mut(&cid)
        .unwrap()
        .buildings
        .push(name!("military_academy"));
    g.players[0].gold = 4_000.0;
    g.players[0].gold_per_turn = 40.0;
    g.board_written();

    let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
    ai.enable_direct_corps_and_armies_buy_at_discount();
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();

    let mut frozen_g = g.clone();
    let plan = frozen.assess(&frozen_g, 0);
    assert!(!frozen.direct_corps_and_armies_purchase(&mut frozen_g, 0, &plan));
    assert!(frozen_g.units.is_empty());

    let plan = ai.assess(&g, 0);
    assert!(
        ai.direct_corps_and_armies_purchase(&mut g, 0, &plan),
        "wartime city with Military Academy and Mobilization should directly buy a discounted Army"
    );
    assert!(
        g.units.values().any(|u| u.owner == 0 && u.formation == 2),
        "expected an Army (formation == 2) to be bought directly"
    );
}
