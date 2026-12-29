use super::*;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;
use crate::game::install_test_district;

/// Our Religion founder with two Holy Site cities of its own faith, each with
/// its Shrine and Temple, and the Mosque among its beliefs.
fn founder() -> (Game, AdvancedAi, u32, u32, StrategicPlan) {
    let mut g = Game::new_full(2, 60, 24, 936_312, 250, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, (6, 8), None);
    g.found_city_for(0, (6, 16), None);
    g.found_city_for(1, (40, 8), None);
    g.players[0].religion = Some("Buddhism".into());
    g.players[0].religion_beliefs = vec!["work_ethic".into(), "tithe".into(), "mosque".into()];
    g.players[1].religion = Some("Hinduism".into());
    for cid in g.player_city_ids(0) {
        install_test_district(&mut g, cid, "holy_site");
        let city = g.cities.get_mut(&cid).unwrap();
        city.pressure.insert("Buddhism".into(), 1_000.0);
        city.buildings.push(crate::name!("shrine"));
        city.buildings.push(crate::name!("temple"));
        city.pop = 5;
    }
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].civics.insert(crate::name!("theology"));
    g.players[0].faith = 0.0;
    g.current = 0;
    g.turn = 100;
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.skip_opening_book();
    ai.enable_religion_seat_builds_holy_sites();
    // The corps' purchase city first, as `founder_purchase_order` reads them.
    let order = ai.founder_purchase_order(&g, 0);
    let (lead, other) = (order[0], order[1]);
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };
    (g, ai, lead, other, plan)
}

fn holds_mosque(g: &Game, cid: u32) -> bool {
    g.cities[&cid].buildings.contains(&crate::name!("mosque"))
}

fn price(g: &Game, cid: u32) -> f64 {
    g.building_faith_purchase_cost(0, cid, "mosque")
        .expect("the Mosque is for sale with the belief and a Temple")
}

#[cfg(any())]
fn the_worship_house_is_opt_in_in_both_controllers() {
    opt_in_off_in_both_controllers("religion-seat-builds-the-worship-house", |ai| {
        ai.religion_seat_builds_the_worship_house
    });
}

/// The worship building comes from the religion's own Worship belief, and a
/// religion without one has none.
#[cfg(any())]
fn the_worship_house_is_the_one_the_belief_unlocks() {
    let (mut g, _, _, _, _) = founder();
    assert_eq!(
        AdvancedAi::our_worship_building(&g, 0),
        Some(crate::name!("mosque"))
    );
    g.players[0].religion_beliefs = vec!["work_ethic".into(), "tithe".into()];
    assert_eq!(AdvancedAi::our_worship_building(&g, 0), None);
}

/// The corps' purchase city buys its Mosque once the bank covers the price
/// and the Inquisition's reserve, and the other city does not; the gene
/// off, or a bank one Faith short, buys nothing.
#[cfg(any())]
fn the_corps_city_buys_its_worship_house_first() {
    let (mut g, mut ai, lead, other, plan) = founder();
    let inquisition = ai.inquisition_faith_reserve(&g, 0);
    g.players[0].faith = price(&g, lead) + inquisition + 1.0;
    let mut off = g.clone();
    assert!(!ai.religion_seat_buys_the_worship_house(&mut off, 0, &plan));
    assert!(
        !holds_mosque(&off, lead) && !holds_mosque(&off, other),
        "gene off"
    );

    ai.enable_religion_seat_builds_the_worship_house();
    let mut short = g.clone();
    short.players[0].faith = price(&g, lead) + inquisition - 1.0;
    assert!(!ai.religion_seat_buys_the_worship_house(&mut short, 0, &plan));
    assert!(
        !holds_mosque(&short, lead),
        "a bank under the price buys nothing"
    );

    let cost = price(&g, lead);
    assert!(ai.religion_seat_buys_the_worship_house(&mut g, 0, &plan));
    assert!(holds_mosque(&g, lead), "the corps' city first");
    assert!(!holds_mosque(&g, other), "one purchase a turn");
    assert!(
        (g.players[0].faith - (inquisition + 1.0)).abs() < 1e-6,
        "the price of {cost} was paid"
    );
}

