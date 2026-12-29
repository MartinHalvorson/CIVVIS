//! The defending engine hears a confirmed war on its own turn, before its board.

use super::DeclarationLedger;
use civvis::mirror::StateSnapshot;
use std::io::Write;

#[test]
fn only_the_defender_hears_a_complete_notice_on_or_after_its_turn() {
    let path = std::env::temp_dir().join(format!("solo-war-{}.jsonl", std::process::id()));
    let mut log = std::fs::File::create(&path).unwrap();
    let mut ledger = DeclarationLedger::default();
    let mut board = StateSnapshot::default();
    board.seat.players = 6;
    board.seat.local_player = 2;
    board.turn = 51;
    // The two declarers can be on opposite sides of the defender in turn
    // order. Both notices come before the very first board the reader sees.
    let notice = |from| {
        format!(
            r#"{{"ctx":"agent","from_player":{from},"kind":"solo_declaration","statement":"DECLARE_SURPRISE_WAR","to_player":2,"turn":52}}"#
        )
    };
    writeln!(log, "{}", notice(1)).unwrap();
    write!(log, "{}", notice(5)).unwrap();
    ledger.refresh(&path);
    assert!(ledger.heard(&board, 6).is_empty());
    board.turn = 52;
    assert_eq!(ledger.heard(&board, 6), vec![(2, 52)]);
    writeln!(log).unwrap();
    ledger.refresh(&path);
    ledger.refresh(&path);
    assert_eq!(ledger.heard(&board, 6), vec![(2, 52), (5, 52)]);
    board.seat.local_player = 1;
    assert!(ledger.heard(&board, 6).is_empty());
    drop(log);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn an_order_a_menu_or_an_undated_report_never_opens_the_window() {
    let ledger = DeclarationLedger::default();
    let notice = r#"{"kind":"solo_declaration","from_player":3,"to_player":1,"statement":"DECLARE_SURPRISE_WAR","turn":84}"#;
    assert_eq!(
        ledger.surprise_declaration(notice.as_bytes()),
        Some((3, 1, 84))
    );
    for other in [
        notice.replace("SURPRISE", "FORMAL"),
        notice.replace("solo_declaration", "war"),
        notice.replace("solo_declaration", "order_verified"),
        notice.replace("solo_declaration", "state"),
        notice.replace(",\"turn\":84", ""),
        notice.replace("84", "-1"),
        notice.replace("84", "4294967296"),
    ] {
        assert_eq!(ledger.surprise_declaration(other.as_bytes()), None);
    }
}

#[test]
fn only_a_leader_screen_counts_from_the_last_state() {
    let mut ledger = DeclarationLedger::default();
    for line in [
        br#"{"kind":"state","turn":65,"unit_maintenance_discount":0}"#.as_slice(),
        br#"{"kind": "state", "turn": 65, "unit_maintenance_discount": 0}"#,
    ] {
        ledger.last_state_turn = DeclarationLedger::state_turn(line).unwrap();
        assert_eq!(ledger.last_state_turn, 65);
    }
    let choice = br#"{"kind":"diplomacy_choice","statement":"DECLARE_SURPRISE_WAR","from_player":2,"to_player":0}"#;
    assert_eq!(ledger.surprise_declaration(choice), Some((2, 0, 66)));
    let report = br#"{"kind":"solo_declaration","statement":"DECLARE_SURPRISE_WAR","turn":67,"from_player":2,"to_player":0}"#;
    assert_eq!(ledger.surprise_declaration(report), Some((2, 0, 67)));
}

#[test]
fn the_journal_index_dates_the_same_wars_as_the_stream() {
    let file = std::env::temp_dir().join(format!("solo-war-index-{}.jsonl", std::process::id()));
    let mut log = std::fs::File::create(&file).unwrap();
    let mut indexed = DeclarationLedger::default();
    let mut stream = DeclarationLedger::default();
    let check = |indexed: &mut DeclarationLedger, stream: &mut DeclarationLedger| {
        stream.refresh(&file);
        assert!(indexed.indexed(&file));
        assert_eq!(indexed.offset, stream.offset);
        assert_eq!(indexed.last_state_turn, stream.last_state_turn);
        assert_eq!(indexed.declarations, stream.declarations);
    };
    let choice = r#"{"kind":"diplomacy_choice","statement":"DECLARE_SURPRISE_WAR","from_player":2,"to_player":0}"#;
    let board = format!(
        r#"{{"kind":"state","menu":["DECLARE_SURPRISE_WAR"],"payload":"{}","turn":85,"unit_maintenance_discount":0}}"#,
        "x".repeat(160_000)
    );
    // A cold read sees the partial line and delegates to the stream.
    write!(log, "{board}\r\n{choice}").unwrap();
    assert!(!indexed.indexed(&file));
    assert_eq!(indexed.offset, 0);
    indexed.refresh(&file);
    assert_eq!(indexed.offset, board.len() as u64 + 2);
    assert!(indexed.declarations.is_empty());
    write!(log, "\r\n").unwrap();
    check(&mut indexed, &mut stream);
    assert_eq!(indexed.declarations, [(2, 0, 86)]);

    writeln!(log, "unrelated").unwrap();
    writeln!(log, "{}", choice.replace("diplomacy_choice", "order")).unwrap();
    writeln!(log, "{}", board.replace(":85,", ":90,")).unwrap();
    writeln!(log, "{choice}").unwrap();
    write!(
        log,
        r#"{{"kind":"solo_declaration","statement":"DECLARE_SURPRISE_WAR","turn":92,"from_player":5,"to_player":0}}"#
    )
    .unwrap();
    // On append, the mirror exposes only the complete prefix.
    check(&mut indexed, &mut stream);
    assert_eq!(indexed.declarations, [(2, 0, 86), (2, 0, 91)]);
    writeln!(log).unwrap();
    check(&mut indexed, &mut stream);
    check(&mut indexed, &mut stream);
    assert_eq!(indexed.declarations, [(2, 0, 86), (2, 0, 91), (5, 0, 92)]);
    drop(log);
    std::fs::remove_file(file).unwrap();
}
