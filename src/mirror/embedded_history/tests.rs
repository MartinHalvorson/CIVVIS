//! The host retains the same observations across a change of journal offsets.

use super::*;
use crate::mirror::{
    append_embedded_board, append_embedded_events, events_generation, line_ranges_containing,
    Snapshot, SnapshotPrefix,
};
use std::path::Path;

// Older rows and the ordinary decoder have no projection to hand over.
fn remember(raw: &str, range: (usize, usize), state: &crate::mirror::StateSnapshot) {
    remember_board(raw, range, state, None);
}

fn log() -> std::rc::Rc<String> {
    EVENTS_READ.with(|cell| cell.borrow().as_ref().unwrap().text.clone())
}

#[test]
fn retirement_preserves_the_snapshot_active_board_refusals_and_dormant_ledgers() {
    let path = Path::new("/seat/events.jsonl");
    let terrain = "{\"kind\":\"tiles\",\"turn\":3,\"plots\":[]}\r\n";
    let before = "{\"kind\":\"order_refused\",\"turn\":3,\"why\":\"denied\"}\n";
    let board = "{\"kind\":\"state\",\"turn\":3,\"run\":\"one\",\"gold\":88,\"frame\":1,\"unit_maintenance_discount\":0}\n";
    let after = "{\"kind\":\"combat\",\"turn\":3}\n";
    let next = "{\"kind\":\"state\",\"turn\":4,\"gold\":100}\n";
    let raw = [terrain, before, board, after, next].concat();
    append_embedded_events(path, &raw, true);
    let raw = log();
    let generation = events_generation(path, &raw).unwrap();
    SNAPSHOT_PREFIX.with(|cell| {
        *cell.borrow_mut() = Some(SnapshotPrefix {
            path: path.into(),
            generation,
            covered: 1,
            max_turn: 3,
            snapshot: Snapshot {
                turn: 3,
                width: 60,
                ..Default::default()
            },
        });
    });
    assert_eq!(line_ranges_containing(&raw, "\"tiles\"").len(), 1);
    assert_eq!(line_ranges_containing(&raw, "order_refused").len(), 1);
    for (start, end) in line_ranges_containing(&raw, "\"state\"") {
        let event = serde_json::from_str(&raw[start..end]).unwrap();
        embedded_ledger_state(&raw, start, end, event).unwrap();
    }
    let mut dormant = 0;
    let mut midway = (terrain.len() + before.len() + board.len()) as u64;
    let mut current = raw.len() as u64;
    let mut cursors = [&mut dormant, &mut midway, &mut current];
    compact_embedded_history(3, &mut cursors);
    assert_eq!(log(), raw);
    compact_embedded_history(4, &mut cursors);
    let compact = log();
    assert_eq!(events_generation(path, &compact), Some(generation));
    assert_eq!(dormant, 0);
    assert_eq!(&compact[midway as usize..], [after, next].concat());
    assert_eq!(current, compact.len() as u64);
    assert!(compact.starts_with(before));
    assert!(compact.contains("\"turn\":3,\"unit_maintenance_discount\":0"));
    assert!(!compact.contains("\"gold\":88"));
    assert_eq!(
        line_ranges_containing(&compact, "order_refused"),
        [(0, before.len() - 1)]
    );
    assert!(line_ranges_containing(&compact, "\"tiles\"").is_empty());
    SNAPSHOT_PREFIX.with(|cell| {
        let kept = cell.borrow();
        let kept = kept.as_ref().unwrap();
        assert_eq!(kept.covered, 0);
        assert_eq!(kept.snapshot.width, 60);
    });
    // A held reader sees the original bytes. A new game gets no old prefix.
    assert!(raw.starts_with(terrain));
    append_embedded_events(path, "", true);
    assert!(log().is_empty());
    SNAPSHOT_PREFIX.with(|cell| assert!(cell.borrow().is_none()));
}

