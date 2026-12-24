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

fn row(religion: Option<&str>, followers: i32, pressure: f64, per_turn: f64) -> ObservedCityFaith {
    ObservedCityFaith {
        religion: religion.map(String::from),
        followers,
        pressure,
        per_turn,
    }
}

#[cfg(any())]
fn an_apostle_takes_sais_before_scouting_and_the_next_one_leaves_it_alone() {
    // civvis-t12-20261220T161342Z, turn 126. The Apostle walked away and
    // Sais stayed Taoist for six turns. A charge gives us 2,358 against
    // 2,308.3125, 17.5 and 100 after incoming pressure. We take five of
    // ten citizens and win the tie even with less than half the pressure.
    let (mut g, ai, cid, a, b) = fixture();
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 10;
    city.pressure.clear();
    city.pressure.insert("Taoism".into(), 100.0);
    Arc::make_mut(&mut g.observed_city_faiths).insert(
        cid,
        vec![
            row(None, 0, 100.0, 0.0),
            row(Some("Taoism"), 6, 3021.75, 42.0),
            row(Some(FAITH), 4, 2138.0, 38.0),
            row(Some("Orthodoxy"), 0, 22.0, 1.0),
        ],
    );
    let banner = g.observed_city_faiths.clone();
    assert!(ai.convert_before_scouting(&mut g, 0, a, FAITH));
    assert_eq!(g.units[&a].charges, 2);
    assert_eq!(forecast(&g, &ai, b), BTreeSet::from([cid]));
    assert!(!ai.convert_before_scouting(&mut g, 0, b, FAITH));
    assert_eq!(g.units[&b].charges, 3);
    assert_eq!(g.observed_city_faiths, banner);
    assert_eq!(g.city_religion(&g.cities[&cid]), Some("Taoism"));
}

#[cfg(any())]
fn a_pressure_lead_can_lose_its_last_remainder_seat_to_another_faith() {
    // After eviction our 220 wins two of three against 75 and 100. Add
    // 15 to the rival and each row gets one citizen, although 220 > 90 + 100.
    let (mut g, ai, cid, a, b) = fixture();
    g.cities.get_mut(&cid).unwrap().pop = 3;
    Arc::make_mut(&mut g.observed_city_faiths).insert(
        cid,
        vec![
            row(None, 1, 100.0, 0.0),
            row(Some("Shinto"), 2, 100.0, 15.0),
        ],
    );
    assert!(!ai.convert_before_scouting(&mut g, 0, a, FAITH));
    g.apply(0, &Action::Spread { unit: a }).unwrap();
    assert!(forecast(&g, &ai, b).is_empty());
}

