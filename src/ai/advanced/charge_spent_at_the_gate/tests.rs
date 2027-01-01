//! What the gate must take, what it must leave, and what still comes first.

use super::*;
use crate::game::ObservedCityFaith;
use std::sync::Arc;

const FAITH: &str = "Buddhism";
const TARGET: Pos = (12, 8);
const GATE: Pos = (11, 8);

/// A Religion seat, two rivals of another faith with one city each on open
/// grassland, and one Apostle with three charges beside the first city.
fn fixture() -> (Game, AdvancedAi, u32, u32) {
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
    // An enhanced religion: nothing is left for an Apostle to evangelize.
    g.players[0].religion_beliefs = ["choral_music", "pilgrimage", "holy_order", "mosque"]
        .map(crate::name::Name::new)
        .into_iter()
        .collect();
    let city = g.cities.get_mut(&home).unwrap();
    city.pressure.insert(FAITH.into(), 500.0);
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    for (id, religion) in [(0, FAITH), (1, "Shinto"), (2, "Shinto")] {
        Arc::make_mut(&mut g.observed_majority_religion).insert(id, religion.into());
    }
    for (owner, pos) in [(1, TARGET), (2, (19, 8))] {
        g.record_contact(0, owner);
        let cid = g.place_city(owner, pos, None);
        Arc::make_mut(&mut g.host_observed).insert(pos);
        Arc::make_mut(&mut g.observed_city_religion_markers).insert(cid);
        press(&mut g, cid, 240.0);
    }
    let cid = g.city_at(TARGET).unwrap();
    let apostle = spreader(&mut g, "apostle", GATE, 3);
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_counts_the_pressure();
    ai.enable_charge_spent_at_the_gate();
    (g, ai, cid, apostle)
}

/// Eight Citizens of another faith under `pressure`, in the city and on its
/// banner.
fn press(g: &mut Game, cid: u32, pressure: f64) {
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 8;
    city.pressure.clear();
    city.pressure.insert("Shinto".into(), pressure);
    Arc::make_mut(&mut g.observed_city_faiths).insert(
        cid,
        vec![ObservedCityFaith {
            religion: Some("Shinto".into()),
            followers: 8,
            pressure,
            per_turn: 8.0,
        }],
    );
}

fn spreader(g: &mut Game, kind: &str, pos: Pos, charges: i32) -> u32 {
    let uid = g.spawn_test_unit(kind, 0, pos);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.religion = Some(FAITH.to_string());
    unit.charges = charges;
    unit.moves_left = 4.0;
    unit.hp = 100;
    uid
}

fn spreads(ai: &AdvancedAi, g: &Game, uid: u32) -> bool {
    let mut g = g.clone();
    let before = g.units[&uid].charges;
    let spent = ai.spends_its_charge_at_the_gate(&mut g, 0, uid, true);
    let after = g.units.get(&uid).map_or(0, |unit| unit.charges);
    assert_eq!(
        spent,
        after == before - 1,
        "a charge goes with a true answer"
    );
    spent
}

/// Timbuktu, 20261225T042810Z turn 117: beside an owed city, with Movement
/// and charges in hand.
#[test]
fn a_spreader_beside_an_owed_city_spends_a_charge_there() {
    let (g, mut ai, _, apostle) = fixture();
    assert!(spreads(&ai, &g, apostle));

    // A defensive turn, or the gene off: unchanged.
    assert!(!ai.spends_its_charge_at_the_gate(&mut g.clone(), 0, apostle, false));
    ai.disable_charge_spent_at_the_gate();
    assert!(!spreads(&ai, &g, apostle));
}

#[test]
fn another_seat_or_a_finished_city_keeps_the_charge() {
    let (g, ai, cid, apostle) = fixture();

    // The seat is after another victory.
    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_charge_spent_at_the_gate();
    assert!(!spreads(&science, &g, apostle));

    // The city follows our faith already.
    let mut ours = g.clone();
    let city = ours.cities.get_mut(&cid).unwrap();
    city.pressure.clear();
    city.pressure.insert(FAITH.into(), 500.0);
    Arc::make_mut(&mut ours.observed_city_faiths).insert(
        cid,
        vec![ObservedCityFaith {
            religion: Some(FAITH.into()),
            followers: 8,
            pressure: 500.0,
            per_turn: 8.0,
        }],
    );
    assert!(!spreads(&ai, &ours, apostle));

    // No Movement left, or no city beside it.
    let mut spent = g.clone();
    spent.units.get_mut(&apostle).unwrap().moves_left = 0.0;
    assert!(!spreads(&ai, &spent, apostle));
    let mut away = g.clone();
    let far = spreader(&mut away, "missionary", (8, 8), 3);
    assert!(!spreads(&ai, &away, far));
}