#[test]
fn retain_era_climate_and_era_spelling_and_read_the_rest_once() {
    use crate::mirror::dedication_history::Observation;
    let mut board = serde_json::json!({
        "kind":"state", "run":"seat", "turn":31, "world_era":2,
        "climate":{"level":3, "co2_total":500}, "unit_maintenance_discount":0,
        "boosted_techs":["TECH_FLIGHT"], "boosted_civics":[],
        "cities":[{"id":9,"name":"Salé","original_owner":2,
                   "buildings":["BUILDING_LIBRARY"],
                   "districts":[{"type":"DISTRICT_CAMPUS","x":5,"y":8},
                                {"type":"DISTRICT_HARBOR","x":2,"y":9,"complete":null}]}],
        "rivals":[{"player":1,"government":"GOVERNMENT_OLIGARCHY",
            "cities":[{"x":2,"y":3}],
            "units":[{"x":8,"y":2,"class":"PROMOTION_CLASS_MELEE",
                      "combat":25,"embarked":false}]}]
    });
    let said = |line: &str| format!("{:?}", serde_json::from_str::<Observation>(line).unwrap());
    for line in [board.to_string(), board.to_string().replace(":", ": ")] {
        let record = serde_json::from_str::<Record>(&line).unwrap();
        let fallback = serde_json::from_value::<Record>(board.clone()).unwrap();
        let (original, Some(paired)) =
            crate::mirror::json_tape::read_pair::<Value, Record>(&line).unwrap()
        else {
            panic!("the ledger should read the same tape");
        };
        assert_eq!(original, board);
        assert_eq!(paired.receipt(), record.receipt());
        assert_eq!(paired.text(&line), record.text(&line));
        assert_eq!(format!("{:?}", paired.observation().unwrap()), said(&line));
        assert_eq!(record.board(), Some(31));
        assert_eq!(record.receipt(), fallback.receipt());
        let text = record.text(&line).unwrap();
        assert_eq!(fallback.text(&line).unwrap(), text);
        let mut kept = board.clone();
        for once in ["boosted_techs", "boosted_civics", "cities", "rivals"] {
            kept.as_object_mut().unwrap().remove(once);
        }
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), kept);
        assert!(text.contains("\"turn\":31,\"unit_maintenance_discount\":0"));
        assert_eq!(
            text.contains("\"world_era\":2"),
            line.contains("\"world_era\":2")
        );
        assert_eq!(format!("{:?}", record.observation().unwrap()), said(&line));
    }
    // What the reader of the whole row makes nothing of, this one does not either.
    for (member, value) in [("run", Value::Null), ("world_era", serde_json::json!("2"))] {
        board[member] = value;
        let line = board.to_string();
        let record = serde_json::from_str::<Record>(&line).unwrap();
        assert!(serde_json::from_str::<Observation>(&line).is_err());
        assert!(record.observation().is_none(), "{member}");
        board[member] = serde_json::json!("seat");
    }
    board["boosted_techs"] = Value::Bool(true);
    let (original, projection) =
        crate::mirror::json_tape::read_pair::<Value, Record>(&board.to_string()).unwrap();
    assert_eq!(original, board);
    assert!(projection.is_none());
}

#[test]
fn cached_boards_keep_the_raw_frame_and_same_history_even_after_an_offset_shift() {
    let path = Path::new("/seat/events.jsonl");
    let journal = include_str!("../../../tests/fixtures/differential/live_mirror_events.jsonl");
    let mut boards: Vec<_> = journal
        .lines()
        .filter_map(|line| {
            let mut event = serde_json::from_str::<Value>(line).ok()?;
            if event["kind"] != "state" {
                return None;
            }
            event["ctx"] = Value::String("agent".to_string());
            event["run"] = Value::String("test".to_string());
            Some(event)
        })
        .take(3)
        .collect();
    // Read a long row between two opening boards. Only the long row
    // supplies its receipt straight away. All three must survive the cut.
    boards[1]["padding"] = Value::String("x".repeat(32 * 1024));
    let lines: String = boards.iter().map(|state| format!("{state}\n")).collect();
    append_embedded_events(path, &lines, true);
    let raw = log();
    let ranges = line_ranges_containing(&raw, "\"state\"");
    assert_eq!(ranges.len(), 3);
    for (&range, event) in ranges.iter().zip(&boards) {
        let turn = event["turn"].as_u64().unwrap() as u32;
        assert!(read_requested(&raw, range, turn + 1).is_none());
        let mut state = read_requested(&raw, range, turn).unwrap();
        EVENTS_READ.with_borrow(|slot| {
            let newest = slot.as_ref().unwrap().history.decoded.back().unwrap();
            assert_eq!(newest.range, range);
            assert_eq!(newest.record.is_some(), event.get("padding").is_some());
        });
        state.frame += 11;
        assert_ne!(
            state.frame,
            event["frame"].as_u64().unwrap_or_default() as u32
        );
    }
    for (&(start, end), event) in ranges.iter().zip(&boards) {
        let (receipt, state) = embedded_cached_state(&raw, start, end).unwrap();
        assert_eq!(
            state.frame,
            event["frame"].as_u64().unwrap_or_default() as u32
        );
        assert_eq!(receipt["ctx"], "agent");
        assert_eq!(receipt["run"], "test");
        assert_eq!(receipt["turn"], event["turn"]);
        assert_eq!(receipt.get("frame"), event.get("frame"));
    }
    compact_embedded_history(2, &mut []);
    let shifted = log();
    let &(start, end) = line_ranges_containing(&shifted, "\"state\"")
        .last()
        .unwrap();
    assert!(start < ranges[2].0);
    let (_, state) = embedded_cached_state(&shifted, start, end).unwrap();
    assert_eq!(state.turn, 2);
    assert!(embedded_cached_state(&raw, start, end).is_none());
    append_embedded_events(path, "", true);
    assert!(embedded_cached_state(&shifted, start, end).is_none());
}

#[test]
fn a_named_state_in_a_deal_never_enters_the_board_history() {
    let path = Path::new("/seat/events.jsonl");
    for size in [0, 32 * 1024] {
        let row = format!(
            "{{\"kind\":\"deal_session\",\"turn\":76,\"state\":{{}},\"detail\":\"{}\"}}\n",
            "x".repeat(size)
        );
        append_embedded_events(path, &row, true);
        let raw = log();
        assert!(read_requested(&raw, (0, row.len() - 1), 76).is_none());
        EVENTS_READ.with_borrow(|slot| assert!(slot.as_ref().unwrap().history.decoded.is_empty()));
    }
}

