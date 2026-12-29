use crate::game::Action;
use crate::hex::offset_to_axial;
use crate::mirror::{state_from_json, LiveMirror, Plot, Snapshot, StateSnapshot, TilesChunk};
use serde_json::json;

const WIDTH: i32 = 60;
const AT: (i32, i32) = (44, 28);
const NEAR: i32 = 28 * WIDTH + 43;
const FAR: i32 = 18 * WIDTH + 48;

fn board(menu: Option<Vec<i32>>) -> (Snapshot, StateSnapshot) {
    let mut fighter = json!({"id":10616881,"kind":"UNIT_JET_FIGHTER","x":AT.0,"y":AT.1,
        "activity":"intercept","hp":100,"moves":10,"max_moves":10,"attacks_remaining":1});
    if let Some(plots) = menu {
        fighter["patrol_plots"] = json!(plots);
    }
    let state = state_from_json(
        &json!({
            "turn":182,
            "cities":[{"id":1,"name":"Base","x":47,"y":31,"pop":8,"capital":true}],
            "units":[fighter],
            "rivals":[{"player":2,"civ":"CIVILIZATION_BABYLON_STK","at_war":true,
                "cities":[{"id":2,"name":"Enemy","x":12,"y":9,"pop":8,"capital":true}]}]
        })
        .to_string(),
    )
    .unwrap();
    let mut plots = Vec::new();
    for y in 0..38 {
        for x in 0..WIDTH {
            let plot: Plot = serde_json::from_value(json!({
                "x":x,"y":y,"t":"TERRAIN_GRASS","o":if x >= 34 {0} else {2}
            }))
            .unwrap();
            plots.push(plot);
        }
    }
    let tiles = Snapshot::from_chunks(&[TilesChunk {
        turn: 182,
        width: WIDTH,
        height: 38,
        chunk: 1,
        plots,
    }]);
    (tiles, state)
}

fn patrol(unit: u32, index: i32) -> Action {
    Action::AirPatrol {
        unit,
        to: offset_to_axial(index % WIDTH, index / WIDTH),
    }
}

fn offered(live: &LiveMirror, order: &Action, yes: bool) {
    let uid = live.uid_of[&10616881];
    assert_eq!(
        live.game.legal_doctrine_actions(0, uid).contains(order),
        yes
    );
    assert_eq!(live.game.legal_actions(0).contains(order), yes);
}

#[cfg(any())]
fn deployment_uses_the_menu_even_when_patrolling_from_another_tile() {
    // The fighter at (44,28) was deployed from (47,31). A disk around
    // (44,28) offers (48,18), refused in the turn 182/183 game.
    let (tiles, state) = board(Some(vec![NEAR]));
    let mut live = LiveMirror::new(&tiles, &state, 2, 1, 650, 0);
    let uid = live.uid_of[&10616881];
    let bad = patrol(uid, FAR);
    let good = patrol(uid, NEAR);
    offered(&live, &bad, false);
    offered(&live, &good, true);
    let attacks = live.game.units[&uid].attacks_left;
    assert!(live.game.apply(0, &bad).is_err());
    assert_eq!(live.game.units[&uid].attacks_left, attacks);
    live.game.apply(0, &good).unwrap();
}

#[cfg(any())]
fn empty_reading_expires_and_an_older_export_keeps_the_simulator_rule() {
    let (tiles, state) = board(Some(vec![]));
    let mut live = LiveMirror::new(&tiles, &state, 2, 1, 650, 0);
    let uid = live.uid_of[&10616881];
    offered(&live, &patrol(uid, NEAR), false);
    live.game.turn += 1;
    offered(&live, &patrol(uid, NEAR), true);
    for read in [None, Some(vec![0, WIDTH * 38]), Some(vec![-1])] {
        let (tiles, old) = board(read);
        let live = LiveMirror::new(&tiles, &old, 2, 1, 650, 0);
        let uid = live.uid_of[&10616881];
        offered(&live, &patrol(uid, NEAR), true);
        offered(&live, &patrol(uid, FAR), true);
    }
}

#[cfg(any())]
fn a_menu_does_not_follow_a_fighter_to_a_different_base() {
    let (tiles, state) = board(Some(vec![FAR]));
    let mut live = LiveMirror::new(&tiles, &state, 2, 1, 650, 0);
    let uid = live.uid_of[&10616881];
    let nearby = patrol(uid, NEAR);
    offered(&live, &nearby, false);
    live.game.units.get_mut(&uid).unwrap().pos = offset_to_axial(47, 31);
    offered(&live, &nearby, true);
    offered(&live, &patrol(uid, FAR), false);
}

