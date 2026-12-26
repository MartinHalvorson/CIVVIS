use super::super::*;
use crate::game::{GreatCommander, Leads};

fn ground(turn: u32) -> Snapshot {
    let plots = (0..10)
        .flat_map(|x| (0..10).map(move |y| (x, y)))
        .map(|(x, y)| {
            serde_json::from_value(serde_json::json!({"x":x,"y":y,"t":"TERRAIN_GRASS"})).unwrap()
        })
        .collect();
    Snapshot::from_chunks(&[TilesChunk {
        turn,
        width: 20,
        height: 20,
        chunk: 1,
        plots,
    }])
}

/// `(kind, x, y, person)` as the control mod writes a unit.
fn unit(id: i64, (kind, x, y, person): (&str, i32, i32, &str)) -> serde_json::Value {
    let mut unit = serde_json::json!({"id": id, "kind": kind, "x": x, "y": y, "hp": 100});
    if !person.is_empty() {
        unit["great_person"] = serde_json::json!({
            "individual": format!("GREAT_PERSON_INDIVIDUAL_{person}")
        });
    }
    unit
}

type Row = (&'static str, i32, i32, &'static str);

fn state(turn: u32, ours: &[Row], theirs: &[Row]) -> StateSnapshot {
    let rows = |rows: &[Row], from: i64| -> Vec<serde_json::Value> {
        (from..).zip(rows).map(|(id, row)| unit(id, *row)).collect()
    };
    state_from_json(
        &serde_json::json!({
            "turn": turn,
            "units": rows(ours, 100),
            "rivals": [{"player": 3, "civ": "CIVILIZATION_ROME", "at_war": true,
                "units": rows(theirs, 200)}],
        })
        .to_string(),
    )
    .unwrap()
}

fn commander(owner: usize, x: i32, y: i32, leads: Leads) -> GreatCommander {
    GreatCommander {
        owner,
        pos: crate::hex::offset_to_axial(x, y),
        leads,
        unit: None,
        person: None,
    }
}

#[cfg(any())]
fn every_commander_in_sight_is_on_the_board_and_leaves_it() {
    let first = state(
        90,
        &[
            ("UNIT_COMANDANTE_GENERAL", 2, 2, "COMMANDANTE_PIAR"),
            ("UNIT_GREAT_ADMIRAL", 3, 2, "ZHENG_HE"),
            ("UNIT_GREAT_SCIENTIST", 4, 2, "HYPATIA"),
            ("UNIT_SWORDSMAN", 2, 3, ""),
        ],
        &[
            ("UNIT_GREAT_GENERAL", 6, 6, "SUN_TZU"),
            // An older control mod does not name a rival's, and a name our
            // data does not have says no era.
            ("UNIT_GREAT_GENERAL", 7, 6, ""),
            ("UNIT_GREAT_GENERAL", 8, 6, "NOBODY"),
            ("UNIT_SWORDSMAN", 6, 7, ""),
        ],
    );
    let mut mirror = LiveMirror::new(&ground(90), &first, 4, 0, 250, 0);
    let rival = mirror.game.great_commanders.last().unwrap().owner;
    assert_ne!(rival, 0);
    assert_eq!(
        *mirror.game.great_commanders,
        [
            commander(0, 2, 2, Leads::EveryLandUnit),
            commander(0, 3, 2, Leads::Sea(2)),
            commander(rival, 6, 6, Leads::Land(1)),
        ]
    );
    assert!(
        mirror
            .game
            .units
            .values()
            .all(|unit| unit.kind == "swordsman"),
        "a commander is no unit of the board's"
    );

    // Theirs walks on, ours are used.
    let next = state(91, &[], &[("UNIT_GREAT_GENERAL", 5, 6, "SUN_TZU")]);
    mirror.sync(&ground(91), &next, 0);
    assert_eq!(
        *mirror.game.great_commanders,
        [commander(rival, 5, 6, Leads::Land(1))]
    );
}
