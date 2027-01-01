use super::*;
use crate::mirror::state::*;
use crate::mirror::{Plot, PlotDistrictHealth, Seat, SeatVictories, TilesChunk};
use crate::rng::Rng;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fmt::Debug;

thread_local! {
    /// The names of all a test has read.
    static KNOWN: RefCell<Names> = RefCell::default();
}

/// The value in `text` by a tape with room for everything.
fn roomy<T: DeserializeOwned + Debug>(text: &str) -> Option<T> {
    let mut tape = vec![0; 2 * text.len() + 16];
    let first = read_with::<T>(text, &mut tape, &mut Names::default());
    // Not the first row of a game: it reads the same with names known before.
    // A full table gives one row up and is empty for the next.
    let later = KNOWN.with_borrow_mut(|names| {
        read_with::<T>(text, &mut tape, names).or_else(|| read_with(text, &mut tape, names))
    });
    assert_eq!(format!("{first:?}"), format!("{later:?}"), "{text}");
    first
}

/// What both readers make of a text. NaN is unequal to itself, so in words.
fn compare<T: DeserializeOwned + Debug>(text: &str) -> Option<String> {
    let by_tape = roomy::<T>(text).map(|value| format!("{value:?}"));
    let by_text = serde_json::from_str::<T>(text).ok();
    let by_text = by_text.map(|value| format!("{value:?}"));
    assert_eq!(by_tape, by_text, "{text}");
    by_tape
}

/// `Tape.lua` puts down the same words: tools/test_workshop_planner_tape.py.
#[test]
fn both_forms_share_their_examples() {
    let rows: Vec<Value> =
        serde_json::from_str(include_str!("../../../tests/fixtures/json_tape.json")).unwrap();
    assert!(rows.len() > 70);
    for row in &rows {
        let text = row["text"].as_str().unwrap();
        let known: Vec<String> = serde_json::from_value(row["names"].clone()).unwrap();
        let known: String = known.iter().map(|name| format!("{name}\"")).collect();
        let want: Vec<u32> = serde_json::from_value(row["words"].clone()).unwrap();
        for room in 0..=want.len() + 8 {
            let mut tape = vec![77; room];
            let words = lay(text.as_bytes(), &mut tape, known.as_bytes());
            if words == 0 {
                assert!(want.is_empty() || room < want.len() + 4, "{text}: {room}");
            } else {
                assert_eq!(tape[..words], want, "{text}");
                assert!(tape[words..].iter().all(|word| *word == 77));
            }
        }
    }
}

fn random_value(rng: &mut Rng, depth: usize) -> Value {
    let kind = rng.below(if depth > 5 { 6 } else { 9 });
    match kind {
        0 => Value::from(rng.below(300)),
        1 => Value::from(-(rng.below(3000) as i64)),
        2 => Value::from(rng.next_u64() >> rng.below(64)),
        3 => Value::from((rng.f64() * 2e6).round() / [1e1, 1e3, 1e6, 7e0][rng.below(4)]),
        4 => [Value::Null, true.into(), false.into()][rng.below(3)].clone(),
        5 => random_text(rng).into(),
        6 => (0..rng.below(5))
            .map(|_| random_value(rng, depth + 1))
            .collect(),
        _ => random_object(rng, depth + 1),
    }
}

fn random_text(rng: &mut Rng) -> String {
    let parts = [
        "a", "Z_", " ", "ß€", "\u{7f}", "{", "]", ",\"", "\\", "\n", "\u{1}", "TECH_",
    ];
    let mut text: String = (0..rng.below(9)).map(|_| parts[rng.below(12)]).collect();
    if rng.chance(0.03) {
        text += &"x".repeat(500 + rng.below(30));
    }
    text
}

fn random_object(rng: &mut Rng, depth: usize) -> Value {
    let names = ["x", "y", "type", "turn", "RESOURCE_IRON", "a b", "é", ""];
    let entry = |rng: &mut Rng| (names[rng.below(8)].to_string(), random_value(rng, depth));
    Value::Object((0..rng.below(7)).map(|_| entry(rng)).collect())
}

