use super::*;
use std::fs;

fn check(raw: &str) {
    for word in [
        "",
        "a",
        "aaaaaa",
        "aaaaaaa",
        "\"state\"",
        "\"combat\"",
        "host_move",
        "move_refused",
        "absent",
        "αβγδε",
        "state\r",
        "state\n",
    ] {
        let mut fresh = Vec::new();
        line_hits(raw, 0, word, &mut fresh);
        assert_eq!(line_ranges_containing(raw, word), fresh, "{word:?}");
    }
    for range in line_ranges_containing(raw, "") {
        let row = &raw[range.0..range.1];
        assert_eq!(
            place_in_row(row.as_bytes(), "host_move"),
            row.find("host_move")
        );
        let mut candidates = vec![range];
        retain_possible_turns(raw, &mut candidates, &[9]);
        assert_eq!(!candidates.is_empty(), turn_may_be_any(row, &[9]));
        assert_eq!(
            combat_line_may_match_in_log(raw, range),
            json_may_have_value(row, KIND, "\"combat\"")
        );
    }
}

#[test]
fn an_indexed_append_and_a_reader_that_missed_it_find_the_same_rows() {
    let path = std::env::temp_dir().join(format!("civvis-search-{}.jsonl", std::process::id()));
    let first = "move_refused αβγδε\r\nstate\n";
    fs::write(&path, first).unwrap();
    let old = read_events(&path).unwrap();
    check(&old);

    let board = format!(
        "{{\"kind\":\"state\",\"turn\":9,\"combat\":0,\"text\":\"{} host_move host_move\"}}\r\n",
        "a".repeat(18_000)
    );
    let mut log = format!("{first}{board}αβγδε\r\nmove_ref");
    fs::write(&path, &log).unwrap();
    let grown = read_events(&path).unwrap();
    assert_eq!(grown.as_str(), log.trim_end_matches("move_ref"));
    let range = (first.len(), first.len() + board.trim_end().len());
    EVENTS_READ.with_borrow(|slot| {
        let read = slot.as_ref().unwrap();
        assert_eq!(
            read.recent
                .places(&grown, range, "host_move")
                .unwrap()
                .len(),
            2
        );
    });
    check(&grown);
    assert_eq!(cached_turn_hint(&grown, range, 9), Some(true));
    assert_eq!(cached_turn_hint(&grown, range, 8), Some(false));
    assert_eq!(old.as_str(), first);
    assert_eq!(line_ranges_containing(&old, "host_move"), []);
    drop(grown);

    log.push_str("used\n");
    fs::write(&path, &log).unwrap();
    check(&read_events(&path).unwrap());
    log.push_str(&board.replace("\"state\"", "\"combat\""));
    fs::write(&path, &log).unwrap();
    let latest = read_events(&path).unwrap();
    check(&latest);
    // First query for this word must also scan the older prefix.
    assert_eq!(line_ranges_containing(&latest, "\"text\"").len(), 2);

    fs::write(&path, log.replace("host_move", "move_lost")).unwrap();
    let replaced = read_events(&path).unwrap();
    assert!(line_ranges_containing(&replaced, "host_move").is_empty());
    check(&replaced);
    assert_eq!(cached_turn_hint(&latest, range, 9), None);
    check(&latest);
    fs::remove_file(path).unwrap();
}

#[test]
fn a_large_catch_up_stays_out_of_the_index() {
    let mut index = embedded_search::Recent::default();
    let mut log = "first row\n".to_owned();
    let start = log.len();
    log.push_str(&"x".repeat(1 << 20));
    log.push_str("host_move\n");
    index.append_file(&log, start);
    assert!(index
        .places(&log, (start, log.len() - 1), "host_move")
        .is_none());
    let mut found = Vec::new();
    assert_eq!(index.hits(&log, start, "host_move", &mut found), log.len());
    assert_eq!(found, [(start, log.len() - 1)]);
}
