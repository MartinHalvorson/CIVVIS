//! Who gets which city, who keeps it, and when a won rival is worked on.

use super::*;
use crate::game::ObservedCityFaith;
use std::sync::Arc;

const FAITH: &str = "Buddhism";
/// The open city of the rival already won.
const WON: Pos = (12, 5);
/// The one city of the rival still to convert.
const OWED: Pos = (26, 12);

/// A Religion seat and two rivals on open grassland. Rival 1 follows our faith
/// in two of its three cities; rival 2 has one city of another faith.
fn fixture() -> (Game, AdvancedAi) {
    let mut g = Game::new_full(3, 40, 20, 917_061, 250, 0, false);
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
    for (id, religion) in [(0, FAITH), (1, FAITH), (2, "Shinto")] {
        Arc::make_mut(&mut g.observed_majority_religion).insert(id, religion.into());
    }
    for (owner, pos, faith) in [
        (1, WON, "Shinto"),
        (1, (12, 10), FAITH),
        (1, (12, 15), FAITH),
        (2, OWED, "Shinto"),
    ] {
        g.record_contact(0, owner);
        let cid = g.place_city(owner, pos, None);
        Arc::make_mut(&mut g.host_observed).insert(pos);
        Arc::make_mut(&mut g.observed_city_religion_markers).insert(cid);
        press(&mut g, cid, faith, 240.0);
    }
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_counts_the_pressure();
    ai.enable_religion_finishes_majorities();
    ai.enable_charge_spent_at_the_gate();
    ai.enable_spare_charges_hold_the_majority();
    (g, ai)
}

/// Eight Citizens of `faith` under `pressure`, in the city and on its banner.
fn press(g: &mut Game, cid: u32, faith: &str, pressure: f64) {
    let city = g.cities.get_mut(&cid).unwrap();
    city.pop = 8;
    city.pressure.clear();
    city.pressure.insert(faith.into(), pressure);
    Arc::make_mut(&mut g.observed_city_faiths).insert(
        cid,
        vec![ObservedCityFaith {
            religion: Some(faith.into()),
            followers: 8,
            pressure,
            per_turn: 0.0,
        }],
    );
}

fn spreader(g: &mut Game, pos: Pos, charges: i32) -> u32 {
    let uid = g.spawn_test_unit("apostle", 0, pos);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.religion = Some(FAITH.to_string());
    unit.charges = charges;
    unit.moves_left = 4.0;
    unit.hp = 100;
    uid
}

fn errand(ai: &AdvancedAi, g: &Game, uid: u32) -> Option<Pos> {
    ai.corps_errand(g, 0, uid, FAITH)
}

/// A fresh turn on the same board: errands are handed out once a turn.
fn next_turn(g: &mut Game) {
    g.turn += 1;
}

#[cfg(any())]
fn the_rival_still_owed_is_served_first_and_the_rest_widen() {
    let (mut g, mut ai) = fixture();
    let near = spreader(&mut g, (22, 12), 3);
    let far = spreader(&mut g, (15, 6), 3);
    assert_eq!(errand(&ai, &g, near), Some(OWED));
    assert_eq!(errand(&ai, &g, far), Some(WON));

    // The nearest spreader is alone: the rival still owed has it.
    next_turn(&mut g);
    g.units.remove(&near);
    assert_eq!(errand(&ai, &g, far), Some(OWED));

    // Another victory, or the gene off: no errands.
    next_turn(&mut g);
    ai.disable_spare_charges_hold_the_majority();
    assert_eq!(errand(&ai, &g, far), None);
    let mut science = AdvancedAi::targeting(VictoryTarget::Science);
    science.enable_spare_charges_hold_the_majority();
    assert_eq!(errand(&science, &g, far), None);
}

/// 20261225T042810Z turns 162-174: the corps turned round with every majority
/// won or lost.
#[cfg(any())]
fn a_spreader_keeps_its_city_until_another_is_much_sooner_there() {
    let (mut g, ai) = fixture();
    let first = spreader(&mut g, (22, 12), 3);
    let second = spreader(&mut g, (16, 6), 3);
    assert_eq!(errand(&ai, &g, first), Some(OWED));
    assert_eq!(errand(&ai, &g, second), Some(WON));

    // The second is a turn nearer the owed city now, and the first keeps it.
    next_turn(&mut g);
    g.units.get_mut(&first).unwrap().pos = (18, 12);
    g.units.get_mut(&second).unwrap().pos = (22, 13);
    assert_eq!(errand(&ai, &g, first), Some(OWED));

    // Within a turn nothing is handed out again.
    g.units.get_mut(&first).unwrap().pos = (5, 9);
    assert_eq!(errand(&ai, &g, first), Some(OWED));
}

#[cfg(any())]
fn a_won_rival_at_war_or_out_of_reach_gets_nobody() {
    let (mut g, ai) = fixture();
    let near = spreader(&mut g, (22, 12), 3);
    let far = spreader(&mut g, (15, 6), 3);
    g.at_war.insert((0, 1));
    assert_eq!(errand(&ai, &g, near), Some(OWED));
    assert_eq!(errand(&ai, &g, far), None);

    // At peace, but far too dear a city to widen.
    next_turn(&mut g);
    g.at_war.clear();
    let cid = g.city_at(WON).unwrap();
    press(&mut g, cid, "Shinto", 20_000.0);
    assert_eq!(errand(&ai, &g, far), None);
}

