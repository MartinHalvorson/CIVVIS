//! Reproduce the Workshop rival that answered every turn but never moved.
//! The turn-one board on Continents, Duel, map seed 871845633, had only
//! ocean in sight. Its Settler and Warrior still had four moves at turn four.

use super::{live_agent, Options};
use crate::decision::{decide, DecisionMemory};
use civvis::mirror::{LiveMirror, Snapshot, StateSnapshot, TilesChunk};
use serde_json::{json, Value};

fn opening() -> (Snapshot, StateSnapshot) {
    let mut plots = Vec::new();
    for (y, left, right) in [
        (8, 21, 24),
        (9, 20, 24),
        (10, 20, 25),
        (11, 19, 25),
        (12, 20, 25),
        (13, 20, 24),
        (14, 21, 24),
    ] {
        for x in left..=right {
            plots.push(json!({"x":x,"y":y,"t":"TERRAIN_OCEAN","w":true,"vis":true}));
        }
    }
    assert_eq!(plots.len(), 37);
    let chunk: TilesChunk = serde_json::from_value(json!({
        "turn":1,"width":44,"height":26,"plots":plots
    }))
    .unwrap();
    let state: StateSnapshot = serde_json::from_value(json!({
        "turn":1,
        "techs":["TECH_SAILING","TECH_SHIPBUILDING"],
        "seat":{"players":2, "local_player":1, "computer":true, "moves_at_turn_start":true,
            "leader":"LEADER_KUPE","civ":"CIVILIZATION_MAORI","speed":"GAMESPEED_ONLINE"},
        "units":[
            {"id":65536, "kind":"UNIT_SETTLER","x":22,"y":11,"embarked":true,"hp":100,"moves":4},
            {"id":131073,"kind":"UNIT_WARRIOR","x":21,"y":11,"embarked":true,"hp":100,"moves":4}
        ]
    }))
    .unwrap();
    (Snapshot::from_chunks(&[chunk]), state)
}

#[test]
fn each_workshop_planner_sails_with_its_escort_on_the_first_ocean_board() {
    use civvis::strategies::{Chassis, ROSTER};
    let (snapshot, state) = opening();
    for row in ROSTER.iter().filter(|r| r.chassis == Chassis::Deployment) {
        let options = Options::read(
            ["--mirror", "/absent", "--workshop-agent", row.id]
                .into_iter()
                .map(str::to_owned)
                .collect(),
        )
        .unwrap();
        let mut ai = live_agent(&options).unwrap();
        let mut live = LiveMirror::new(&snapshot, &state, 2, 1, 500, 0);
        let text = decide(
            &mut live,
            &mut ai,
            &snapshot,
            &state,
            options.arm(),
            &mut DecisionMemory::default(),
        );
        let reply: Value = serde_json::from_str(&text).unwrap();
        let orders = reply["orders"].as_array().unwrap();
        for id in [65536, 131073] {
            assert!(
                orders
                    .iter()
                    .any(|o| o["kind"] == "unit" && o["verb"] == "MOVE_TO" && o["subject"] == id),
                "{} left {id} behind: {orders:?}",
                row.id
            );
        }
    }
}