#[test]
fn a_tape_reads_as_the_text_does() {
    let mut rng = Rng::new(26);
    let (mut right, mut wrong) = (0, 0);
    for _ in 0..6000 {
        let value = random_object(&mut rng, 0);
        let mut text = if rng.chance(0.3) {
            serde_json::to_string_pretty(&value).unwrap()
        } else {
            value.to_string()
        };
        assert_eq!(roomy::<Value>(&text), Some(value), "{text}");
        // One character changed, lost, doubled, or the end cut off.
        let at = rng.below(text.chars().count());
        let (at, old) = text.char_indices().nth(at).unwrap();
        match rng.below(4) {
            0 => text.truncate(at),
            1 => text.insert(at, old),
            2 => drop(text.remove(at)),
            _ => {
                let new = "{}[],:\"\\-.0e5 \n".as_bytes()[rng.below(15)];
                text.replace_range(
                    at..at + old.len_utf8(),
                    char::from(new).encode_utf8(&mut [0]),
                );
            }
        }
        match serde_json::from_str::<Value>(&text) {
            // A key with an escape is left to the text's own reader.
            Ok(value) if text.contains('\\') => {
                let read = roomy::<Value>(&text);
                assert!(read.is_none_or(|read| read == value), "{text}");
            }
            Ok(value) => {
                assert_eq!(roomy::<Value>(&text), Some(value), "{text}");
                right += 1;
            }
            Err(_) => {
                assert_eq!(roomy::<Value>(&text), None, "{text}");
                wrong += 1;
            }
        }
    }
    assert!(right > 100 && wrong > 2000, "{right} right, {wrong} wrong");
}

#[test]
fn a_full_table_of_names_is_begun_anew() {
    let row = |from: usize, to: usize| {
        let entries = (from..to).map(|n| format!("\"name {n}\":{n}"));
        format!("{{{}}}", entries.collect::<Vec<_>>().join(","))
    };
    let (mut names, mut tape) = (Names::default(), vec![0; NAMES * 6]);
    let mut read = |text: &str| {
        let read = read_with::<BTreeMap<String, usize>>(text, &mut tape, &mut names);
        read.inspect(|read| assert!(read.iter().all(|(name, n)| *name == format!("name {n}"))))
            .map_or(0, |read| read.len())
    };
    let (most, more) = (row(0, NAMES - 10), row(NAMES - 10, NAMES + 1));
    assert_eq!(read(&most), NAMES - 10);
    assert_eq!(read(&row(5, NAMES)), NAMES - 5);
    // One too many, and for the empty table it is not.
    assert_eq!((read(&more), read(&more)), (0, 11));
    assert_eq!((read(&most), read(&most)), (0, NAMES - 10));
    // A row with more names than that never gets a tape.
    let all = row(0, NAMES + 1);
    assert_eq!((read(&all), read(&all)), (0, 0));
    assert_eq!(read(&row(1, NAMES + 1)), NAMES);
}

#[test]
fn compact_places_keep_the_last_field_distinct_from_unknown_keys() {
    static FIELDS: [&str; 254] = {
        let mut fields = ["other"; 254];
        fields[253] = "last";
        fields
    };
    let mut names = Names::default();
    let row = names.row_of(&FIELDS).unwrap();
    assert_eq!(names.places[row + 1], 0);
    assert_eq!(std::mem::size_of_val(&names.places[..]), NAMES);
    assert_eq!(place_of("other", "Board", &FIELDS), 1);
    assert_eq!(place_of("last", "Board", &FIELDS), 254);
    assert_eq!(place_of("unknown", "Board", &FIELDS), 255);
    assert!(names.row_of(&["field"; 255]).is_err());
    assert_eq!(names.row_of(&FIELDS).unwrap(), row);
    assert_eq!(names.structs, 1);
}

/// The places of a struct's fields go with the names they were found by.
#[test]
fn a_new_table_finds_the_fields_again() {
    let (mut names, mut tape) = (Names::default(), vec![0; NAMES * 6]);
    let mut read = |text: &str| read_with::<Point>(text, &mut tape, &mut names);
    let found = Some((Some(2), 1));
    let both = |read: Option<Point>| read.map(|point| (point.y, point.x));
    for turn in 0..3 {
        // Each time the names come in another order, behind others.
        let others: String = (0..turn).map(|n| format!("\"other {n}\":0,")).collect();
        assert_eq!(both(read(&format!("{{{others}\"x\":1,\"y\":2}}"))), found);
        assert_eq!(both(read("{\"y\":2,\"x\":1}")), found);
        let full: String = (0..NAMES).map(|n| format!("\"{turn} {n}\":0,")).collect();
        assert_eq!(both(read(&format!("{{{full}\"x\":1}}"))), None);
    }
}

#[test]
fn every_number_is_the_nearest_one() {
    let mut rng = Rng::new(7);
    for n in 0..20_000_u64 {
        let number = match n % 5 {
            0 => format!("{:.*}", rng.below(9), (rng.f64() - 0.3) * 1e3),
            1 => format!("{:.*}", rng.below(9), rng.f64() * 1e-2),
            2 => (rng.next_u64() >> rng.below(64)).to_string(),
            3 => format!("-{}", rng.next_u64() >> rng.below(64)),
            _ => format!("{}e{}", rng.below(1000), rng.randint(-40, 40)),
        };
        let text = format!("{{\"n\":{number}}}");
        // To the last bit, and so that a whole number stays one.
        compare::<Value>(&text).unwrap();
        compare::<BTreeMap<String, f64>>(&text).unwrap();
        compare::<BTreeMap<String, i64>>(&text);
        compare::<BTreeMap<String, u8>>(&text);
    }
}