#[test]
fn requested_board_keeps_the_scan_rules_for_ambiguous_turns() {
    use crate::mirror::{latest_state_range_scan, requested_state};
    let path = Path::new("/seat/events.jsonl");
    let journal = include_str!("../../../tests/fixtures/differential/live_mirror_events.jsonl");
    let mut state = journal
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|row| row["kind"] == "state")
        .unwrap();
    state.as_object_mut().unwrap().remove("turn");
    let payload = state.to_string();
    let fields = [
        r#""turn":7"#,
        r#""turn":3,"nested":{"turn":7}"#,
        r#""turn":3,"turn":7"#,
        r#""tu\u0072n":7,"nested":{"turn":3}"#,
        r#""turn":null"#,
        r#""turn":7.0"#,
        r#""turn":"7""#,
        r#""turn":7,"turn":3"#,
    ];
    for (i, field) in fields.iter().enumerate() {
        let line = format!("{{{field},{}\n", &payload[1..]);
        append_embedded_events(path, &line, i == 0);
        let raw = log();
        for want in [3, 7, 8] {
            let reference = latest_state_range_scan(&raw, Some(want));
            let actual = requested_state(&raw, want).map(|(range, s)| (range, (s.turn, s.frame)));
            assert_eq!(actual, reference, "{field}, want {want}");
        }
    }
}

#[test]
fn same_turn_boards_are_skipped_only_for_the_previous_climate() {
    use crate::mirror::{climate_history, StateClimate, StateSnapshot};
    let path = Path::new("/seat/events.jsonl");
    let lines = concat!(
        "{\"kind\":\"state\",\"turn\":6,\"climate\":{\"level\":3,\"co2_total\":10,\"co2_ours\":2}}\n",
        "{\"kind\":\"state\",\"turn\":7,\"climate\":{\"level\":6,\"co2_total\":17,\"co2_ours\":3}}\n",
    );
    append_embedded_events(path, lines, true);
    let raw = log();
    let ranges = line_ranges_containing(&raw, "\"state\"");
    let mut state = StateSnapshot {
        turn: 7,
        climate: Some(StateClimate {
            level: 2,
            co2_total: Some(22.0),
            co2_ours: Some(5.0),
            ..Default::default()
        }),
        ..Default::default()
    };
    let (at, end) = ranges[1];
    let earlier = crate::mirror::state_from_json(&raw[at..end]).unwrap();
    remember(&raw, ranges[1], &earlier);
    assert!(!could_precede(&raw, ranges[1], 7));
    assert!(could_precede(&raw, ranges[1], 8));
    assert!(could_precede(&raw, ranges[0], 7));
    climate_history::note_rivals(&raw, raw.len(), &mut state);
    let climate = state.climate.unwrap();
    assert_eq!(climate.co2_rivals_per_turn, Some(9.0));
    assert_eq!(climate.peak_level, Some(6)); // Include same-turn rises.
    append_embedded_events(path, lines, true);
    assert!(could_precede(&raw, ranges[1], 7));
    assert!(could_precede(&log(), ranges[1], 7));
}

/// Blows and climates are read once in the life of a log. Every board is still
/// told what a reader of the whole log finds: after older boards were cut
/// down, and when an older board is asked for in between.
#[test]
fn deaths_and_the_highest_sea_level_are_those_of_a_full_read() {
    use crate::mirror::{climate_history, host_deaths, StateClimate, StateSnapshot};
    let path = Path::new("/seat/events.jsonl");
    let told = |raw: &str, start: usize, turn: u32| {
        let mut state = StateSnapshot {
            turn,
            climate: Some(StateClimate {
                co2_total: Some(9.0),
                ..Default::default()
            }),
            ..Default::default()
        };
        climate_history::note_rivals(raw, start, &mut state);
        let deaths = host_deaths::through(raw, start, turn);
        (deaths, state.climate.unwrap().peak_level)
    };
    append_embedded_events(path, "", true);
    let (mut most, mut highest) = (0, 0);
    for turn in 1..=16u32 {
        for frame in 0..3 {
            // The sea level goes up and down, and a unit can die twice.
            let level = [0, 1, 1, 3, 2, 5, 4, 2, 0, 6, 1, 7, 3, 2, 1, 0][turn as usize - 1];
            let state = serde_json::json!({
                "kind": "state", "turn": turn, "frame": frame, "padding": "x".repeat(90),
                "climate": {"co2_total": 9, "co2_ours": 1, "level": level}, "note": {"combat": 20},
            });
            let blow = serde_json::json!({
                "kind": "combat", "turn": turn, "defender_killed": frame != 1,
                "defender": {"type": "unit", "player": 2, "id": turn / 2 * 10 + frame},
            });
            append_embedded_events(path, &format!("{state}\n{blow}\n"), false);
            let raw = log();
            let boards = line_ranges_containing(&raw, "\"state\"");
            let &(start, end) = boards.last().unwrap();
            let event = serde_json::from_str(&raw[start..end]).unwrap();
            embedded_ledger_state(&raw, start, end, event).unwrap();
            // Nobody keeps this copy, so it is read from the start every time.
            let copy = raw.to_string();
            let older = boards[boards.len() / 2].0;
            for (at, turn) in [(start, turn), (older, turn / 2), (start, turn)] {
                let known = told(&raw, at, turn);
                assert_eq!(known, told(&copy, at, turn), "turn {turn}, byte {at}");
                most = most.max(known.0.len());
                highest = highest.max(known.1.unwrap());
            }
        }
        compact_embedded_history(turn, &mut []);
        assert!(turn < 3 || log().matches("xxxx").count() < 6 * 90 / 4);
    }
    assert!(most > 12 && highest == 7, "{most} deaths, level {highest}");
    append_embedded_events(path, "", true);
    assert_eq!(told(&log(), 0, 5), (Vec::new(), Some(0)));
}

