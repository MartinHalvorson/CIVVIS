//! One odd value in a row costs that value, not the board.

use super::*;
use crate::mirror::{snapshot_from_events_at, state_from_events, state_from_json, StateSnapshot};
use serde_json::{json, Value};

const MIDGAME: &str =
    include_str!("../../../tests/fixtures/differential/live_mirror_midgame_events.jsonl");

fn row(kind: &str) -> Value {
    MIDGAME
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .rfind(|event| event["kind"] == kind)
        .unwrap()
}

/// The board with a few rows of each list: every field, a tenth of the length.
fn short(value: &mut Value) {
    match value {
        Value::Array(list) => {
            list.truncate(3);
            list.iter_mut().for_each(short);
        }
        Value::Object(map) => map.values_mut().for_each(short),
        _ => {}
    }
}

/// The way to each value, one for every field of the format.
fn places(value: &Value, way: &mut Vec<Way>, seen: &mut Vec<String>, out: &mut Vec<Vec<Way>>) {
    let inner: Vec<(Way, &Value)> = match value {
        Value::Array(list) => (0..).map(Way::At).zip(list).collect(),
        Value::Object(map) => map.iter().map(|(k, v)| (Way::Of(k.clone()), v)).collect(),
        _ => return,
    };
    for (step, value) in inner {
        way.push(step);
        let name: String = way
            .iter()
            .map(|step| match step {
                Way::At(_) => "[]".to_string(),
                Way::Of(key) => format!(".{key}"),
            })
            .collect();
        if !seen.contains(&name) {
            seen.push(name);
            out.push(way.clone());
        }
        places(value, way, seen, out);
        way.pop();
    }
}

#[derive(Clone, Debug)]
enum Way {
    At(usize),
    Of(String),
}

fn reach<'a>(value: &'a mut Value, way: &[Way]) -> &'a mut Value {
    way.iter().fold(value, |value, step| match step {
        Way::At(at) => &mut value[*at],
        Way::Of(key) => &mut value[key.as_str()],
    })
}

/// The row without the value at the end of `way`.
fn without(row: &Value, way: &[Way]) -> Value {
    let mut row = row.clone();
    let (last, to) = way.split_last().unwrap();
    match (reach(&mut row, to), last) {
        (Value::Array(list), Way::At(at)) => drop(list.remove(*at)),
        (Value::Object(map), Way::Of(key)) => drop(map.remove(key)),
        _ => unreachable!(),
    }
    row
}

fn plain(row: &Value) -> serde_json::Result<StateSnapshot> {
    serde_json::from_str(&row.to_string())
}

/// What a board says, without the notes on how it was read. The rows of its
/// maps come in no order, so neither do the words here.
fn said(mut state: StateSnapshot) -> Vec<String> {
    state.schema_gaps.clear();
    let mut words: Vec<_> = format!("{state:?}")
        .split_whitespace()
        .map(|word| {
            word.trim_matches(['{', '}', '[', ']', '(', ')', ','])
                .to_string()
        })
        .collect();
    words.sort_unstable();
    words
}

#[test]
fn a_value_that_does_not_fit_is_left_out_and_the_rest_of_the_board_is_read() {
    let mut board = row("state");
    short(&mut board);
    let mut ways = Vec::new();
    places(&board, &mut Vec::new(), &mut Vec::new(), &mut ways);
    assert!(ways.len() > 700, "{}", ways.len());
    let odd = [
        json!(null),
        json!(-1),
        json!(1.5),
        json!("odd"),
        json!([]),
        json!({}),
        json!(true),
    ];
    let (mut refused, mut fitting) = (0, 0);
    let stride = stride();
    for (i, way) in ways.iter().enumerate() {
        for (j, value) in odd.iter().enumerate() {
            // Every third pair: each field meets two or three of the values.
            if (i + j) % stride != 0 {
                continue;
            }
            let mut changed = board.clone();
            *reach(&mut changed, way) = value.clone();
            if plain(&changed).is_ok() {
                fitting += 1;
                continue;
            }
            refused += 1;
            let got = state_from_json(&changed.to_string());
            let needed = ["turn", "kind", "cities", "units"];
            if matches!(&way[..], [Way::Of(key)] if needed.contains(&key.as_str())) {
                assert!(got.is_err(), "{way:?} {value}");
                continue;
            }
            // Left out are the value, or where its row cannot be without it the
            // row. In a list of numbers each has its place: there it is the list.
            let mut from = way.len();
            let mut list = changed.clone();
            if let (Value::Array(list), Some(Way::At(at))) =
                (reach(&mut list, &way[..from - 1]), way.last())
            {
                let numbers = list.iter().enumerate();
                if !value.is_array()
                    && !value.is_object()
                    && numbers.filter(|(i, _)| i != at).any(|(_, v)| v.is_number())
                {
                    from -= 1;
                }
            }
            let want = (1..=from)
                .rev()
                .find_map(|end| plain(&without(&changed, &way[..end])).ok())
                .unwrap();
            let got = got.unwrap_or_else(|error| panic!("{way:?} {value}: {error}"));
            assert!(
                got.schema_gaps
                    .iter()
                    .any(|gap| gap.starts_with("schema:odd state.")),
                "{way:?} {value}: said nowhere"
            );
            assert!(said(got) == said(want), "{way:?} {value}");
        }
    }
    assert!(refused > 200 && fitting > 200, "{refused} {fitting}");
}

/// With `CIVVIS_ODD_ROWS` set the test tries every value at every field.
fn stride() -> usize {
    match std::env::var_os("CIVVIS_ODD_ROWS") {
        Some(_) => 1,
        None => 3,
    }
}