/// The names serde lists for a struct.
fn fields_of<T: DeserializeOwned>() -> &'static [&'static str] {
    struct Asked<'a>(&'a mut &'static [&'static str]);
    impl<'de> de::Deserializer<'de> for Asked<'_> {
        type Error = Refused;
        fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Read<V::Value> {
            Err(Refused)
        }
        fn deserialize_struct<V: Visitor<'de>>(
            self,
            _: &'static str,
            fields: &'static [&'static str],
            _: V,
        ) -> Read<V::Value> {
            *self.0 = fields;
            Err(Refused)
        }
        serde::forward_to_deserialize_any! {
            bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
            option unit unit_struct newtype_struct seq tuple tuple_struct map enum
            identifier ignored_any
        }
    }
    let mut fields: &'static [&'static str] = &[];
    assert!(T::deserialize(Asked(&mut fields)).is_err());
    fields
}

/// Every field by itself, with something of every kind in it. A place one off
/// would put it into the field before or behind. Answers which fields took
/// nothing of all this.
fn silent_fields<T: DeserializeOwned + Debug>(needed: &[(&str, &str)]) -> Vec<&'static str> {
    let values = [
        "7",
        "-7",
        "2.25",
        "true",
        "false",
        "\"NAME\"",
        "\"state\"", // The only kind that marks a StateSnapshot as a board event.
        "[3,4]",
        "[[3,4]]",
        "[5]",
        "[\"NAME\"]",
        "[{}]",
        "{}",
        "[]",
        "null",
        "{\"NAME\":6}",
        "{\"NAME\":\"X\"}",
        "{\"NAME\":[[1.5,2]]}",
        "[[\"NAME\",[3,4]]]",
        "[[1,2,3]]",
        "[[[3,4],[5,6]]]",
        "[[[3,4],[[5,6]]]]",
        "[[[3,4],[\"NAME\"]]]",
        "[{\"x\":1,\"y\":2,\"turn\":3,\"id\":3,\"statement\":\"NAME\"}]",
        "{\"from\":1,\"turns_left\":2,\"players\":3,\"city_count\":4,\"tier\":5}",
        "{\"id\":1,\"player\":2,\"x\":3,\"y\":4}",
    ];
    let mut silent = Vec::new();
    for field in fields_of::<T>() {
        let rest: String = needed
            .iter()
            .filter(|(name, _)| name != field)
            .map(|(name, value)| format!(",\"{name}\":{value}"))
            .collect();
        let usual = roomy::<T>(&format!("{{\"no field\":[{{}}]{rest}}}"));
        let usual = usual.map(|value| format!("{value:?}"));
        let mut told = false;
        for value in values {
            let row = format!("{{\"no field\":[{value}],\"{field}\":{value}{rest}}}");
            let read = compare::<T>(&row);
            told |= read.is_some() && read != usual;
            // Once more behind another struct, twice, with every key known.
            let rows = format!("{{\"first\":{{\"x\":1,\"kind\":[]}},\"rows\":[{row},{row}]}}");
            assert_eq!(
                compare::<Rows<T>>(&rows).is_some(),
                read.is_some(),
                "{rows}"
            );
        }
        if !told {
            silent.push(*field);
        }
    }
    silent
}

#[derive(Debug, serde::Deserialize)]
#[allow(dead_code)]
struct Rows<T> {
    first: Point,
    rows: Vec<T>,
}

#[derive(Debug, serde::Deserialize)]
#[allow(dead_code)]
struct Point {
    y: Option<i32>,
    x: i32,
}

