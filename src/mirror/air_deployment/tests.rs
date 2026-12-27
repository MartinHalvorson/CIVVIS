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