/// An order to use a Great Person can fail, and then they still stand on the
/// next board. The built-in planner has to remember that after it has cut the
/// board down to what other readers need.
#[test]
fn a_great_person_who_was_not_used_stays_unused_once_their_boards_are_cut_down() {
    use crate::mirror::great_people_used::through;
    let path = Path::new("/seat/events.jsonl");
    let who = |name: &str| format!("GREAT_PERSON_INDIVIDUAL_{name}");
    let order = |turn: u32, name: &str| {
        let row = serde_json::json!({"kind":"gp", "turn":turn, "action":"activated",
            "individual":who(name), "x":4, "y":6});
        format!("{row}\n")
    };
    let board = |turn: u32, people: &[(&str, i64)]| {
        let units: Vec<_> = people
            .iter()
            .map(|&(name, charges)| {
                serde_json::json!({"id":7, "kind":"UNIT_GREAT_ENGINEER", "x":4, "y":6,
                    "great_person":{"individual":who(name), "charges":charges}})
            })
            .collect();
        let row = serde_json::json!({"kind":"state", "turn":turn, "run":"seat", "gold":88,
            "unit_maintenance_discount":0, "units":units,
            "cities":[{"id":65536 + turn, "name":"Kerma", "original_owner":0, "x":1, "y":1}]});
        format!("{row}\n")
    };
    let (jane, isaac) = ("JANE_DREW", "ISAAC_NEWTON");
    let turns = [
        (String::new(), board(5, &[(jane, 1), (isaac, 1)])),
        (
            order(5, jane) + &order(5, isaac),
            board(5, &[(jane, 1), (isaac, 1)]),
        ),
        (String::new(), board(6, &[(jane, 1)])),
        (String::new(), board(7, &[(jane, 1)])),
        (String::new(), board(8, &[(jane, 1)])),
        (order(8, jane), board(8, &[(jane, 1)])),
        (String::new(), board(9, &[])),
        (String::new(), board(10, &[])),
    ];
    append_embedded_events(path, "", true);
    let mut whole = String::new();
    let mut used = Vec::new();
    for (orders, state) in turns {
        append_embedded_events(path, &(orders.clone() + &state), false);
        whole = whole + &orders + &state;
        let kept = log();
        let start = kept.len() - state.len();
        let event = serde_json::from_str(state.trim_end()).unwrap();
        let mut short = embedded_ledger_state(&kept, start, kept.len() - 1, event).unwrap();
        let mut long = short.clone();
        through(path, &kept, start).record_on(&mut short);
        // The app reads the same log, but whole and from its first row.
        through(path, &whole, whole.len() - state.len()).record_on(&mut long);
        assert_eq!(short.great_people_used, long.great_people_used);
        assert_eq!(short.great_people_used_at, long.great_people_used_at);
        assert_eq!(short.great_people_missed, long.great_people_missed);
        used.push(short.great_people_used.len());
        let turn = short.turn;
        drop(kept);
        compact_embedded_history(turn, &mut []);
    }
    // Isaac Newton is gone on turn 6. Jane Drew is used at the second try.
    assert_eq!(used, [0, 0, 1, 1, 1, 1, 2, 2]);
    // And none of the cut boards says who stood there.
    assert!(!log().contains("charges"));
}