#[test]
fn every_field_of_a_row_is_found() {
    let at = [("x", "1"), ("y", "2")];
    // What is worked out from the log and never sent. Most have numbers or
    // places for keys, which the tape leaves to the text's own reader.
    let own = [
        "host_district_sites",
        "host_wonder_sites",
        "refused_promotions",
        "refused_districts",
        "refused_wonders",
        "refused_production",
        "refused_purchases",
        "refused_improvement_names",
        "refused_builder_sites",
        "held_builder_steps",
        "host_previews",
        "previewed_cards",
        "competition_results",
    ];
    let mut silent = silent_fields::<StateSnapshot>(&[("turn", "5")]);
    silent.retain(|field| !own.contains(field));
    silent.extend(silent_fields::<StateCity>(&at));
    silent.extend(silent_fields::<StateUnit>(&at));
    silent.extend(silent_fields::<StateRival>(&[]));
    silent.extend(silent_fields::<StateMinor>(&[]));
    silent.extend(silent_fields::<StateMenuItem>(&[]));
    silent.extend(silent_fields::<StateDistrict>(&[]));
    silent.extend(silent_fields::<StateGovernor>(&[]));
    silent.extend(silent_fields::<StateRouteOption>(&[]));
    silent.extend(silent_fields::<StateTradeRoute>(&[]));
    silent.extend(silent_fields::<StateEmergency>(&[]));
    silent.extend(silent_fields::<Plot>(&at));
    let map = [("turn", "5"), ("width", "9"), ("height", "8")];
    silent.extend(silent_fields::<TilesChunk>(&map));
    assert!(silent.is_empty(), "{silent:?}");
}

/// `ALSO` has every second name of a field, for each shifts the places behind
/// it. A row of the export is read by the structs of these files.
#[test]
fn every_second_name_of_a_field_is_known() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let (mut files, mut folders) = (vec![source.join("mirror.rs")], vec![source.join("mirror")]);
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|kind| kind == "rs") {
                files.push(path);
            }
        }
    }
    let mut found = BTreeSet::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        let mut owner = "";
        for line in text.lines().map(str::trim) {
            let words = line.split([' ', '<', '(', '{']);
            if line.starts_with("pub") || line.starts_with("struct") {
                let name = words.skip_while(|word| *word != "struct").nth(1);
                owner = name.unwrap_or(owner);
            }
            let names = line.split(concat!("alias", " = \"")).skip(1);
            for name in names.filter_map(|rest| rest.split('"').next()) {
                found.insert((owner.to_string(), name.to_string()));
            }
        }
    }
    let known = ALSO.map(|(owner, name)| (owner.to_string(), name.to_string()));
    assert_eq!(found, BTreeSet::from(known));
    // And what they are for: the field behind it, and either name.
    let unit = r#"{"x":1,"y":2,"kind":"UNIT_SCOUT","id":65536,"moves":2.5}"#;
    let by_kind = compare::<StateUnit>(unit).unwrap();
    assert_eq!(
        compare::<StateUnit>(&unit.replace("kind", "type")).unwrap(),
        by_kind
    );
    assert_eq!(compare::<StateUnit>(&unit.replace("id", "type")), None);
}

/// No row may be too dense for the tape it gets in a game.
fn in_a_game<T: DeserializeOwned + Debug>(row: &str) {
    let read = super::read::<T>(row).or_else(|| super::read(row));
    let read = read.map(|value| format!("{value:?}"));
    assert_eq!(read, Some(compare::<T>(row).expect("a tape has every row")));
}

/// Every recorded row of the export among the test data, by both readers.
#[test]
fn recorded_rows_read_the_same() {
    let folder =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/differential");
    let mut read = [0; 3];
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if !path.to_string_lossy().ends_with("_events.jsonl") {
            continue;
        }
        for line in std::fs::read_to_string(path).unwrap().lines() {
            let row: Value = serde_json::from_str(line).unwrap();
            assert_eq!(roomy::<Value>(line), Some(row.clone()));
            match row["kind"].as_str() {
                Some("state") => {
                    in_a_game::<StateSnapshot>(line);
                    read[0] += 1;
                }
                Some("tiles") => {
                    in_a_game::<TilesChunk>(line);
                    read[1] += 1;
                }
                Some("seat") => {
                    in_a_game::<Seat>(line);
                    read[2] += 1;
                }
                _ => {}
            }
        }
    }
    assert!(read[0] > 10 && read[1] > 5 && read[2] > 3, "{read:?}");
}

#[test]
fn an_empty_table_of_lua_is_an_empty_list() {
    let state = r#"{"turn":5,"seat":[],"cities":[],"strategic_resources":[],"attitude_rules":[]}"#;
    compare::<StateSnapshot>(state).unwrap();
    compare::<BTreeMap<String, SeatVictories>>(r#"{"a":[],"b":{}}"#).unwrap();
    compare::<BTreeMap<String, Option<PlotDistrictHealth>>>(r#"{"a":[],"b":{},"c":null}"#).unwrap();
    // A pair of three is no pair, and one of one is none either.
    assert_eq!(
        compare::<BTreeMap<String, (i32, i32)>>(r#"{"a":[1,2,3]}"#),
        None
    );
    assert_eq!(
        compare::<BTreeMap<String, (i32, i32)>>(r#"{"a":[1]}"#),
        None
    );
    compare::<BTreeMap<String, (i32, i32)>>(r#"{"a":[1,2]}"#).unwrap();
}
