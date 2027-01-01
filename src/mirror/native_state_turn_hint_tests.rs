use super::*;

fn path(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "civvis-turn-hints-{tag}-{}.jsonl",
        std::process::id()
    ))
}

fn check(raw: &str) {
    for range in line_ranges_containing(raw, "") {
        for turn in [
            None,
            Some(0),
            Some(3),
            Some(4),
            Some(5),
            Some(7),
            Some(8),
            Some(9),
            Some(70),
            Some(u32::MAX),
        ] {
            assert_eq!(
                state_line_can_match_turn_in_log(raw, range, turn),
                state_line_can_match_turn(&raw[range.0..range.1], turn),
                "range {range:?}, turn {turn:?}, line {:?}",
                &raw[range.0..range.1]
            );
        }
    }
}

#[test]
fn old_congress_results_do_not_send_every_later_board_to_the_decoder() {
    let file = path("congress");
    let mut text = String::from("{\"kind\":\"state\",\"turn\":37,\"gold\":6}\n");
    for turn in 38..90 {
        text.push_str(&format!(
            "{{\"congress_dvp\":{{\"turn\":37}},\"kind\":\"state\",\"turn\":{turn}}}\n"
        ));
    }
    std::fs::write(&file, text).unwrap();
    let raw = read_events(&file).unwrap();
    let rows = line_ranges_containing_rc(&raw, "\"state\"");
    assert_eq!(rows.len(), 53);
    let candidates: Vec<_> = state_candidates(&raw, &rows, 37).collect();
    // Try the newest board directly. Only the real turn 37 gets past
    // the header checks on the remaining records.
    assert_eq!(candidates, [rows[52], rows[0]]);
    assert_eq!(requested_state(&raw, 37).unwrap().1.gold, 6);
    assert_eq!(requested_state(&raw, 89).unwrap().0, rows[52]);
    std::fs::remove_file(file).unwrap();
}