/// The rows of one look at a game with a bit of everything that is read of the
/// turns before a board.
fn look(turn: u32, frame: u32) -> String {
    let era = turn / 9;
    let row = |mut row: Value| {
        row["turn"] = turn.into();
        row["frame"] = frame.into();
        row["ctx"] = "agent".into();
        row["run"] = "seat".into();
        format!("{row}\n")
    };
    let first = |names: &[&'static str], n: u32| names[..names.len().min(n as usize)].to_vec();
    let mut rows = String::new();
    if turn == 1 && frame == 0 {
        rows +=
            "{\"civ\":\"CIVILIZATION_NUBIA\",\"kind\":\"seat\",\"local_player\":0,\"players\":4}\n";
    }
    let plot = |x: u32, y: u32| serde_json::json!({"x":x, "y":y, "t":"TERRAIN_GRASS", "o":0});
    // The first look at a turn has just made the log shorter by two boards. This one
    // is longer than that. A cursor that did not move with the log passes over the
    // blow here and over the board before, with the highest sea of the game.
    let long = frame == 1 && [20, 32].contains(&turn);
    let mut plots: Vec<_> = (0..10).map(|n| plot(n, (turn + frame) % 10)).collect();
    // The city changes hands on turn 25. Its previous owner's board named
    // the wonder. Neither frame of the capture turn does.
    if turn == 24 {
        plots.push(serde_json::json!({"x":3,"y":1,"t":"TERRAIN_GRASS","o":3,
            "d":"DISTRICT_WONDER","wo":"BUILDING_PYRAMIDS"}));
    } else if turn == 25 && frame == 0 {
        plots.push(
            serde_json::json!({"x":3,"y":1,"t":"TERRAIN_GRASS","o":0,"oc":65538,
            "d":"DISTRICT_WONDER","dc":true,"vis":true}),
        );
    }
    rows += &row(
        serde_json::json!({"kind":"tiles", "width":20, "height":20, "chunk":1,
        "delta":turn > 1, "plots":plots}),
    );
    // What the turn before did, and how its orders went.
    rows += &row(serde_json::json!({"kind":"host_move", "unit":9, "x":turn, "y":3}));
    rows += &row(serde_json::json!({"kind":"order_verified", "order_kind":"unit", "subject":9}));
    rows += &row(
        serde_json::json!({"kind":"order_failed", "order_kind":"buy", "subject":3,
        "verb":if turn == 7 { "LUXURY_ANY;RESOURCE_WINE=3" } else { "BUY_GOLD" }}),
    );
    rows += &row(
        serde_json::json!({"kind":"settlement_loyalty", "available":turn % 4 != 0,
        "plots":[{"x":1, "y":(turn + frame) % 10, "loyalty":-3.5}]}),
    );
    rows += &row(
        serde_json::json!({"kind":"combat", "defender_killed":turn % 3 == 0 || long,
        "attacker":{"type":"unit", "player":0, "id":9, "x":2, "y":2},
        "defender":{"type":"unit", "player":3, "id":turn * 4 + frame, "x":3, "y":3}}),
    );
    if long {
        rows += &row(
            serde_json::json!({"kind":"tiles", "width":20, "height":20, "chunk":1, "delta":false,
            "plots":(0..400).map(|n| {
                let mut plot = plot(n % 20, n / 20);
                plot["p"] = (n % 150 == 7).into();
                plot
            }).collect::<Vec<_>>()}),
        );
    }
    if turn % 5 == 0 {
        rows += &row(
            serde_json::json!({"kind":"improved", "im":"IMPROVEMENT_FARM", "x":turn % 10, "y":2}),
        );
        rows += &row(
            serde_json::json!({"kind":"found_refused", "why":"too close", "x":turn % 10, "y":4}),
        );
    }
    if turn == 14 && frame == 0 {
        rows += &row(
            serde_json::json!({"kind":"gp", "action":"activated", "x":4, "y":6,
            "individual":"GREAT_PERSON_INDIVIDUAL_ISAAC_NEWTON"}),
        );
    }
    let cities: Vec<_> = (0..1 + turn / 12)
        .filter(|&n| !(n == 2 && turn == 24))
        .map(|n| {
            let age = turn - n * 12;
            let built = first(
                &[
                    "BUILDING_MONUMENT",
                    "BUILDING_LIBRARY",
                    "BUILDING_AMPHITHEATER",
                    "BUILDING_UNIVERSITY",
                    "BUILDING_FACTORY",
                ],
                (age + frame) / 5,
            );
            let campus =
                serde_json::json!({"type":"DISTRICT_CAMPUS", "x":n + 1, "y":3, "complete":age > 6});
            let owner = if n == 2 { 3 } else { 0 };
            let mut city = serde_json::json!({"id":65536 + n, "name":format!("City {n}"), "original_owner":owner,
                "x":n + 1, "y":2, "pop":1 + age / 6, "buildings":built, "districts":[campus]});
            if n == 2 && turn == 25 {
                city["buildings"] = serde_json::json!(["BUILDING_PYRAMIDS"]);
                city["districts"] = serde_json::json!([{"type":"DISTRICT_WONDER","x":3,"y":1,"complete":true}]);
                if frame == 0 {
                    city["captured_from"] = owner.into();
                }
            }
            city
        })
        .collect();
    let newton = serde_json::json!({"id":7, "kind":"UNIT_GREAT_SCIENTIST", "x":4, "y":6,
        "great_person":{"individual":"GREAT_PERSON_INDIVIDUAL_ISAAC_NEWTON", "charges":1}});
    let games = |left: i64, ours: f64| {
        serde_json::json!({"type":"EMERGENCY_WORLD_GAMES", "begun":true, "turns_left":left,
            "success":left < 0, "members":[0, 3],
            "scores":[{"player":0, "score":ours, "tier":0}, {"player":3, "score":40.0, "tier":1}]})
    };
    let level = if (turn, frame) == (20, 0) {
        7
    } else {
        [0, 1, 3, 2, 4, 2, 5, 3][turn as usize / 5 % 8]
    };
    rows += &row(
        serde_json::json!({"kind":"state", "unit_maintenance_discount":0, "gold":turn,
        "world_era":era, "dedication_choices":u32::from(turn % 9 == 0),
        "climate":{"level":level, "co2_total":turn * 30, "co2_ours":turn * 10},
        "boosted_techs":first(&["TECH_WRITING", "TECH_CURRENCY", "TECH_MACHINERY", "TECH_ASTRONOMY"],
            (turn + frame) / 8),
        "boosted_civics":first(&["CIVIC_FOREIGN_TRADE", "CIVIC_GUILDS", "CIVIC_EXPLORATION"], turn / 11),
        "cities":cities, "units":if turn < 14 { vec![newton] } else { vec![] },
        "emergencies":match turn {
            10 | 28 => vec![games(1, 90.0)],
            11 => vec![games(-1, 100.0)],
            29 => vec![games(-1, 30.0)],
            _ => vec![],
        },
        "rivals":[{"player":3, "civ":"CIVILIZATION_GERMANY", "at_war":true,
            "government":if turn < 34 { "GOVERNMENT_COMMUNISM" } else { "GOVERNMENT_DEMOCRACY" },
            "cities":[{"id":3, "name":"Aachen", "x":8, "y":8, "pop":3}],
            "units":[{"id":5, "x":turn % 6, "y":6, "kind":"UNIT_LINE_INFANTRY", "hp":100, "combat":65,
                "class":"PROMOTION_CLASS_MELEE"}]}],
        "padding":"x".repeat(9000)}),
    );
    if frame == 0 && [16, 25].contains(&turn) {
        let named = "+4 [ICON_Strength] Combat Strength from Oligarchy";
        let text = if turn == 16 {
            serde_json::json!({"PREVIEW_TEXT_MODIFIER":[named]})
        } else {
            serde_json::json!({})
        };
        rows += &row(
            serde_json::json!({"kind":"preview", "unit":9, "x":turn % 6, "y":6, "verb":"ATTACK",
            "preview":{"defender_modifier_text":text}}),
        );
    }
    rows
}

/// The planner inside the game keeps little of a turn that is over. Every board
/// still has to be told what a reader of the whole log tells it, or the mod and
/// the app play differently from then on. A new reader of earlier boards needs
/// its rows in [`look`].
#[test]
fn the_cut_log_tells_a_board_what_the_whole_log_tells_it() {
    tell_every_board(false);
}

/// The same when the boards of a turn are cut down while it is still played, and
/// its orders settled from the decoded ones. So it goes inside the game.
#[test]
fn a_log_cut_within_the_turn_tells_a_board_the_same() {
    tell_every_board(true);
}

#[test]
fn a_map_row_leaves_the_log_its_pillaged_plots() {
    let row = r#"{"chunk":2,"ctx":"agent","delta":true,"frame":3,"height":9,"kind":"tiles","plots":[{"t":"TERRAIN_GRASS","x":1,"y":2,"yl":[1,0]},{"p":true,"vis":true,"x":3,"y":4},{"p":false,"x":5,"y":6},{"d":"DISTRICT_CAMPUS","p":true,"x":7,"y":8}],"run":"r","turn":12,"utc":"[}]","width":20}"#;
    let chunk = tiles_chunk(row).unwrap();
    assert!(pillaged_only(row, &chunk).is_none()); // Not where the plots end.
    let row = row.replace("[}]", "now");
    let mut told: Value = serde_json::from_str(&row).unwrap();
    told["plots"] = serde_json::json!([{"p":true,"vis":true,"x":3,"y":4},
        {"p":true,"vis":false,"x":7,"y":8}]);
    let kept = pillaged_only(&row, &chunk).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&kept).unwrap(), told);
}