#[cfg(any())]
fn a_new_faith_gets_its_own_row_even_when_it_precedes_an_established_rival() {
    let (mut g, ai, cid, a, b) = fixture();
    Arc::make_mut(&mut g.observed_city_faiths).insert(
        cid,
        vec![
            row(Some("Taoism"), 0, 0.0, 36.0),
            row(Some(FAITH), 0, 0.0, 50.0),
            row(Some("Shinto"), 8, 240.0, 8.0),
        ],
    );
    g.apply(0, &Action::Spread { unit: a }).unwrap();
    // 220 / 188 / 36 still gives four followers. Merging 36 into the
    // existing rival would make it the winner with 224.
    assert_eq!(forecast(&g, &ai, b), BTreeSet::from([cid]));
    Arc::make_mut(&mut g.observed_city_faiths)
        .get_mut(&cid)
        .unwrap()[0]
        .per_turn = 120.0;
    assert!(forecast(&g, &ai, b).is_empty());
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

/// A Missionary at (12, 7) beside TARGET, and a rival Missionary that stands in
/// TARGET's ring on the way to OTHER, two tiles from it.
fn beside_a_rival_spreader(rival: Pos) -> (Game, AdvancedAi, u32, u32) {
    let (mut g, ai, cid, a, b) = fixture();
    g.remove_unit(a);
    g.remove_unit(b);
    let ours = g.spawn_test_unit("missionary", 0, (12, 7));
    let theirs = g.spawn_test_unit("missionary", 1, rival);
    for (id, faith) in [(ours, FAITH), (theirs, "Shinto")] {
        let u = g.units.get_mut(&id).unwrap();
        u.religion = Some(faith.to_string());
        u.charges = 3;
        u.moves_left = 4.0;
        u.hp = 100;
    }
    (g, ai, cid, ours)
}

/// civvis-20261224T014001Z, turn 58: a Missionary beside Lisbon stepped to
/// another tile beside Lisbon, next to a rival Missionary, and had no Movement
/// left to spread with.
#[cfg(any())]
fn a_missionary_spreads_before_a_step_that_a_rival_zone_would_end() {
    let (mut g, ai, cid, ours) = beside_a_rival_spreader((13, 8));
    let here = g.units[&ours].pos;
    let beside: Vec<Pos> = g
        .nbrs(here)
        .into_iter()
        .filter(|to| spread_target(&g, *to) == Some(cid) && g.can_move(ours, *to))
        .collect();
    let stops: Vec<Pos> = beside
        .iter()
        .copied()
        .filter(|to| g.zone_spends_all_movement_at(ours, *to))
        .collect();
    let free: Vec<Pos> = beside
        .iter()
        .copied()
        .filter(|to| !stops.contains(to))
        .collect();
    assert!(!stops.is_empty() && !free.is_empty(), "{stops:?} {free:?}");

    // The engine agrees with the question asked of it.
    let mut walked = g.clone();
    walked
        .apply(
            0,
            &Action::Move {
                unit: ours,
                to: stops[0],
            },
        )
        .unwrap();
    assert_eq!(walked.units[&ours].moves_left, 0.0);
    assert!(walked.apply(0, &Action::Spread { unit: ours }).is_err());

    // A step outside the zone keeps its Movement, so nothing changes.
    assert!(!ai.spreads_before_a_zone_ends_its_turn(&mut g, 0, ours, free[0]));
    assert_eq!(g.units[&ours].charges, 3);

    // On its last charge the unit is left to the rules that keep it.
    let mut last = g.clone();
    last.units.get_mut(&ours).unwrap().charges = 1;
    assert!(!ai.spreads_before_a_zone_ends_its_turn(&mut last, 0, ours, stops[0]));

    // Off a live board the rule is silent.
    let mut native = g.clone();
    Arc::make_mut(&mut native.host_observed).clear();
    assert!(!ai.spreads_before_a_zone_ends_its_turn(&mut native, 0, ours, stops[0]));

    // A city that already follows us does not take the charge.
    let mut ours_already = g.clone();
    let city = ours_already.cities.get_mut(&cid).unwrap();
    city.pressure.clear();
    city.pressure.insert(FAITH.into(), 900.0);
    assert!(!ai.spreads_before_a_zone_ends_its_turn(&mut ours_already, 0, ours, stops[0]));

    assert!(ai.spreads_before_a_zone_ends_its_turn(&mut g, 0, ours, stops[0]));
    assert_eq!(g.units[&ours].charges, 2);
    assert_eq!(g.units[&ours].pos, here, "it spread from where it stood");
}

#[cfg(any())]
fn a_marching_missionary_spends_the_charge_only_when_the_zone_is_on_its_way() {
    let (mut g, ai, cid, ours) = beside_a_rival_spreader((13, 8));
    let here = g.units[&ours].pos;
    let mut clear = g.clone();
    let rival = clear
        .units
        .values()
        .find(|unit| unit.owner == 1)
        .map(|unit| unit.id)
        .unwrap();
    clear.remove_unit(rival);
    assert!(ai.quiet_march_step(&mut clear, 0, ours, OTHER, 1));
    assert_ne!(clear.units[&ours].pos, here);
    assert_eq!(clear.units[&ours].charges, 3);

    assert!(ai.quiet_march_step(&mut g, 0, ours, OTHER, 1));
    assert_eq!(g.units[&ours].pos, here);
    assert_eq!(g.units[&ours].charges, 2);
    assert_eq!(spread_target(&g, here), Some(cid));
}