/// A city that takes more than five charges is left to the campaign's plan.
#[test]
fn a_city_out_of_reach_of_its_charges_is_left_to_the_plan() {
    let (mut g, ai, cid, apostle) = fixture();
    press(&mut g, cid, 20_000.0);
    assert!(!spreads(&ai, &g, apostle));
}

/// The last charge stays with a small corps unless it flips the city; a large
/// corps has charges to spare.
#[test]
fn the_last_charge_is_spent_by_a_large_corps_or_on_a_flip() {
    let (mut g, ai, cid, apostle) = fixture();
    press(&mut g, cid, 600.0);
    g.units.get_mut(&apostle).unwrap().charges = 1;
    assert!(!spreads(&ai, &g, apostle), "one spreader keeps it");

    let mut large = g.clone();
    for step in 0..5 {
        spreader(&mut large, "missionary", (2, 4 + step), 3);
    }
    assert!(
        spreads(&ai, &large, apostle),
        "six spreaders have charges to spare"
    );

    press(&mut g, cid, 100.0);
    assert!(spreads(&ai, &g, apostle), "this one flips the city");
}

/// The second Apostle leaves a city this turn's first spread already flips.
#[test]
fn a_flip_already_ordered_is_not_paid_twice() {
    let (mut g, ai, cid, first) = fixture();
    press(&mut g, cid, 100.0);
    let second = spreader(&mut g, "apostle", (13, 8), 3);
    assert!(ai.spends_its_charge_at_the_gate(&mut g, 0, first, true));
    assert!(!spreads(&ai, &g, second));
}

