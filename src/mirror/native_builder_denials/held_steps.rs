//! A capture-risk veto applies to one Builder's proposed walk this turn.

use super::*;

#[derive(Deserialize)]
struct Hold<'a> {
    kind: &'a str,
    ctx: &'a str,
    turn: u32,
    frame: u32,
    issued_frame: u32,
    issued_want: [i32; 2],
    unit: i64,
    unit_kind: &'a str,
    at: [i32; 2],
    x: i32,
    y: i32,
    moves: f64,
    verb: &'a str,
    why: &'a str,
}

pub(in crate::mirror) fn before(
    raw: &str,
    board_start: usize,
    state: &StateSnapshot,
) -> BTreeSet<(i64, Pos)> {
    let mut holds = BTreeSet::new();
    if state.frame == 0 {
        return holds;
    }
    const REASON: &str = "builder_barbarian_capture_hold";
    let hits = line_ranges_containing_rc(raw, REASON);
    for &(start, end) in hits.iter().rev() {
        if end > board_start {
            continue;
        }
        let line = &raw[start..end];
        if !turn_may_be_any(line, &[state.turn]) {
            continue;
        }
        let Ok(e) = serde_json::from_str::<Hold<'_>>(line) else {
            continue;
        };
        if e.kind == "order_refused"
            && e.ctx == "agent"
            && e.why == REASON
            && e.verb == "MOVE_TO"
            && e.unit_kind == "UNIT_BUILDER"
            && e.turn == state.turn
            && e.frame < state.frame
            && e.issued_frame == e.frame
            && e.issued_want == [e.x, e.y]
            && e.at != e.issued_want
            && e.moves > 0.0
            && state.units.iter().any(|u| {
                u.id == e.unit
                    && u.kind == "UNIT_BUILDER"
                    && [u.x, u.y] == e.at
                    && u.moves == e.moves
                    && u.build_charges.is_some_and(|charges| charges > 0)
            })
        {
            holds.insert((e.unit, (e.x, e.y)));
        }
    }
    holds
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOLD: &str = r#"{"kind":"order_refused","ctx":"agent","turn":92,"frame":0,"issued_frame":0,"issued_want":[69,33],"unit":3801092,"unit_kind":"UNIT_BUILDER","at":[69,32],"x":69,"y":33,"moves":2,"verb":"MOVE_TO","why":"builder_barbarian_capture_hold"}"#;
    const BOARD: &str = r#"{"kind":"state","turn":92,"frame":1,"units":[{"id":3801092,"kind":"UNIT_BUILDER","x":69,"y":32,"moves":2,"build_charges":5}]}"#;

    #[cfg(any())]
    fn a_later_board_of_the_same_turn_sees_the_held_walk_once() {
        let path =
            std::env::temp_dir().join(format!("civvis-held-walk-{}.jsonl", std::process::id()));
        let future = HOLD.replace("33", "34");
        let next = BOARD.replace("\"turn\":92", "\"turn\":93");
        std::fs::write(
            &path,
            format!("{HOLD}\n{HOLD}\n{BOARD}\n{future}\n{next}\n"),
        )
        .unwrap();
        let now = crate::mirror::state_from_events(&path, Some(92)).unwrap();
        let after = crate::mirror::state_from_events(&path, None).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(
            now.held_builder_steps,
            BTreeSet::from([(3801092, (69, 33))])
        );
        assert!(after.held_builder_steps.is_empty());
    }

    #[cfg(any())]
    fn a_changed_builder_or_mismatched_receipt_cannot_redirect_a_walk() {
        let board: StateSnapshot = serde_json::from_str(BOARD).unwrap();
        for invalid in [
            HOLD.replace("MOVE_TO", "IMPROVE"),
            HOLD.replace("agent", "log"),
            HOLD.replace("3801092", "3801093"),
            HOLD.replace("[69,32]", "[69,31]"),
            HOLD.replace("[69,33]", "[68,33]"),
            HOLD.replace("\"moves\":2", "\"moves\":1"),
            HOLD.replace("\"issued_frame\":0", "\"issued_frame\":1"),
            HOLD.replace("UNIT_BUILDER", "UNIT_SETTLER"),
            HOLD.replace("builder_barbarian_capture_hold", "move_no_path"),
        ] {
            let raw = format!("{invalid}\n");
            assert!(before(&raw, raw.len(), &board).is_empty(), "{invalid}");
        }
    }
}
