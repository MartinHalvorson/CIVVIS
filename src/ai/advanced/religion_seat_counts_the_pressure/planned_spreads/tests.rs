//! Earlier commitments can cover a banner but must never change the host's
//! reading, spend another charge themselves, or carry into the next turn.

use super::*;
use crate::game::ObservedCityFaith;
use std::sync::Arc;

const FAITH: &str = "Buddhism";
const TARGET: Pos = (12, 8);
const OTHER: Pos = (19, 8);

fn fixture() -> (Game, AdvancedAi, u32, u32, u32) {
    let mut g = Game::new_full(3, 32, 18, 917_061, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.current = 0;
    g.at_war.clear();
    g.victory_conditions.religious = true;
    let home = g.place_city(0, (4, 8), None);
    g.players[0].religion = Some(FAITH.into());
    g.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert(FAITH.into(), 500.0);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    for (id, religion) in [(0, FAITH), (1, "Shinto"), (2, "Shinto")] {
        Arc::make_mut(&mut g.observed_majority_religion).insert(id, religion.into());
    }
    for (owner, pos) in [(1, TARGET), (2, OTHER)] {
        g.record_contact(0, owner);
        let cid = g.place_city(owner, pos, None);
        let city = g.cities.get_mut(&cid).unwrap();
        city.pop = 8;
        city.pressure.insert("Shinto".into(), 240.0);
        Arc::make_mut(&mut g.host_observed).insert(pos);
        Arc::make_mut(&mut g.observed_city_religion_markers).insert(cid);
        Arc::make_mut(&mut g.observed_city_faiths).insert(
            cid,
            vec![ObservedCityFaith {
                religion: Some("Shinto".into()),
                followers: 8,
                pressure: 240.0,
                per_turn: 8.0,
            }],
        );
    }
    let cid = g.city_at(TARGET).unwrap();
    let a = g.spawn_test_unit("apostle", 0, (11, 8));
    let b = g.spawn_test_unit("apostle", 0, (13, 8));
    for id in [a, b] {
        let u = g.units.get_mut(&id).unwrap();
        u.religion = Some(FAITH.to_string());
        u.charges = 3;
        u.moves_left = 4.0;
        u.hp = 100;
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_counts_the_pressure();
    (g, ai, cid, a, b)
}

fn forecast(g: &Game, ai: &AdvancedAi, uid: u32) -> BTreeSet<u32> {
    let plan = ai.religion_seat_pressure_plan(g, 0, uid, FAITH);
    ai.planned_conversions(g, 0, FAITH, &plan)
}

#[cfg(any())]
fn two_apostles_do_not_buy_the_same_one_charge_conversion() {
    let (mut g, ai, cid, a, b) = fixture();
    let mut alone = g.clone();
    assert!(ai.advanced_missionary_step(&mut alone, 0, b, true));
    assert_eq!(alone.units[&b].charges, 2);
    assert!(forecast(&g, &ai, b).is_empty());
    g.apply(0, &Action::Spread { unit: a }).unwrap();
    assert_eq!(forecast(&g, &ai, b), BTreeSet::from([cid]));
    assert_eq!(g.city_religion(&g.cities[&cid]), Some("Shinto"));
    assert!(ai.advanced_missionary_step(&mut g, 0, b, true));
    assert_eq!(g.units[&b].charges, 3);
    assert!(g.wdist(g.units[&b].pos, OTHER) < g.wdist((13, 8), OTHER));
    g.apply(0, &Action::EndTurn).unwrap();
    assert!(forecast(&g, &ai, b).is_empty());
}

#[cfg(any())]
fn keep_the_original_spread_if_the_alternative_would_cross_a_war_front() {
    let (mut g, ai, cid, a, b) = fixture();
    g.at_war.insert((0, 2));
    g.apply(0, &Action::Spread { unit: a }).unwrap();
    assert_eq!(forecast(&g, &ai, b), BTreeSet::from([cid]));
    assert!(ai.advanced_missionary_step(&mut g, 0, b, true));
    assert_eq!(g.units[&b].charges, 2);
}

#[cfg(any())]
fn partial_spreads_add_but_passive_pressure_can_still_call_for_another() {
    let (mut g, ai, cid, a, b) = fixture();
    Arc::make_mut(&mut g.observed_city_faiths)
        .get_mut(&cid)
        .unwrap()[0]
        .per_turn = 55.0;
    g.apply(0, &Action::Spread { unit: a }).unwrap();
    assert!(forecast(&g, &ai, b).is_empty());
    Arc::make_mut(&mut g.observed_city_faiths)
        .get_mut(&cid)
        .unwrap()[0]
        .pressure = 540.0;
    assert!(forecast(&g, &ai, b).is_empty());
    g.apply(0, &Action::Spread { unit: b }).unwrap();
    assert_eq!(forecast(&g, &ai, a), BTreeSet::from([cid]));
}

#[cfg(any())]
fn an_unknown_target_or_consumed_actor_cannot_reserve_a_conversion() {
    let (mut g, mut ai, cid, a, b) = fixture();
    g.apply(0, &Action::Spread { unit: a }).unwrap();
    let mut unknown = g.clone();
    Arc::make_mut(&mut unknown.observed_city_religion_markers).remove(&cid);
    assert!(forecast(&unknown, &ai, b).is_empty());
    let mut missing = g.clone();
    missing.remove_unit(a);
    assert!(forecast(&missing, &ai, b).is_empty());
    let plan = ai.religion_seat_pressure_plan(&g, 0, b, FAITH);
    assert!(ai.planned_conversions(&g, 0, "Shinto", &plan).is_empty());
    ai.disable_religion_seat_counts_the_pressure();
    assert!(ai.planned_conversions(&g, 0, FAITH, &plan).is_empty());
}