#[cfg(any())]
fn second_snapshot_in_the_same_turn_replaces_the_first_menu() {
    let (tiles, state) = board(Some(vec![FAR]));
    let mut live = LiveMirror::new(&tiles, &state, 2, 1, 650, 0);
    let uid = live.uid_of[&10616881];
    offered(&live, &patrol(uid, FAR), true);
    let (_, later) = board(Some(vec![NEAR]));
    live.sync(&tiles, &later, 0);
    let uid = live.uid_of[&10616881];
    offered(&live, &patrol(uid, FAR), false);
    offered(&live, &patrol(uid, NEAR), true);
}

#[cfg(any())]
fn two_fighters_cannot_deploy_to_the_same_station_in_one_plan() {
    let (tiles, mut state) = board(Some(vec![NEAR, FAR]));
    let mut other = state.units[0].clone();
    other.id += 1;
    other.x = 45;
    state.units.push(other);
    let mut live = LiveMirror::new(&tiles, &state, 2, 1, 650, 0);
    let first = live.uid_of[&10616881];
    let second = live.uid_of[&10616882];
    let occupied = patrol(first, NEAR);
    offered(&live, &occupied, true);
    live.game.apply(0, &patrol(second, NEAR)).unwrap();
    offered(&live, &occupied, false);
    assert!(live.game.apply(0, &occupied).is_err());
    offered(&live, &patrol(first, FAR), true);
    live.game.apply(0, &patrol(first, FAR)).unwrap();
}

// Turn 198, Germany. The fighter's flag moved to (43,21). Bremen still
// assigned its only slot to that fighter when the bomber tried to rebase.
const BREMEN: i32 = 22 * WIDTH + 37;

fn deployed() -> (Snapshot, StateSnapshot) {
    let (tiles, mut state) = board(None);
    state.seat.moves_at_turn_start = true;
    state.cities[0].x = 37;
    state.cities[0].y = 22;
    state.units = serde_json::from_value(json!([
        {"id":10879028,"kind":"UNIT_JET_FIGHTER","class":"PROMOTION_CLASS_AIR_FIGHTER",
         "x":43,"y":21,"moves":0,"activity":"intercept","patrol_base":BREMEN},
        {"id":9633826,"kind":"UNIT_BOMBER","class":"PROMOTION_CLASS_AIR_BOMBER",
         "x":37,"y":26,"moves":10,"activity":"awake"}
    ]))
    .unwrap();
    (tiles, state)
}

fn check_base(live: &LiveMirror, occupied: bool) {
    let bomber = live.uid_of[&9633826];
    let fighter = &live.game.units[&live.uid_of[&10879028]];
    let base = offset_to_axial(37, 22);
    let station = offset_to_axial(43, 21);
    assert_eq!(fighter.pos, if occupied { base } else { station });
    assert_eq!(fighter.air_patrol_pos, occupied.then_some(station));
    assert_eq!(fighter.air_patrol, occupied);
    let order = Action::AirRebase {
        unit: bomber,
        to: base,
    };
    assert_eq!(
        live.game.legal_doctrine_actions(0, bomber).contains(&order),
        !occupied
    );
    assert_eq!(live.game.legal_actions(0).contains(&order), !occupied);
}

#[cfg(any())]
fn deployed_fighter_still_takes_the_only_slot_on_a_replan() {
    let (tiles, state) = deployed();
    let mut live = LiveMirror::new(&tiles, &state, 2, 1, 650, 0);
    check_base(&live, true);
    let mut earlier = state.clone();
    earlier.units[0].patrol_base = None;
    live.sync(&tiles, &earlier, 0);
    check_base(&live, false);
    live.sync(&tiles, &state, 0);
    check_base(&live, true);
    let mut first = earlier;
    first.units.remove(0);
    let mut fresh = LiveMirror::new(&tiles, &first, 2, 1, 650, 0);
    fresh.sync(&tiles, &state, 0);
    check_base(&fresh, true);
}

#[cfg(any())]
fn need_a_spent_intercepting_fighter_and_a_known_friendly_base() {
    let (tiles, mut state) = deployed();
    let mut live = LiveMirror::new(&tiles, &state, 2, 1, 650, 0);
    let original = state.units[0].clone();
    for index in [
        None,
        Some(-1),
        Some(38 * WIDTH),
        Some(0),
        Some(9 * WIDTH + 12),
    ] {
        state.units[0].patrol_base = index;
        live.sync(&tiles, &state, 0);
        check_base(&live, false);
    }
    for change in 0..6 {
        state.units[0] = original.clone();
        match change {
            0 => state.units[0].moves = -1.0,
            1 => state.units[0].moves = 10.0,
            2 => state.units[0].activity = Some("awake".into()),
            3 => state.units[0].class = Some("PROMOTION_CLASS_AIR_BOMBER".into()),
            4 => state.units[0].patrol_plots = Some(vec![NEAR]),
            _ => state.seat.moves_at_turn_start = false,
        }
        live.sync(&tiles, &state, 0);
        check_base(&live, false);
    }
}
