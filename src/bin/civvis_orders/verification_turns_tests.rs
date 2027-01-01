use super::*;

#[test]
fn the_requested_frames_keep_the_seat_in_force_at_each_line() {
    let file = std::env::temp_dir().join(format!(
        "civvis-verification-turns-{}.jsonl",
        std::process::id()
    ));
    let first = concat!(
        "{\"kind\": \"seat\", \"local_player\": 2, \"players\": 6, \"turn\": 1}\n",
        "{\"kind\":\"state\",\"turn\":40}\n",
        "{\"kind\":\"state\",\"turn\":4,\"frame\":1}\n",
        "{\"kind\":\"combat\",\"turn\":4,\"reason\":\"state\"}\n",
        "{\"kind\":\"combat\",\"turn\":9,\"seat\":2}\n",
    );
    std::fs::write(&file, first).unwrap();
    let (events, states, _) = ledger_evidence_and_states(&file, &[4], ReceiptNeeds::default());
    assert_eq!(events.len(), 1);
    assert_eq!(states.len(), 1);
    assert_eq!(states[0].seat.local_player, 2);
    mirror::state_from_events(&file, Some(4)).unwrap();
    let second = concat!(
        "{\"kind\":\"seat\",\"local_player\":0,\"players\":6}\n",
        "{\"kind\":\"state\",\"turn\":4,\"frame\":2}\n",
        "{\"kind\":\"state\",\"turn\":5}\n",
        "{\"kind\":\"combat\",\"turn\":5}\n",
        "{\"kind\":\"state\",\"turn\":6,\"prior\":{\"turn\":4}}\n",
        "{\"kind\":\"seat\",\"local_player\":3,\"players\":6,\"civ\":\"FRANCE\"}\n",
    );
    std::fs::write(&file, format!("{first}{second}")).unwrap();
    // Planning uses the newest seat. Verification must still use the seat
    // at each export, including the board decoded before this append.
    for turn in [4, 5] {
        let board = mirror::state_from_events(&file, Some(turn)).unwrap();
        assert_eq!(board.seat.local_player, 3);
    }
    let (events, states, _) =
        ledger_evidence_and_states(&file, &[4, 5, 4, 5], ReceiptNeeds::default());
    std::fs::remove_file(&file).unwrap();
    let order: Vec<_> = states
        .iter()
        .map(|s| (s.turn, s.frame, s.seat.local_player))
        .collect();
    assert_eq!(order, [(4, 1, 2), (4, 2, 0), (5, 0, 0)]);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["turn"], 4);
    assert_eq!(events[1]["turn"], 5);
}
