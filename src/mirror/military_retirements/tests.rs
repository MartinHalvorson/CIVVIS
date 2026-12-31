use super::*;
use crate::mirror::{snapshot_from_events_at, state_from_events, LiveMirror};
use std::io::Write;

fn board(turn: u32, frame: u32) -> String {
    format!(
        r#"{{"kind":"state","ctx":"agent","run":"ours","turn":{turn},"frame":{frame},"units":[]}}"#
    )
}

fn retired(id: u32, unit: &str) -> String {
    format!(
        r#"{{"kind":"gp","ctx":"agent","run":"ours","turn":109,"unit":{id},"kind_name":"UNIT_{unit}","action":"retired_by_civvis"}}"#
    )
}

#[test]
fn replans_find_retirements_in_the_embedded_word_index() {
    use crate::mirror::{append_embedded_events, EVENTS_READ};

    let path = std::path::Path::new("/seat/retirements.jsonl");
    let disband = retired(23, "ARCHER");
    let activated = disband.replace("retired_by_civvis", "activated");
    let other = disband.replace("\"gp\"", "\"note\"");
    let later = retired(29, "CROSSBOWMAN");
    let first = board(109, 0);
    let second = board(109, 1);
    for pad in 0..4 {
        let pad = " ".repeat(pad);
        let before = format!("{activated}\r\n{other}\n{first}\n{pad}{disband}\r\n");
        append_embedded_events(path, &before, true);
        append_embedded_events(path, &format!("{second}\n{later}\n"), false);
        let raw = EVENTS_READ.with_borrow(|slot| slot.as_ref().unwrap().text.clone());
        let at = |s: &str| {
            let start = raw.find(s).unwrap();
            read(&raw, start, start + s.len(), 109).kinds
        };
        assert!(at(&first).is_empty());
        assert_eq!(at(&second), ["UNIT_ARCHER"]);
        EVENTS_READ.with_borrow_mut(|slot| {
            let log = slot.as_mut().unwrap();
            // Native tests scan the text. Check that the Workshop index
            // sees the same candidates at every alignment of the action.
            assert!(!log.hits.contains_key("\"gp\""));
            let action = "\"retired_by_civvis\"";
            let mut hits = Vec::new();
            log.recent.hits(&raw, 0, action, &mut hits);
            assert_eq!(hits.len(), 3);
            assert_eq!(&hits, log.hits[action].lines.as_ref());
        });
    }
    append_embedded_events(path, "", true);
}

#[test]
fn a_disband_moves_with_the_board_when_the_previous_turn_is_cut() {
    use crate::mirror::embedded_history::{compact_embedded_history, embedded_ledger_state};
    use crate::mirror::{append_embedded_events, EVENTS_READ};

    let path = std::path::Path::new("/seat/disband.jsonl");
    let old = board(108, 0).replace("\"units\":[]", "\"gold\":88,\"units\":[]");
    let current = board(109, 1);
    let prior = retired(7, "SPEARMAN").replace("\"turn\":109", "\"turn\":108");
    let log = format!("{prior}\n{old}\n{}\n{current}\n", retired(9, "ARCHER"));
    append_embedded_events(path, &log, true);
    let text = || EVENTS_READ.with_borrow(|slot| slot.as_ref().unwrap().text.clone());
    let kinds = |raw: &str| {
        let start = raw.find(&current).unwrap();
        read(raw, start, start + current.len(), 109).kinds
    };
    let whole = text();
    let at = whole.find(&old).unwrap();
    embedded_ledger_state(
        &whole,
        at,
        at + old.len(),
        serde_json::from_str(&old).unwrap(),
    )
    .unwrap();
    assert_eq!(kinds(&whole), ["UNIT_ARCHER"]);
    compact_embedded_history(109, &mut []);
    let cut = text();
    assert!(!cut.contains("\"gold\":88"));
    assert!(cut.find(&current).unwrap() < whole.find(&current).unwrap());
    assert_eq!(kinds(&cut), kinds(&whole));
    append_embedded_events(path, "", true);
}

#[test]
fn only_our_accepted_military_disbands_before_this_board_count() {
    let folder = std::env::temp_dir().join(format!("civvis-retirements-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("events.jsonl");
    let mut log = std::fs::File::create(&path).unwrap();
    let read_board = |t| {
        (
            snapshot_from_events_at(&path, Some(t)).unwrap(),
            state_from_events(&path, Some(t)).unwrap(),
        )
    };
    writeln!(log,r#"{{"kind":"tiles","turn":109,"width":8,"height":8,"chunk":1,"plots":[{{"x":3,"y":3,"t":"TERRAIN_GRASS"}}]}}"#).unwrap();
    writeln!(log, "{}", board(109, 0)).unwrap();
    for event in [
        retired(3, "CROSSBOWMAN"),
        retired(3, "CROSSBOWMAN"),
        retired(4, "GREAT_PROPHET"),
        retired(5, "BUILDER"),
        retired(6, "MUSKETMAN").replace("ours", "elsewhere"),
        retired(7, "ARCHER").replace("gp", "unit_lost"),
        retired(8, "ARCHER").replace("agent", "spectator"),
        retired(9, "ARCHER").replace("retired_by_civvis", "delete_refused"),
        retired(10, "ARCHER").replace("109", "108"),
        retired(11, "ARCHER").replace("109", "1100"),
        retired(12, "NOT_A_UNIT"),
    ] {
        writeln!(log, "{event}").unwrap();
    }
    let (open, first) = read_board(109);
    let mut live = LiveMirror::new(&open, &first, 2, 1, 250, 0);
    assert_eq!(military_disbands_this_turn(&live.game, 0), 0);

    for (frame, expected) in [(1, 1), (2, 3)] {
        writeln!(log, "{}", board(109, frame)).unwrap();
        let (at, state) = read_board(109);
        live.sync(&at, &state, 0);
        let fresh = LiveMirror::new(&at, &state, 2, 1, 250, 0);
        for mirror in [&live, &fresh] {
            assert_eq!(military_disbands_this_turn(&mirror.game, 0), expected);
            assert_eq!(military_disbands_this_turn(&mirror.game, 1), 0);
        }
        if frame == 1 {
            writeln!(
                log,
                "{}\n{}",
                retired(23, "MUSKETMAN"),
                retired(41, "MAN_AT_ARMS")
            )
            .unwrap();
        }
    }
    writeln!(log, "{}", board(110, 0)).unwrap();
    let (after, later) = read_board(110);
    live.sync(&after, &later, 0);
    assert_eq!(military_disbands_this_turn(&live.game, 0), 0);
    drop(log);
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_dir(folder).unwrap();
}