#[test]
fn the_same_odd_value_in_every_row_of_a_list_is_one_round() {
    let mut board = row("state");
    let cities = board["cities"].as_array().unwrap().len();
    assert!(cities > 10);
    for city in board["cities"].as_array_mut().unwrap() {
        city["great_work_turns"] = json!([]);
        city["damage"] = json!(3.5);
    }
    for minor in board["minors"].as_array_mut().unwrap() {
        minor["player"] = json!(-1);
    }
    let (state, gone) = read::<StateSnapshot>(&board.to_string(), "state").unwrap();
    assert_eq!(state.cities.len(), cities);
    assert!(state
        .cities
        .iter()
        .all(|city| city.great_work_turns.is_none()));
    assert!(
        gone.contains(&"cities[].great_work_turns".to_string()),
        "{gone:?}"
    );
    assert!(gone.len() < 8, "{gone:?}");
    // A whole number that is only this row's trouble leaves the others alone.
    let text =
        r#"{"kind":"seat","list":[{"a":1,"b":[1,2]},{"a":300,"b":[1,-2]},{"a":2,"b":[3,4]}]}"#;
    #[derive(Debug, PartialEq, serde::Deserialize)]
    struct Row {
        a: Option<u8>,
        b: Option<(u8, u8)>,
    }
    #[derive(serde::Deserialize)]
    struct Rows {
        list: Vec<Row>,
    }
    let (rows, gone) = read::<Rows>(text, "seat").unwrap();
    assert_eq!(gone, ["list[].a", "list[].b"]);
    let row = |a, b| Row { a, b };
    assert_eq!(
        rows.list,
        [
            row(Some(1), Some((1, 2))),
            row(None, None),
            row(Some(2), Some((3, 4)))
        ]
    );
}

#[test]
fn a_seat_with_odd_rows_still_has_its_board() {
    let dir = std::env::temp_dir().join(format!("civvis-odd-rows-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("events.jsonl");
    let (mut seat, mut tiles, mut state) = (row("seat"), row("tiles"), row("state"));
    let turn = state["turn"].as_u64().unwrap() as u32;
    tiles["turn"] = json!(turn);
    let write = |rows: [&Value; 3]| {
        let text: String = rows.iter().map(|row| format!("{row}\n")).collect();
        std::fs::write(&path, text).unwrap();
        (
            snapshot_from_events_at(&path, Some(turn)).unwrap(),
            state_from_events(&path, Some(turn)).unwrap(),
        )
    };
    let (ground, board) = write([&seat, &tiles, &state]);
    let plots = tiles["plots"].as_array().unwrap().len();
    assert_eq!(ground.revealed.keys().count(), plots);
    assert!(!board.seat.civ.is_empty() && !board.cities.is_empty());
    // An owner that is no number, no city states, and half a citizen.
    tiles["plots"][0]["o"] = json!("nobody");
    seat["city_states"] = json!(-1);
    state["cities"][0]["pop"] = json!(3.5);
    let (odd_ground, odd_board) = write([&seat, &tiles, &state]);
    assert_eq!(odd_ground.revealed.keys().count(), plots);
    assert_eq!(odd_board.seat.civ, board.seat.civ);
    assert_eq!(odd_board.cities.len(), board.cities.len());
    assert_eq!(odd_board.units.len(), board.units.len());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_a_row_of_that_kind_is_mended() {
    // None of these was a board before.
    for line in [
        r#"{"kind":"deal","state":"open","turn":5,"units":3}"#,
        r#"{"state":"open","turn":5,"units":3}"#,
        r#"{"kind":"state","frame":0}"#,
        r#"{"kind":"state","turn":-1}"#,
        r#"{"kind":"state","turn":5,"units":[{"id":1"#,
        r#"{"kind":"state","turn":5,"gold":inf}"#,
        r#"{"kind":"state","turn":5,"units":3}"#,
        r#"{"kind":"state","turn":5,"cities":{"1":{},"3":{}}}"#,
        r#"["kind","state"]"#,
        "",
    ] {
        assert!(state_from_json(line).is_err(), "{line}");
    }
    let mended = state_from_json(r#"{ "kind" : "state" , "minors" : 3 , "turn" : 5 }"#).unwrap();
    assert_eq!(
        (mended.turn, mended.schema_gaps),
        (5, vec!["schema:odd state.minors".to_string()])
    );
    let last = state_from_json(r#"{"kind":"state","turn":5 , "minors":3 }"#).unwrap();
    assert_eq!(last.turn, 5);
}

#[test]
fn a_list_with_a_value_too_many_costs_that_list() {
    // serde calls both faults one of the text, not of the data.
    let mut board = row("state");
    board["great_person_rival_points"] = json!({
        "GREAT_PERSON_CLASS_SCIENTIST": [[12.0, 3.0], [40.0, 5.0, 5.0], [7.5, 1.0]],
    });
    board["rivals"][0]["public_stats"]["religious_conversion"] = json!([1, 4, 4]);
    board["great_people_used_at"] = json!([["GREAT_PERSON_INDIVIDUAL_HYPATIA", [3, 4], 9]]);
    let text = board.to_string();
    let (state, gone) = read::<StateSnapshot>(&text, "state").unwrap();
    assert_eq!(gone.len(), 3, "{gone:?}");
    let points = &state.great_person_rival_points.unwrap()["GREAT_PERSON_CLASS_SCIENTIST"];
    assert_eq!(points, &[[12.0, 3.0], [7.5, 1.0]]);
    assert_eq!(state.great_people_used_at.len(), 1);
    assert_eq!(
        state.cities.len(),
        board["cities"].as_array().unwrap().len()
    );

    let text = r#"{"kind":"state","turn":5,"gold":1e999,"minors":[]}"#;
    let (state, gone) = read::<StateSnapshot>(text, "state").unwrap();
    assert_eq!((state.turn, gone), (5, vec!["gold".to_string()]));
}