/// A later city buys only when the bank also covers the corps' Apostle
/// reserve.
#[cfg(any())]
fn a_later_city_keeps_the_corps_reserve() {
    let (mut g, mut ai, lead, other, plan) = founder();
    ai.enable_religion_seat_builds_the_worship_house();
    g.cities
        .get_mut(&lead)
        .unwrap()
        .buildings
        .push(crate::name!("mosque"));
    let reserve = ai.religion_seat_apostle_reserve(&g, 0) + ai.inquisition_faith_reserve(&g, 0);
    let mut short = g.clone();
    short.players[0].faith = price(&g, other) + reserve - 1.0;
    assert!(!ai.religion_seat_buys_the_worship_house(&mut short, 0, &plan));
    assert!(!holds_mosque(&short, other));
    g.players[0].faith = price(&g, other) + reserve + 1.0;
    assert!(ai.religion_seat_buys_the_worship_house(&mut g, 0, &plan));
    assert!(holds_mosque(&g, other));
}

/// An owed Temple comes first, and a religion with no Worship belief buys
/// nothing.
#[cfg(any())]
fn an_owed_temple_or_no_belief_buys_nothing() {
    let (mut g, mut ai, lead, other, plan) = founder();
    ai.enable_religion_seat_builds_the_worship_house();
    g.players[0].faith = 10_000.0;
    let mut owed = g.clone();
    owed.cities
        .get_mut(&other)
        .unwrap()
        .buildings
        .retain(|building| *building != crate::name!("temple"));
    assert!(!ai.religion_seat_buys_the_worship_house(&mut owed, 0, &plan));
    assert!(!holds_mosque(&owed, lead), "the Temple first");

    g.players[0].religion_beliefs = vec!["work_ethic".into(), "tithe".into()];
    assert!(!ai.religion_seat_buys_the_worship_house(&mut g, 0, &plan));
    assert!(!holds_mosque(&g, lead) && !holds_mosque(&g, other));
}

/// The threatened city is passed over, and the next city then needs the
/// corps' reserve too.
#[cfg(any())]
fn the_threatened_city_is_passed_over() {
    let (mut g, mut ai, lead, other, mut plan) = founder();
    ai.enable_religion_seat_builds_the_worship_house();
    plan.threatened_city = Some(lead);
    g.players[0].faith = 10_000.0;
    assert!(ai.religion_seat_buys_the_worship_house(&mut g, 0, &plan));
    assert!(
        !holds_mosque(&g, lead),
        "the threatened city is passed over"
    );
    assert!(holds_mosque(&g, other));
}

#[cfg(any())]
fn bbg_planning_founder_auto_buys_mosque_in_lead_corps_city_before_outlying_temples() {
    let mut options = crate::game::GameOptions::new(2, 60, 24, 936_313, 250, 0);
    options.base_ruleset = crate::setup::BaseRuleset::Bbg;
    let mut g = Game::new_with(options);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, (6, 8), None);
    g.found_city_for(0, (6, 16), None);
    g.found_city_for(1, (40, 8), None);
    g.players[0].religion = Some("Buddhism".into());
    g.players[0].religion_beliefs = vec!["work_ethic".into(), "tithe".into(), "mosque".into()];
    g.players[1].religion = Some("Hinduism".into());
    for cid in g.player_city_ids(0) {
        install_test_district(&mut g, cid, "holy_site");
        let city = g.cities.get_mut(&cid).unwrap();
        city.pressure.insert("Buddhism".into(), 1_000.0);
        city.buildings.push(crate::name!("shrine"));
        city.buildings.push(crate::name!("temple"));
        city.pop = 5;
    }
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].civics.insert(crate::name!("theology"));
    g.current = 0;
    g.turn = 100;

    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.skip_opening_book();
    assert!(!ai.religion_seat_builds_the_worship_house);
    let order = ai.founder_purchase_order(&g, 0);
    let (lead, other) = (order[0], order[1]);
    // Outlying city has no Temple yet; BBG Mosque still buys in lead city.
    g.cities
        .get_mut(&other)
        .unwrap()
        .buildings
        .retain(|b| *b != crate::name!("temple"));
    let inquisition = ai.inquisition_faith_reserve(&g, 0);
    g.players[0].faith = price(&g, lead) + inquisition + 1.0;
    let plan = StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 4,
        assessed_turn: g.turn,
    };

    assert!(ai.religion_seat_buys_the_worship_house(&mut g, 0, &plan));
    assert!(
        holds_mosque(&g, lead),
        "BBG planning founder buys Mosque (+2 charges + free Missionary) in lead corps city without opt-in"
    );
    assert!(!holds_mosque(&g, other));
}