#[test]
fn a_cut_moves_long_rows_by_whole_words_and_says_the_same() {
    let long = |n: usize| format!("{{\"row\":\"{}\"}}\n", "x".repeat(LONG + n));
    let mut moved = 0;
    for gone in 0..9 {
        for shorter in 0..9 {
            let rows = [
                "o".repeat(gone) + "\n",
                long(gone),
                format!(
                    "{{\"kind\":\"state\",\"cities\":{}}}\n",
                    "7".repeat(shorter + 1)
                ),
                long(shorter),
                "\"short\"\n".to_string(),
                "oo\n".to_string(),
                "\"last\"\n".to_string(),
            ];
            let mut text = rows.concat();
            let start = |row: usize| rows[..row].iter().map(String::len).sum::<usize>();
            let edit = |row: usize, end: usize, said: &str| Edit {
                start: start(row),
                end,
                text: said.to_string(),
            };
            let board = "{\"kind\":\"state\"}";
            let cut = Cut::new(
                vec![
                    edit(5, start(6), ""),
                    edit(0, start(1), ""),
                    edit(2, start(3) - 1, board),
                ],
                text.len(),
            );
            cut.apply(&mut text);
            for row in [1, 3, 4, 6] {
                let at = cut.moved(start(row));
                assert!(
                    text[at..].starts_with(&rows[row]),
                    "{gone} {shorter}: {row}"
                );
                if rows[row].len() > LONG {
                    assert!((start(row) - at).is_multiple_of(4) || start(row) - at < 4);
                    moved += usize::from((start(row) - at).is_multiple_of(4));
                }
            }
            let (at, end) = cut.row((start(2), start(3) - 1), "\"state\"").unwrap();
            assert_eq!(text[at..end].replace(' ', ""), board);
            assert_eq!(cut.row((0, gone), "o"), None);
            assert_eq!(text.lines().filter(|row| !row.is_empty()).count(), 5);
            assert!(text.len() <= rows.concat().len());
        }
    }
    assert!(moved > 120, "{moved}");
}

/// The newest row that is a board.
fn newest_board(raw: &str) -> (usize, usize) {
    *line_ranges_containing(raw, "\"state\"").last().unwrap()
}

