use super::super::*;
use super::before;

const EINSTEIN: &str = "albert_einstein";

fn activation(turn: u32, action: &str, individual: &str) -> String {
    format!(
        r#"{{"kind":"gp","turn":{turn},"unit":3735576,"action":"{action}","individual":"GREAT_PERSON_INDIVIDUAL_{individual}"}}"#
    )
}

#[test]
fn an_activation_is_read_once_and_only_from_before_the_frame() {
    let state = r#"{"kind":"state","turn":110}"#;
    let raw = [
        activation(108, "moving", "ISAAC_NEWTON"),
        activation(109, "activated_by_civvis", "ALBERT_EINSTEIN"),
        activation(109, "activated", "ALBERT_EINSTEIN"),
        r#"{"kind":"gp","turn":109,"action":"activated"}"#.to_string(),
        r#"{"kind":"note","gp":1,"action":"activated","individual":"GREAT_PERSON_INDIVIDUAL_HYPATIA"}"#
            .to_string(),
        state.to_string(),
        activation(110, "activated", "CHARLES_DARWIN"),
    ]
    .join("\n");
    let used = before(&raw, raw.find(state).unwrap());
    assert_eq!(used.into_iter().collect::<Vec<_>>(), [EINSTEIN]);
    assert_eq!(before(&raw, raw.len()).len(), 2);
}

/// A Campus with all three buildings at (1, 1), and who has been used.
fn state(turn: u32, used: &[&str]) -> StateSnapshot {
    let mut state = state_from_json(&format!(
        r#"{{"turn":{turn},"cities":[{{"id":65536,"name":"Kerma","x":1,"y":1,"pop":2,
        "districts":[{{"type":"DISTRICT_CITY_CENTER","x":1,"y":1,"complete":true}},
          {{"type":"DISTRICT_CAMPUS","x":2,"y":1,"complete":true}}],
        "buildings":["BUILDING_LIBRARY","BUILDING_UNIVERSITY","BUILDING_RESEARCH_LAB"]}}]}}"#
    ))
    .unwrap();
    state.great_people_used = used.iter().map(|name| name.to_string()).collect();
    state
}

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

#[test]
fn a_used_scientist_pays_every_turn_on_rebuild_and_on_sync() {
    let science = |mirror: &LiveMirror| {
        let id = mirror
            .game
            .city_at(crate::hex::offset_to_axial(1, 1))
            .unwrap();
        mirror.game.city_yields(id).science
    };
    let nobody = LiveMirror::new(&ground(110), &state(110, &[]), 2, 0, 250, 0);
    let mut mirror = LiveMirror::new(&ground(110), &state(110, &[EINSTEIN]), 2, 0, 250, 0);
    assert_eq!(science(&mirror) - science(&nobody), 4.0, "Einstein's Labs");

    // Told again each turn, he is still one man; Newton joins him.
    mirror.sync(&ground(111), &state(111, &[EINSTEIN]), 0);
    assert_eq!(science(&mirror) - science(&nobody), 4.0);
    mirror.sync(&ground(112), &state(112, &[EINSTEIN, "isaac_newton"]), 0);
    assert_eq!(science(&mirror) - science(&nobody), 6.0);

    // Someone our data does not have, and someone with no lasting bonus.
    mirror.sync(&ground(113), &state(113, &["james_watt", "euclid"]), 0);
    assert_eq!(science(&mirror), science(&nobody));
}

#[test]
fn the_space_race_people_we_used_speed_up_a_rebuilt_boards_projects() {
    let rate = |used: &[&str]| {
        let mirror = LiveMirror::new(&ground(210), &state(210, used), 2, 0, 250, 0);
        let city = mirror
            .game
            .city_at(crate::hex::offset_to_axial(1, 1))
            .unwrap();
        let project = crate::game::Item::Project {
            project: crate::name!("launch_mars_colony"),
        };
        mirror.game.item_prod_mult(0, city, Some(&project))
    };
    let gained = rate(&["wernher_von_braun", "robert_goddard"]) - rate(&[]);
    assert!((gained - 1.2).abs() < 1e-9, "+100% and +20%, got {gained}");
}