#[test]
fn large_no_barbarians_planning_auto_arms_religion_spread_execution() {
    let mut g = Game::new_full(6, 74, 46, 917_069, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.current = 0;
    g.at_war.clear();
    g.victory_conditions.religious = true;
    let home = g.place_city(0, (8, 8), None);
    g.players[0].techs.insert(crate::name!("astrology"));
    g.players[0].religion = Some(FAITH.into());
    g.players[0].religion_beliefs = ["choral_music", "pilgrimage", "holy_order", "mosque"]
        .map(crate::name::Name::new)
        .into_iter()
        .collect();
    g.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert(FAITH.into(), 500.0);
    crate::game::install_test_district(&mut g, home, "holy_site");
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    for (id, religion) in [(0, FAITH), (1, "Shinto"), (2, "Shinto")] {
        Arc::make_mut(&mut g.observed_majority_religion).insert(id, religion.into());
    }
    for (owner, pos) in [(1, TARGET), (2, (24, 8))] {
        g.record_contact(0, owner);
        let cid = g.place_city(owner, pos, None);
        Arc::make_mut(&mut g.host_observed).insert(pos);
        Arc::make_mut(&mut g.observed_city_religion_markers).insert(cid);
        press(&mut g, cid, 240.0);
    }
    let apostle = spreader(&mut g, "apostle", GATE, 3);
    let ai = AdvancedAi::targeting(VictoryTarget::Religion);
    assert!(!ai.charge_spent_at_the_gate);
    assert!(!ai.stalled_spreader_braves_the_march);
    assert!(!ai.religion_seat_first_shrine);

    // 1. charge-spent-at-the-gate auto-arms on large No-Barbarians boards.
    assert!(spreads(&ai, &g, apostle));

    // 2. stalled-spreader-braves-the-march auto-arms after 3 consecutive holds.
    for turn in 40..43 {
        g.turn = turn;
        ai.record_spreader_hold(&g, apostle);
    }
    assert!(ai.spreader_braves_the_march(&g, apostle));

    // 3. religion-seat-first-shrine auto-arms for the founded Holy Site city.
    let plan = StrategicPlan {
        strategy: GrandStrategy::Religion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: g.turn,
    };
    assert_eq!(
        ai.first_shrine_choice(&g, 0, &plan),
        Some((
            home,
            Item::Building {
                building: crate::name!("shrine")
            }
        ))
    );

    // Barbarian-enabled boards stay opt-in only.
    g.barb_pid = Some(6);
    assert!(!spreads(&ai, &g, apostle));
    assert!(!ai.spreader_braves_the_march(&g, apostle));
    assert_eq!(ai.first_shrine_choice(&g, 0, &plan), None);
}

#[test]
fn large_nobarb_gate_skips_won_transit_civ_unless_assigned_to_widen_it() {
    let mut g = Game::new_full(6, 74, 46, 917_073, 250, 0, false);
    g.units.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
    }
    g.current = 0;
    g.at_war.clear();
    g.victory_conditions.religious = true;
    let home = g.place_city(0, (6, 8), None);
    g.players[0].religion = Some(FAITH.into());
    g.players[0].religion_beliefs = ["choral_music", "pilgrimage", "holy_order", "mosque"]
        .map(crate::name::Name::new)
        .into_iter()
        .collect();
    g.cities
        .get_mut(&home)
        .unwrap()
        .pressure
        .insert(FAITH.into(), 500.0);
    g.players[0].explored.extend(g.map.tiles.keys().copied());

    // Civ 1 is already buffered (4 of 5 cities follow our faith, `>= 5/2 + 2`);
    // Civ 2 is the final unconverted holdout farther east, and the other three
    // rivals are converted.
    Arc::make_mut(&mut g.observed_majority_religion).insert(0, FAITH.into());
    Arc::make_mut(&mut g.observed_majority_religion).insert(1, FAITH.into());
    Arc::make_mut(&mut g.observed_majority_religion).insert(2, "Shinto".into());
    for rival in 3..6 {
        Arc::make_mut(&mut g.observed_majority_religion).insert(rival, FAITH.into());
    }
    g.record_contact(0, 1);
    g.record_contact(0, 2);
    for pos in [(14, 8), (14, 13), (14, 18), (14, 23)] {
        let won_cid = g.place_city(1, pos, None);
        Arc::make_mut(&mut g.host_observed).insert(pos);
        Arc::make_mut(&mut g.observed_city_religion_markers).insert(won_cid);
        let city = g.cities.get_mut(&won_cid).unwrap();
        city.pop = 8;
        city.pressure.insert(FAITH.into(), 500.0);
        Arc::make_mut(&mut g.observed_city_faiths).insert(
            won_cid,
            vec![ObservedCityFaith {
                religion: Some(FAITH.into()),
                followers: 8,
                pressure: 500.0,
                per_turn: 8.0,
            }],
        );
    }
    let transit_minority = g.place_city(1, (20, 8), None);
    Arc::make_mut(&mut g.host_observed).insert((20, 8));
    Arc::make_mut(&mut g.observed_city_religion_markers).insert(transit_minority);
    press(&mut g, transit_minority, 240.0);

    let holdout = g.place_city(2, (36, 8), None);
    Arc::make_mut(&mut g.host_observed).insert((36, 8));
    Arc::make_mut(&mut g.observed_city_religion_markers).insert(holdout);
    press(&mut g, holdout, 240.0);

    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_counts_the_pressure();
    ai.enable_religion_finishes_majorities();
    ai.enable_spare_charges_hold_the_majority();
    assert!(ai.religion_campaign_releases_civ(&g, 1, FAITH));
    assert!(!ai.religion_campaign_releases_civ(&g, 2, FAITH));

    // Front-most Apostle at (21, 8) is assigned to the unconverted holdout
    // (Civ 2 at (36, 8)), while the second Apostle at (19, 8) gets the spare
    // widening errand on Civ 1's minority city ((20, 8)).
    let marcher = spreader(&mut g, "apostle", (21, 8), 5);
    let widener = spreader(&mut g, "apostle", (19, 8), 5);
    for step in 0..4 {
        spreader(&mut g, "apostle", (6 + step, 12), 5);
    }
    assert_eq!(ai.corps_errand(&g, 0, marcher, FAITH), Some((36, 8)));
    assert!(!spreads(&ai, &g, marcher));
    assert_eq!(ai.corps_errand(&g, 0, widener, FAITH), Some((20, 8)));
    assert!(spreads(&ai, &g, widener));

    // With four rivals still to convert it is no match point, also while we
    // have not met three of them, or are at war with them.
    let mut early = g.clone();
    for rival in 3..6 {
        Arc::make_mut(&mut early.observed_majority_religion).insert(rival, "Shinto".into());
    }
    assert!(spreads(&ai, &early, marcher));
    for rival in 3..6 {
        early.record_contact(0, rival);
        early.at_war.insert((0, rival));
    }
    assert!(spreads(&ai, &early, marcher));

    // Once Civ 2 is also converted, any passing spreader with spare charges
    // spends at the gate as before.
    Arc::make_mut(&mut g.observed_majority_religion).insert(2, FAITH.into());
    g.cities.get_mut(&holdout).unwrap().pressure.clear();
    g.cities
        .get_mut(&holdout)
        .unwrap()
        .pressure
        .insert(FAITH.into(), 500.0);
    Arc::make_mut(&mut g.observed_city_faiths).insert(
        holdout,
        vec![ObservedCityFaith {
            religion: Some(FAITH.into()),
            followers: 8,
            pressure: 500.0,
            per_turn: 8.0,
        }],
    );
    g.turn = 3;
    assert!(spreads(&ai, &g, marcher));
}
