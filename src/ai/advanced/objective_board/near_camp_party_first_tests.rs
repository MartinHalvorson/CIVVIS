//! Inside `settle-sooner`: the party for a camp beside our cities forms
//! before their defence.

use super::near_camp_party_first::{
    NEAR_CAMP_PARTY_BODIES, NEAR_CAMP_PARTY_COMMITTED, NEAR_CAMP_PARTY_SHOOTERS,
};
use super::tests::{at, conquest, flat_board, on, war};
use super::*;

const CAPITAL: (i32, i32) = (6, 8);
const CAMP: (i32, i32) = (11, 8);

fn row(ai: &AdvancedAi, key: ObjectiveKey) -> Option<&Objective> {
    ai.objective_board().rows.iter().find(|row| row.key == key)
}

fn force_for(ai: &AdvancedAi, key: ObjectiveKey) -> Option<&TaskForce> {
    ai.objective_board()
        .forces
        .iter()
        .find(|force| force.objective_key == key)
}

/// Our capital with a guarded camp five tiles east of it and three barbarian
/// Warriors two tiles out; `warriors` Warriors and `archers` Archers of ours
/// beside the capital. The controller defends its first cities as the hot
/// seat's does.
fn board(warriors: usize, archers: usize, rule: bool) -> (Game, AdvancedAi, u32, Pos) {
    let home = at(CAPITAL.0, CAPITAL.1);
    let camp = at(CAMP.0, CAMP.1);
    let mut g = flat_board(17, &[home, at(30, 8)], true);
    let barb = g.barb_pid.expect("a barbarian seat");
    g.barb_camps.insert(camp, g.turn);
    assert!(g.wdist(camp, home) <= CAMP_NEAR_RADIUS);
    g.spawn_test_unit("spearman", barb, camp);
    // Raiders on the side away from the camp, soldiers of ours beside the city.
    let mut outer: Vec<Pos> = g
        .wring(home, 2)
        .into_iter()
        .filter(|pos| g.map.get(*pos).is_some())
        .collect();
    outer.sort_by_key(|pos| (std::cmp::Reverse(g.wdist(*pos, camp)), *pos));
    for pos in outer.iter().take(3) {
        g.spawn_test_unit("warrior", barb, *pos);
    }
    let mut inner: Vec<Pos> = g
        .wring(home, 1)
        .into_iter()
        .filter(|pos| g.map.get(*pos).is_some())
        .collect();
    inner.sort();
    assert!(inner.len() >= warriors + archers);
    for (index, pos) in inner.iter().take(warriors + archers).enumerate() {
        g.spawn_test_unit(
            if index < warriors {
                "warrior"
            } else {
                "archer"
            },
            0,
            *pos,
        );
    }
    let mut ai = on();
    ai.enable_capital_keeps_its_defender_2();
    ai.enable_capital_keeps_its_defender_3();
    if rule {
        ai.enable_settle_sooner();
    }
    let capital = g.city_at(home).expect("our capital");
    (g, ai, capital, camp)
}

fn assessed(g: &Game, ai: &mut AdvancedAi) {
    let plan = conquest(g, None);
    ai.rebuild_force_groups(g, 0, &plan);
}

#[test]
fn off_the_first_citys_defence_ranks_first_and_the_camp_asks_two_bodies() {
    let (g, mut ai, capital, camp) = board(3, 1, false);
    assessed(&g, &mut ai);
    let rows = &ai.objective_board().rows;
    assert_eq!(rows[0].key, ObjectiveKey::Defend(capital));
    let camp_row = row(&ai, ObjectiveKey::Camp(camp)).expect("a ClearCamp row");
    assert_eq!(camp_row.requirement.bodies, CAMP_NEAR_BODIES);
    assert_eq!(camp_row.requirement.ranged, 0);
    assert!(!camp_row.urgent);
}

#[test]
fn the_party_forms_first_and_leaves_a_body_for_the_city() {
    let (g, mut ai, capital, camp) = board(3, 1, true);
    assessed(&g, &mut ai);
    let rows = &ai.objective_board().rows;
    assert_eq!(rows[0].key, ObjectiveKey::Camp(camp));
    assert!(rows[0].urgent);
    assert_eq!(rows[0].requirement.bodies, NEAR_CAMP_PARTY_BODIES);
    assert_eq!(rows[0].requirement.ranged, NEAR_CAMP_PARTY_SHOOTERS);
    assert!(
        row(&ai, ObjectiveKey::Defend(capital)).is_some(),
        "the city keeps its row"
    );
    let party = force_for(&ai, ObjectiveKey::Camp(camp)).expect("a party for the camp");
    assert_eq!(party.units.len(), NEAR_CAMP_PARTY_BODIES);
    assert!(
        party.units.iter().any(|uid| g.units[uid].kind == "archer"),
        "the party brings its shooter"
    );
    let home = force_for(&ai, ObjectiveKey::Defend(capital)).expect("a force for the city");
    assert_eq!(home.units.len(), 1, "the fourth soldier stays");
}