#[test]
fn ordinary_rows_keep_the_turn_inline_and_long_rows_keep_every_candidate() {
    use super::turn_hints::Hints;
    let single = Hints::read(r#"{"turn":8}"#, None);
    assert!(matches!(single, Hints::One(_)));
    assert!(!single.allows(|hint| hint.matches(&[7])));
    let many = Hints::read(r#"{"turn":4,"other":{"turn":8},"turn":17}"#, None);
    for turn in [4, 8, 17] {
        assert!(many.allows(|hint| hint.matches(&[turn])));
    }
    assert!(!many.allows(|hint| hint.matches(&[2])));
    assert!(Hints::read("{}", None).allows(|_| false));
}

#[test]
fn exact_requests_and_improvement_lookback_keep_their_own_number_rules() {
    // The two readers share the search, but compare the numbers differently.
    // Each row gives the exact match for 7, retention since 5 and upper bound.
    let cases = [
        (r#"{"turn":7}"#, true, true, (Some(7), false)),
        (r#"{"turn":007}"#, false, true, (Some(7), false)),
        (r#"{"turn":0}"#, false, false, (Some(0), false)),
        (r#"{"turn":4,"turn":7}"#, true, true, (Some(7), false)),
        (
            r#"{"turn":4,"nested":{"turn":12}}"#,
            false,
            true,
            (Some(12), false),
        ),
        (
            r#"{"turn":4,"nested":{"turn":7.0}}"#,
            false,
            false,
            (Some(4), false),
        ),
        (r#"{"turn":7e1}"#, true, true, (None, false)),
        (r#"{"turn":"7"}"#, true, true, (None, false)),
        (r#"{"tu\u0072n":3}"#, true, true, (None, false)),
        (
            r#"{"turn":4294967295}"#,
            false,
            true,
            (Some(u32::MAX), false),
        ),
        (r#"{"turn":4294967299}"#, false, false, (None, true)),
        (r#"{"turn":4294967303}"#, false, true, (None, true)),
        (
            r#"{"turn":18446744073709551616}"#,
            false,
            true,
            (None, true),
        ),
    ];
    let file = path("numbers");
    let text: String = cases.iter().map(|row| format!("{}\r\n", row.0)).collect();
    std::fs::write(&file, text).unwrap();
    let raw = read_events(&file).unwrap();
    let rows = line_ranges_containing(&raw, "");
    assert_eq!(rows.len(), cases.len());
    for (range, (line, exact, recent, bound)) in rows.into_iter().zip(cases) {
        assert_eq!(turn_may_be_any(line, &[7]), exact, "{line}");
        assert_eq!(turn_upper_bound(line), bound, "{line}");
        let mut requested = vec![range];
        retain_possible_turns(&raw, &mut requested, &[7]);
        assert_eq!(!requested.is_empty(), exact, "{line}");
        let mut later = vec![range];
        drop_rows_before(&raw, &mut later, 5);
        assert_eq!(!later.is_empty(), recent, "{line}");
    }
    std::fs::remove_file(file).unwrap();
}

#[test]
fn turn_hints_preserve_ambiguous_nested_duplicate_and_numeric_headers() {
    let file = path("headers");
    let lines = [
        r#"{"kind":"state","turn":7}"#,
        "{\"kind\":\"state\",\"turn\" \t:\r 7,\"label\":\"α\"}",
        r#"{"kind":"state","turn":3,"nested":{"turn":7}}"#,
        r#"{"kind":"state","turn":3,"turn":7}"#,
        r#"{"kind":"state","tu\u0072n":7}"#,
        r#"{"kind":"state","tu\u0072n":8,"nested":{"turn":7}}"#,
        r#"{"kind":"state","turn":null}"#,
        r#"{"kind":"state","turn":"7"}"#,
        r#"{"kind":"state","turn":-7}"#,
        r#"{"kind":"state","turn":7.0}"#,
        r#"{"kind":"state","turn":7e0}"#,
        r#"{"kind":"state","turn":007}"#,
        r#"{"kind":"state","turn":18446744073709551616}"#,
        r#"{"kind":"state","turn":4294967295}"#,
        r#"{"kind":"state"}"#,
        "malformed α \"turn\":7",
    ];
    std::fs::write(&file, lines.join("\r\n")).unwrap();
    let raw = read_events(&file).unwrap();
    check(&raw);
    check(&raw);
    std::fs::remove_file(file).unwrap();
}

#[test]
fn turn_hints_follow_growth_rewrites_path_switches_and_old_buffers() {
    let a = path("growth-a");
    let b = path("growth-b");
    let first = "{\"kind\":\"state\",\"turn\":3}\n";
    std::fs::write(&a, first).unwrap();
    let old = read_events(&a).unwrap();
    check(&old);
    let grown = format!("{first}{{\"kind\":\"state\",\"turn\":4}}\n");
    std::fs::write(&a, &grown).unwrap();
    let appended = read_events(&a).unwrap();
    check(&appended);
    check(&old);
    let rewritten = grown.replace("\"turn\":4", "\"turn\":5");
    assert_eq!(rewritten.len(), grown.len());
    std::fs::write(&a, rewritten).unwrap();
    let replaced = read_events(&a).unwrap();
    check(&replaced);
    check(&appended);
    std::fs::write(&b, "{\"kind\":\"state\",\"turn\":9}\n").unwrap();
    let other = read_events(&b).unwrap();
    check(&other);
    check(&replaced);
    std::fs::write(&a, "{\"kind\":\"state\",\"turn\":7}\n").unwrap();
    check(&read_events(&a).unwrap());
    std::fs::remove_file(a).unwrap();
    std::fs::remove_file(b).unwrap();
}

#[test]
fn turn_hints_keep_confirmed_deaths_at_the_selected_state() {
    let file = path("deaths");
    let text = concat!(
        "{\"kind\":\"state\",\"turn\":3,\"frame\":0,\"gold\":5}\n",
        "{\"kind\":\"combat\",\"turn\":4,\"attacker_killed\":true,",
        "\"attacker\":{\"type\":\"unit\",\"player\":0,\"id\":17},",
        "\"defender\":{\"player\":1}}\n",
        "{\"kind\":\"state\",\"turn\":4,\"frame\":2,\"gold\":9}\n",
        "{\"kind\":\"state\",\"turn\":4,\"frame\":1,\"gold\":10}\n"
    );
    std::fs::write(&file, text).unwrap();
    let later = state_from_events(&file, Some(4)).unwrap();
    assert_eq!((later.turn, later.frame, later.gold), (4, 1, 10));
    assert_eq!(later.confirmed_unit_deaths.len(), 1);
    assert_eq!(later.confirmed_unit_deaths[0].unit, 17);
    assert_eq!(later.confirmed_unit_deaths[0].opponent, Some(1));
    let earlier = state_from_events(&file, Some(3)).unwrap();
    assert!(earlier.confirmed_unit_deaths.is_empty());
    let raw = read_events(&file).unwrap();
    assert_eq!(latest_state_range(&raw, Some(4)).unwrap().1, (4, 1));
    assert_eq!(state_from_events(&file, None).unwrap().frame, 1);
    std::fs::remove_file(file).unwrap();
}

#[test]
fn state_and_snapshot_selection_keep_duplicate_key_and_lookback_rules() {
    let file = path("selection");
    let text = concat!(
        "{\"kind\":\"state\",\"turn\":2,\"frame\":0}\n",
        "{\"kind\":\"state\",\"turn\":3,\"frame\":0,\"nested\":{\"turn\":7}}\n",
        "{\"kind\":\"state\",\"turn\":4,\"turn\":5,\"frame\":2}\n",
        "{\"kind\":\"state\",\"turn\":null,\"frame\":7}\n"
    );
    std::fs::write(&file, text).unwrap();
    for (turn, expected) in [
        (None, Some((5, 2))),
        (Some(2), Some((2, 0))),
        (Some(3), Some((3, 0))),
        (Some(4), None),
        (Some(5), Some((5, 2))),
        (Some(7), None),
    ] {
        let state = state_from_events(&file, turn).map(|s| (s.turn, s.frame));
        let raw = read_events(&file).unwrap();
        assert_eq!(state, expected);
        assert_eq!(
            latest_state_range(&raw, turn).map(|(_, stamp)| stamp),
            expected
        );
        check(&raw);
    }
    // An arbitrary raw string must not borrow hints from the current file.
    check("{\"kind\":\"state\",\"turn\":8}\r\n{\"turn\":7}");
    std::fs::remove_file(file).unwrap();
}