#[cfg(any())]
fn the_wounded_and_a_city_already_ours_have_no_errand() {
    let (mut g, ai) = fixture();
    let hurt = spreader(&mut g, (22, 12), 3);
    let healthy = spreader(&mut g, (15, 6), 3);
    g.units.get_mut(&hurt).unwrap().hp = 40;
    assert_eq!(errand(&ai, &g, hurt), None);
    assert_eq!(errand(&ai, &g, healthy), Some(OWED));

    // It flipped earlier this turn.
    let cid = g.city_at(OWED).unwrap();
    press(&mut g, cid, FAITH, 900.0);
    assert_eq!(errand(&ai, &g, healthy), None);
}

/// Turn 159: three spreaders beside Khmer's cities, 46 charges near, and a
/// majority one city wide.
#[cfg(any())]
fn the_gate_opens_at_a_won_rival_only_with_charges_to_spare() {
    let (mut g, mut ai) = fixture();
    let beside = spreader(&mut g, (11, 5), 3);
    let spends = |ai: &AdvancedAi, g: &Game| {
        ai.spends_its_charge_at_the_gate(&mut g.clone(), 0, beside, true)
    };
    // Three charges in all: the rival still owed comes first.
    assert!(!spends(&ai, &g));

    next_turn(&mut g);
    for x in 20..24 {
        spreader(&mut g, (x, 14), 3);
    }
    assert!(spends(&ai, &g));
    g.at_war.insert((0, 1));
    assert!(!spends(&ai, &g));
    g.at_war.clear();
    ai.disable_spare_charges_hold_the_majority();
    assert!(!spends(&ai, &g));
}

#[cfg(any())]
fn spare_charges_hold_the_majority_is_opt_in() {
    assert!(!AdvancedAi::new().spare_charges_hold_the_majority);
}

/// The live board numbers its units afresh several times a turn (Game 7,
/// `rhai5-ffa-20261225T120025Z`, by turn 109: 13% of the units a frame, 10%
/// from turn to turn). An errand stays with its spreader and its city.
#[cfg(any())]
fn an_errand_follows_its_spreader_to_a_new_number() {
    let (mut g, mut ai) = fixture();
    let first = spreader(&mut g, (22, 12), 3);
    let second = spreader(&mut g, (16, 6), 3);
    assert_eq!(errand(&ai, &g, first), Some(OWED));
    assert_eq!(errand(&ai, &g, second), Some(WON));

    // The two swap numbers on the next frame's board.
    for (uid, pos) in [(first, (16, 6)), (second, (22, 12))] {
        g.units.get_mut(&uid).unwrap().pos = pos;
    }
    let swapped = BTreeMap::from([(first, second), (second, first)]);
    ai.remap_unit_memory(&swapped);
    assert_eq!(errand(&ai, &g, second), Some(OWED));
    assert_eq!(errand(&ai, &g, first), Some(WON));

    // On the next turn the kept city still counts as the spreader's own.
    next_turn(&mut g);
    ai.remap_unit_memory(&swapped);
    g.units.get_mut(&first).unwrap().pos = (18, 12);
    g.units.get_mut(&second).unwrap().pos = (22, 13);
    assert_eq!(errand(&ai, &g, first), Some(OWED));

    // A spreader the new board does not hold leaves no errand behind.
    ai.remap_unit_memory(&BTreeMap::from([(first, first)]));
    assert_eq!(errand(&ai, &g, second), None);
}

#[cfg(any())]
fn large_no_barbarians_board_arms_spare_charges_hold_the_majority_with_parity() {
    let mut g = Game::new_full(6, 74, 46, 917_061, 250, 0, false);
    g.barb_pid = None;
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
    for (id, religion) in [(0, FAITH), (1, FAITH), (2, "Shinto")] {
        Arc::make_mut(&mut g.observed_majority_religion).insert(id, religion.into());
    }
    for (owner, pos, faith) in [
        (1, WON, "Shinto"),
        (1, (12, 10), FAITH),
        (1, (12, 15), FAITH),
        (2, OWED, "Shinto"),
    ] {
        g.record_contact(0, owner);
        let cid = g.place_city(owner, pos, None);
        Arc::make_mut(&mut g.host_observed).insert(pos);
        Arc::make_mut(&mut g.observed_city_religion_markers).insert(cid);
        press(&mut g, cid, faith, 240.0);
    }

    let near = spreader(&mut g, (22, 12), 3);
    let far = spreader(&mut g, (15, 6), 3);

    // Planning Religion seat with `spare-charges-hold-the-majority` OFF still
    // hands out persistent errands on a large No-Barbarians board.
    let mut ai = AdvancedAi::targeting(VictoryTarget::Religion);
    ai.enable_religion_seat_counts_the_pressure();
    ai.enable_religion_finishes_majorities();
    assert!(!ai.spare_charges_hold_the_majority);
    assert_eq!(errand(&ai, &g, near), Some(OWED));
    assert_eq!(errand(&ai, &g, far), Some(WON));

    // Parity: frozen rivals and barbarian-on boards stay inert when off.
    let mut frozen = ai.clone();
    frozen.set_rival_rules_frozen();
    assert_eq!(errand(&frozen, &g, near), None);

    let mut with_barbs = g.clone();
    with_barbs.barb_pid = Some(5);
    assert_eq!(errand(&ai, &with_barbs, near), None);
}
