//! `upkeep-spares-the-amenity-repair`: unit tests.
use super::super::test_support::opt_in_off_in_both_controllers;
use super::super::upkeep_waits_for_the_income::UPKEEP_FROM_STANDARD_TURN;
use super::super::*;
use crate::game::install_test_district;

const TAG: &str = "upkeep-spares-the-amenity-repair";

/// Four cities of ours and one of the rival's, late enough for the upkeep
/// gate, a Conquest plan, Games and Recreation and Natural History adopted,
/// and an Entertainment Complex with its Arena in the first city, so the Zoo
/// can be queued there. Income -3 on 40 Gold banked: a 2-Gold Zoo takes the
/// projection to -5, which 40 Gold does not carry for fifteen turns, while
/// the Zoo's own upkeep for fifteen turns (30) is covered.
fn fixture() -> (Game, [u32; 4], StrategicPlan, Item) {
    let mut g = Game::new_full(2, 40, 24, 744_801, 250, 0, false);
    let cities = [(8, 12), (12, 12), (8, 16), (16, 12)].map(|at| g.found_city_for(0, at, None));
    g.found_city_for(1, (32, 12), None);
    g.current = 0;
    g.turn = g.standard_duration(UPKEEP_FROM_STANDARD_TURN) + 10;
    g.players[0].civics.extend([
        crate::name!("games_recreation"),
        crate::name!("natural_history"),
    ]);
    g.players[0].gold = 40.0;
    g.players[0].gold_per_turn = -3.0;
    let host = cities[0];
    install_test_district(&mut g, host, "entertainment_complex");
    g.cities
        .get_mut(&host)
        .unwrap()
        .buildings
        .push(crate::name!("arena"));
    let zoo = Item::Building {
        building: crate::name!("zoo"),
    };
    assert!(g.can_produce(0, host, &zoo));
    assert!(
        AdvancedAi::item_added_upkeep(&g, &zoo) > 0.0,
        "the Zoo needs upkeep"
    );
    let plan = StrategicPlan {
        strategy: GrandStrategy::Conquest,
        target_player: Some(1),
        target_city: g.player_city_ids(1).first().copied(),
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
        rush: false,
    };
    (g, cities, plan, zoo)
}

/// Each city's Amenity surplus, as the host reports it.
fn observe(g: &mut Game, cities: [u32; 4], surpluses: [i64; 4]) {
    std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments).clear();
    for (city, surplus) in cities.into_iter().zip(surpluses) {
        let modeled = g.city_amenity_surplus(&g.cities[&city]);
        std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments)
            .insert(city, surplus - modeled);
    }
}

/// A Domination seat with the upkeep gate on, recording its journal.
fn seat(spares: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_upkeep_waits_for_the_income();
    if spares {
        ai.enable_upkeep_spares_the_amenity_repair();
    }
    ai.base.journal = crate::reasoning::Journal::recording();
    ai
}

fn journaled(ai: &AdvancedAi) -> usize {
    ai.journal()
        .since(0)
        .thoughts
        .iter()
        .filter(|thought| thought.detail.contains(TAG))
        .count()
}

#[cfg(any())]
fn upkeep_spares_the_amenity_repair_ships_off_and_is_registered() {
    opt_in_off_in_both_controllers(TAG, |ai| ai.upkeep_spares_the_amenity_repair);
}

/// Every city short and four Amenities missing: off, the Zoo waits for the
/// income and the governor would set it aside; on, it goes ahead, and the
/// journal names the gene.
#[cfg(any())]
fn the_zoo_goes_through_the_upkeep_wait_in_a_widespread_crisis() {
    let (mut g, cities, plan, zoo) = fixture();
    observe(&mut g, cities, [-1, -1, -1, -1]);
    assert!(AdvancedAi::widespread_amenity_crisis(&g, 0));
    let host = cities[0];

    let off = seat(false);
    assert!(off.upkeep_waits_for(&g, 0, host, &zoo, false, &plan));
    assert!(off.upkeep_wait_preempts(&g, 0, host, &zoo, &plan));
    assert_eq!(journaled(&off), 0);

    let on = seat(true);
    assert!(!on.upkeep_waits_for(&g, 0, host, &zoo, false, &plan));
    assert!(!on.upkeep_wait_preempts(&g, 0, host, &zoo, &plan));
    assert!(journaled(&on) > 0, "the waiver is journaled");
}

/// The same crisis: a soldier still waits for the income.
#[cfg(any())]
fn a_soldier_still_waits_in_the_crisis() {
    let (mut g, cities, plan, _) = fixture();
    observe(&mut g, cities, [-1, -1, -1, -1]);
    let tank = Item::Unit {
        unit: crate::name!("tank"),
    };
    assert!(AdvancedAi::item_added_upkeep(&g, &tank) > 0.0);
    let on = seat(true);
    assert!(on.upkeep_waits_for(&g, 0, cities[1], &tank, false, &plan));
    assert_eq!(journaled(&on), 0);
}

/// One city short of four: no widespread crisis, so the Zoo waits.
#[cfg(any())]
fn outside_a_widespread_crisis_the_zoo_still_waits() {
    let (mut g, cities, plan, zoo) = fixture();
    observe(&mut g, cities, [0, 0, 0, -1]);
    assert!(!AdvancedAi::widespread_amenity_crisis(&g, 0));
    let on = seat(true);
    assert!(on.upkeep_waits_for(&g, 0, cities[0], &zoo, false, &plan));
    assert_eq!(journaled(&on), 0);
}

/// The crisis holds, but 20 Gold banked does not carry the Zoo's own 2 Gold
/// for fifteen turns: it waits.
#[cfg(any())]
fn a_treasury_short_of_the_zoos_own_upkeep_still_holds_it() {
    let (mut g, cities, plan, zoo) = fixture();
    observe(&mut g, cities, [-1, -1, -1, -1]);
    g.players[0].gold = 20.0;
    let on = seat(true);
    assert!(on.upkeep_waits_for(&g, 0, cities[0], &zoo, false, &plan));
    assert_eq!(journaled(&on), 0);
}