#[test]
fn a_party_the_soldiers_cannot_fill_leaves_the_board_as_it_was() {
    // Two Warriors and an Archer: with one Warrior left for the city the
    // party is a body short.
    let (g, mut ai, capital, camp) = board(2, 1, true);
    assessed(&g, &mut ai);
    let rows = &ai.objective_board().rows;
    assert_eq!(rows[0].key, ObjectiveKey::Defend(capital));
    let camp_row = row(&ai, ObjectiveKey::Camp(camp)).expect("a ClearCamp row");
    assert!(!camp_row.urgent);
    // Three Warriors and no shooter: nobody to open the guard.
    let (g, mut ai, capital, camp) = board(4, 0, true);
    assessed(&g, &mut ai);
    assert_eq!(
        ai.objective_board().rows[0].key,
        ObjectiveKey::Defend(capital)
    );
    assert!(!row(&ai, ObjectiveKey::Camp(camp)).unwrap().urgent);
}

#[test]
fn at_war_with_a_major_the_cities_keep_their_rank() {
    let (mut g, mut ai, _capital, camp) = board(3, 1, true);
    war(&mut g, 0, 1);
    assessed(&g, &mut ai);
    assert_ne!(ai.objective_board().rows[0].key, ObjectiveKey::Camp(camp));
    assert!(!row(&ai, ObjectiveKey::Camp(camp)).is_some_and(|row| row.urgent));
}

#[test]
fn a_party_already_out_keeps_its_rank_through_a_loss() {
    let (mut g, mut ai, _capital, camp) = board(3, 1, true);
    assessed(&g, &mut ai);
    let party = force_for(&ai, ObjectiveKey::Camp(camp))
        .expect("a party for the camp")
        .units
        .clone();
    assert!(party.len() >= NEAR_CAMP_PARTY_COMMITTED);
    // The soldier left at home falls: the soldiers that remain no longer
    // fill a party with one to spare.
    let stayed: Vec<u32> = g
        .player_unit_ids(0)
        .into_iter()
        .filter(|uid| !party.contains(uid))
        .collect();
    assert_eq!(stayed.len(), 1);
    g.remove_unit(stayed[0]);
    g.turn += 1;
    assessed(&g, &mut ai);
    assert_eq!(ai.objective_board().rows[0].key, ObjectiveKey::Camp(camp));
    let after = force_for(&ai, ObjectiveKey::Camp(camp)).expect("the party stands");
    assert!(after.units.len() >= NEAR_CAMP_PARTY_COMMITTED);
}

#[test]
fn a_camp_with_no_pressed_city_near_it_keeps_its_place() {
    // No raiders, and the camp at the edge of the near radius, its guard
    // outside relief range of the capital: no Defend row stands.
    let (mut g, mut ai, capital, _camp) = board(3, 1, true);
    let barb = g.barb_pid.unwrap();
    for uid in g.player_unit_ids(barb) {
        g.remove_unit(uid);
    }
    let far = g
        .wring(at(CAPITAL.0, CAPITAL.1), CAMP_NEAR_RADIUS)
        .into_iter()
        .filter(|pos| g.map.get(*pos).is_some() && g.wdist(*pos, at(30, 8)) > CAMP_RADIUS)
        .min()
        .expect("a tile at the edge of the near radius");
    g.barb_camps.clear();
    g.barb_camps.insert(far, g.turn);
    g.spawn_test_unit("spearman", barb, far);
    assessed(&g, &mut ai);
    let camp_row = row(&ai, ObjectiveKey::Camp(far)).expect("a ClearCamp row");
    assert_eq!(camp_row.requirement.bodies, NEAR_CAMP_PARTY_BODIES);
    assert_eq!(camp_row.requirement.ranged, NEAR_CAMP_PARTY_SHOOTERS);
    if row(&ai, ObjectiveKey::Defend(capital)).is_none() {
        assert!(
            !camp_row.urgent,
            "nothing presses the city: the row is not raised"
        );
    }
}