fn tell_every_board(decoded: bool) {
    use crate::mirror::{line_hits, snapshot_from_events_at, state_from_events, state_from_json};
    use std::io::Write;
    let seat = Path::new("/seat/events.jsonl");
    let folder =
        std::env::temp_dir().join(format!("civvis-cut-log-{decoded}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let whole = folder.join("events.jsonl");
    let mut file = std::fs::File::create(&whole).unwrap();
    let told = |path: &Path, turn: u32| {
        let state = state_from_events(path, Some(turn)).unwrap();
        let snapshot = snapshot_from_events_at(path, Some(turn)).unwrap();
        if turn == 25 {
            let city = state.cities.iter().find(|c| c.id == 65538).unwrap();
            assert_eq!(city.captured_from.is_some(), state.frame == 0);
            let placed = snapshot.captured_plots(&state, city).unwrap();
            assert_eq!(placed.wonders[0].kind, "BUILDING_PYRAMIDS");
            assert_eq!(placed.captured_from, city.captured_from);
        }
        (format!("{state:#?}\n{snapshot:#?}"), state)
    };
    let mut cards = Vec::new();
    let mut activity = Vec::new();
    let mut last = None;
    let mut unsettled = Vec::new();
    for turn in 1..=40u32 {
        for frame in 0..1 + turn % 3 {
            let rows = look(turn, frame);
            // The game names the turn, and the log then leaves out the map's sweeps.
            let known = if decoded { turn } else { 0 };
            // The Workshop leaves empty rows between them, as the request happens to lie.
            BLANKS.set(Some((turn + frame) as usize % 4));
            append_embedded_board(seat, &rows, turn == 1 && frame == 0, known);
            if frame == 1 && [20, 32].contains(&turn) {
                let raw = log();
                let plots = raw.matches("TERRAIN_GRASS").count();
                assert_eq!(plots > 400, !decoded, "turn {turn}, look {frame}");
                assert_eq!(raw.matches("\"p\":true").count(), 3);
            }
            file.write_all(rows.as_bytes()).unwrap();
            if decoded {
                let raw = log();
                let (start, end) = newest_board(&raw);
                // The Workshop already read this board from a tape before
                // the receipt shared it. Only the desktop text decoder
                // adds diagnostics for the fixture's extra fields.
                let line = &raw[start..end];
                let board = crate::mirror::json_tape::read::<crate::mirror::StateSnapshot>(line)
                    .unwrap_or_else(|| state_from_json(line).unwrap());
                read_requested(&raw, (start, end), board.turn).unwrap();
                let record = serde_json::from_str::<Record>(&raw[start..end]).unwrap();
                unsettled.push((record.receipt(), format!("{board:?}")));
            }
            let (short, state) = told(seat, turn);
            // One log is kept on a thread, so the whole one is read on its own.
            let long = std::thread::scope(|scope| {
                let long = scope.spawn(|| told(&whole, turn).0);
                long.join().unwrap()
            });
            for (short, long) in short.lines().zip(long.lines()) {
                assert_eq!(short, long, "turn {turn}, look {frame}");
            }
            assert_eq!(short.len(), long.len(), "turn {turn}, look {frame}");
            // The orders of a look are settled on the next one.
            let kept = log();
            let settled = line_ranges_containing(&kept, "\"state\"");
            if !decoded {
                for &(start, end) in settled.iter().rev().take(2).rev() {
                    let event = serde_json::from_str(&kept[start..end]).unwrap();
                    embedded_ledger_state(&kept, start, end, event).unwrap();
                }
            } else if frame == 0 && turn > 1 {
                // The orders of a whole turn are settled on the next one's first look.
                let found: Vec<_> = settled
                    .iter()
                    .filter_map(|&(start, end)| embedded_cached_state(&kept, start, end))
                    .map(|(receipt, board)| (receipt, format!("{board:?}")))
                    .collect();
                assert_eq!(found, unsettled, "turn {turn}");
                unsettled.drain(..unsettled.len() - 1);
            }
            drop(kept);
            compact_embedded_history(turn, &mut []);
            EVENTS_READ.with_borrow(|slot| {
                let read = slot.as_ref().unwrap();
                for (needle, hit) in &read.hits {
                    let mut fresh = Vec::new();
                    line_hits(&read.text[..hit.scanned], 0, needle, &mut fresh);
                    assert_eq!(*hit.lines, fresh, "{needle:?} on turn {turn}, look {frame}");
                }
            });
            // One board stands whole. The other is needed for the city it lost.
            if decoded {
                let whole = log().matches("\"padding\"").count();
                let captured = (turn, frame) == (25, 1);
                assert_eq!(
                    whole,
                    1 + usize::from(captured),
                    "turn {turn}, look {frame}"
                );
            }
            // How the orders of this turn went is still to be read, and only that.
            let moves = log().matches("\"host_move\"").count();
            assert_eq!(moves, frame as usize + 1, "turn {turn}, look {frame}");
            cards.push(state.previewed_cards.len());
            activity.extend(state.observed_dedication_activity.clone());
            last = Some(state);
        }
    }
    BLANKS.set(None);
    let last = last.unwrap();
    // The log has something for every reader.
    assert!(cards.contains(&0) && cards.contains(&1), "{cards:?}");
    assert!(activity.iter().any(|said| said.contains_key("eureka")
        && said.contains_key("science_building")
        && said.contains_key("district")));
    assert_eq!(last.competition_results.len(), 2);
    assert_eq!(last.world_era_since, Some(36));
    assert_eq!(last.climate.unwrap().peak_level, Some(7));
    assert!(last.great_people_used.contains("isaac_newton"));
    assert!(!last.great_people_missed.is_empty());
    assert!(last.confirmed_unit_deaths.len() > 12);
    assert!(!last.refused_sites.is_empty());
    let kept = log();
    let size = std::fs::metadata(&whole).unwrap().len() as usize;
    assert!(kept.len() < size / 8, "{} of {size}", kept.len());
    assert_eq!(
        kept.matches("\"host_move\"").count(),
        kept.matches("\"order_verified\"").count()
    );
    // What a preview said is remembered, and the row is gone with its turn.
    assert!(!kept.contains("\"preview\""));
    // A barter ledger may not have come that far.
    assert_eq!(kept.matches("LUXURY_ANY;").count(), 2);
    append_embedded_events(seat, "", true);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The orders of a turn are settled from its boards as they were decoded: their rows are
/// cut down. A board that an early look has used is there again once that is taken back.
#[test]
fn an_early_look_uses_up_no_board() {
    use crate::mirror::{mark_embedded_events, rewind_embedded_events};
    let seat = Path::new("/seat/events.jsonl");
    // As the planner in the game keeps each board that it decides on.
    let decode = || {
        let raw = log();
        let (start, end) = *line_ranges_containing(&raw, "\"state\"").last().unwrap();
        let state = serde_json::from_str(&raw[start..end]).unwrap();
        remember(&raw, (start, end), &state);
    };
    for turn in 1..=2u32 {
        for frame in 0..3 {
            append_embedded_events(seat, &look(turn, frame), turn == 1 && frame == 0);
            decode();
            compact_embedded_history(turn, &mut []);
        }
    }
    let settled = || {
        let raw = log();
        let boards = line_ranges_containing(&raw, "\"state\"");
        let known = |&(start, end): &(usize, usize)| {
            embedded_cached_state(&raw, start, end).map(|known| format!("{known:?}"))
        };
        boards.iter().filter_map(known).collect::<Vec<_>>()
    };
    let event = |turn: u32| {
        let rows = look(turn, 0);
        rows.lines().last().unwrap().to_owned() + "\n"
    };
    append_embedded_events(seat, &event(3), false);
    let mark = mark_embedded_events().unwrap();
    decode();
    let early = settled();
    assert_eq!(early.len(), 4);
    rewind_embedded_events(mark);
    assert_eq!(settled(), early[..3]);
    append_embedded_events(seat, "", true);
}

/// A rival plans its next turn while the person plays theirs. When that turn
/// opens differently, its early board leaves the log again, and every board
/// from then on has to read as if it had never been there.
#[test]
fn an_early_board_taken_back_leaves_no_trace() {
    use crate::mirror::{
        mark_embedded_events, rewind_embedded_events, snapshot_from_events_at, state_from_events,
    };
    let play = |ahead: bool| {
        let seat = Path::new("/seat/events.jsonl");
        let told = |turn: u32| {
            let state = state_from_events(seat, Some(turn)).unwrap();
            let snapshot = snapshot_from_events_at(seat, Some(turn)).unwrap();
            format!("{state:#?}\n{snapshot:#?}")
        };
        let mut boards = Vec::new();
        let mut early = 0;
        for turn in 1..=40u32 {
            for frame in 0..1 + turn % 3 {
                let rows = look(turn, frame);
                let board = rows
                    .lines()
                    .rfind(|row| row.contains("\"kind\":\"state\""))
                    .unwrap();
                if ahead && turn > 1 && frame == 0 {
                    // Not the board of the turn: one a turn older, and longer.
                    let mut event: Value = serde_json::from_str(board).unwrap();
                    event["world_era"] = 9.into();
                    event["climate"]["level"] = 7.into();
                    event["units"] = serde_json::json!([]);
                    event["rivals"][0]["government"] = "GOVERNMENT_FASCISM".into();
                    event["padding"] = "early".repeat(4000).into();
                    let before = log();
                    append_embedded_events(seat, &format!("{event}\n"), false);
                    let mark = mark_embedded_events().unwrap();
                    assert!(told(turn).contains("world_era: Some(\n        9"));
                    let kept = log();
                    let (start, end) = *line_ranges_containing(&kept, "\"state\"").last().unwrap();
                    embedded_ledger_state(&kept, start, end, event).unwrap();
                    drop(kept);
                    rewind_embedded_events(mark);
                    assert_eq!(*log(), *before);
                    early += 1;
                }
                append_embedded_events(seat, &rows, turn == 1 && frame == 0);
                boards.push((turn, frame, told(turn)));
                compact_embedded_history(turn, &mut []);
            }
        }
        append_embedded_events(seat, "", true);
        assert_eq!(early, if ahead { 39 } else { 0 });
        boards
    };
    for (kept, plain) in play(true).into_iter().zip(play(false)) {
        let place = (kept.0, kept.1);
        for (kept, plain) in kept.2.lines().zip(plain.2.lines()) {
            assert_eq!(kept, plain, "turn and look {place:?}");
        }
        assert_eq!(kept, plain);
    }
}
