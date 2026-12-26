//! The host retains the same observations across a change of journal offsets.

use super::*;
use crate::mirror::{
    append_embedded_events, events_generation, line_ranges_containing, Snapshot, SnapshotPrefix,
};
use std::path::Path;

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
fn retain_dedication_presence_climate_people_preview_and_era_spelling() {
    let board = serde_json::json!({
        "kind":"state", "run":"seat", "turn":31, "world_era":2,
        "climate":{"level":3, "co2_total":500},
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
    for line in [board.to_string(), board.to_string().replace(":", ": ")] {
        let record = serde_json::from_str::<Record>(&line).unwrap();
        let (receipt, text) = record.evidence(&line, 31).unwrap();
        let fallback = serde_json::from_value::<Record>(board.clone()).unwrap();
        let (uncached_receipt, uncached_text) = fallback.evidence(&line, 31).unwrap();
        assert_eq!(receipt, uncached_receipt);
        assert_eq!(text, uncached_text);
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), board);
        assert_eq!(
            text.contains("\"world_era\":2"),
            line.contains("\"world_era\":2")
        );
    }
}

#[test]
fn cached_boards_keep_the_raw_frame_and_same_history_even_after_an_offset_shift() {
    let path = Path::new("/seat/events.jsonl");
    let journal = include_str!("../../../tests/fixtures/differential/live_mirror_events.jsonl");
    let boards: Vec<_> = journal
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
    let lines: String = boards.iter().map(|state| format!("{state}\n")).collect();
    append_embedded_events(path, &lines, true);
    let raw = log();
    let ranges = line_ranges_containing(&raw, "\"state\"");
    assert_eq!(ranges.len(), 3);
    for (&range, event) in ranges.iter().zip(&boards) {
        let mut state = serde_json::from_value(event.clone()).unwrap();
        remember(&raw, range, &state);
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
