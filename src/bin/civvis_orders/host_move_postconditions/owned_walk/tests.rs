use super::super::super::*;
use super::super::ArrivalLog;
use civvis::mirror::{Seat, Snapshot, StateSnapshot, StateUnit};
use serde_json::{json, Value};

const ID: i64 = 1179651;

fn board(turn: u32, frame: u32, pos: (i32, i32)) -> StateSnapshot {
    StateSnapshot {
        turn,
        frame,
        seat: Seat {
            local_player: 3,
            players: 4,
            computer: true,
            ..Seat::default()
        },
        units: vec![StateUnit {
            id: ID,
            kind: "UNIT_TREBUCHET".into(),
            x: pos.0,
            y: pos.1,
            hp: 100.0,
            ..StateUnit::default()
        }],
        ..StateSnapshot::default()
    }
}

fn march() -> PendingOrders {
    PendingOrders {
        turn: 79,
        frame: 0,
        before: board(79, 0, (19, 9)),
        orders: [(20, 10), (19, 11)]
            .map(|pos| IssuedOrder {
                kind: "unit".into(),
                subject: Some(ID),
                verb: Some("MOVE_TO".into()),
                pos: Some(pos),
            })
            .to_vec(),
    }
}

fn steps() -> Vec<Value> {
    let step = |x, y, a, b| {
        json!({"ctx":"agent","kind":"host_move","run":"game","turn":79,
        "unit":ID,"unit_kind":"UNIT_TREBUCHET","from_x":x,"from_y":y,"x":a,"y":b,
        "locally_visible":false,"state_change":false})
    };
    vec![
        json!({"kind":"state","run":"game","ctx":"agent","turn":79,"frame":0}),
        step(19, 9, 20, 10),
        step(20, 10, 19, 11),
        json!({"kind":"state","run":"game","ctx":"agent","turn":79,"frame":1}),
    ]
}

fn first_leg(pending: &PendingOrders, next: &StateSnapshot, rows: &[Value]) -> Verdict {
    judge_walk(pending, next, &board(80, 0, (19, 11)), rows)[0].clone()
}

fn judge_walk(
    pending: &PendingOrders,
    next: &StateSnapshot,
    after: &StateSnapshot,
    rows: &[Value],
) -> Vec<Verdict> {
    let mut arrivals = ArrivalLog::default();
    let seat = json!({"ctx":"agent","run":"game"});
    arrivals.note_seat(&seat);
    for row in rows {
        let kind = row["kind"].as_str().unwrap();
        if kind == "seat" {
            arrivals.note_seat(&seat);
        } else {
            arrivals.note(row, kind, Some(&pending.before.seat));
        }
    }
    let answer = HostAnswer {
        after,
        tiles: &Snapshot::from_chunks(&[]),
        states: std::slice::from_ref(next),
        arrivals: &arrivals,
        evidence: &[],
    };
    judge_turn(std::slice::from_ref(pending), &answer)[0]
        .iter()
        .map(|row| row.verdict.clone())
        .collect()
}

#[test]
fn an_owned_trebuchet_took_both_steps_before_the_next_board() {
    // Turn 79. The human saw neither step. The next board was as far
    // from the first destination as the start, despite walking through it.
    let pending = march();
    let next = board(79, 1, (19, 11));
    let mut rows = steps();
    assert_eq!(first_leg(&pending, &next, &rows), Verdict::Verified);
    assert_eq!(
        first_leg(&pending, &next, &[]),
        Verdict::Failed("did_not_move".into())
    );
    rows[3]["turn"] = json!(80);
    rows[3]["frame"] = json!(0);
    assert_eq!(
        first_leg(&pending, &board(80, 0, (19, 11)), &rows),
        Verdict::Verified
    );
}

#[test]
fn no_credit_for_another_players_unit_or_an_incomplete_walk() {
    let next = board(79, 1, (19, 11));
    let missing = Verdict::Failed("did_not_move".into());
    for (key, value) in [
        ("from_x", json!(21)),
        ("unit", json!(5)),
        ("unit_kind", json!("UNIT_ARCHER")),
        ("turn", json!(78)),
        ("state_change", json!(true)),
        ("locally_visible", Value::Null),
        ("run", json!("other")),
        ("x", json!(18)),
    ] {
        let mut rows = steps();
        rows[2][key] = value;
        assert_eq!(first_leg(&march(), &next, &rows), missing, "{key}");
    }
    for event in [
        json!({"kind":"seat"}),
        json!({"kind":"order_refused","ctx":"agent","run":"game",
            "turn":79,"unit":ID,"verb":"MOVE_TO","x":20,"y":10}),
        steps()[2].clone(),
    ] {
        let mut rows = steps();
        rows.insert(2, event);
        assert_eq!(first_leg(&march(), &next, &rows), missing);
    }
    let mut rows = steps();
    rows.swap(1, 2);
    assert_eq!(first_leg(&march(), &next, &rows), missing);
    rows = steps();
    rows.remove(2);
    assert_eq!(first_leg(&march(), &next, &rows), missing);
    let mut changed = march();
    changed.orders[1].verb = Some("SWAP".into());
    assert_eq!(first_leg(&changed, &next, &steps()), missing);
    let mut other = next.clone();
    other.seat.local_player = 2;
    assert_eq!(first_leg(&march(), &other, &steps()), missing);
    assert_eq!(
        first_leg(&march(), &board(79, 1, (19, 12)), &steps()),
        missing
    );
    let mut person = march();
    person.before.seat.computer = false;
    assert_eq!(first_leg(&person, &next, &steps()), missing);
}

fn retreat(kind: &str) -> (PendingOrders, StateSnapshot, Vec<Value>) {
    // Turn 181. A Galley at (48,5) could reach the Missionary. The
    // controller changed its replan from (47,5) to (50,7).
    let mut pending = march();
    pending.turn = 181;
    pending.frame = 1;
    pending.before = board(181, 1, (49, 6));
    pending.before.units[0].kind = kind.into();
    pending.orders.truncate(1);
    pending.orders[0].pos = Some((47, 5));
    let mut next = board(182, 0, (50, 7));
    next.units[0].kind = kind.into();
    let step = |x, y, a, b| {
        json!({"ctx":"agent","kind":"host_move","run":"game","turn":181,
        "unit":ID,"unit_kind":kind,"from_x":x,"from_y":y,"x":a,"y":b,
        "locally_visible":false,"state_change":false})
    };
    let rows = vec![
        json!({"kind":"state","run":"game","ctx":"agent","turn":181,"frame":1}),
        json!({"kind":"spreader_escaped","run":"game","ctx":"agent","turn":181,
            "unit":ID,"from":[49,6],"want":[47,5],"sent":[50,7]}),
        step(49, 6, 50, 6),
        step(50, 6, 50, 7),
        json!({"kind":"state","run":"game","ctx":"agent","turn":182,"frame":0}),
    ];
    (pending, next, rows)
}

#[test]
fn a_capped_walk_at_the_seam_earns_only_the_leg_the_host_completed() {
    // Turn 96, the Missionary took two steps toward (0,15) on the
    // other side of the seam. The next board and the next turn both
    // saw the stopping place. Unwrapped distance alone increased.
    let mut frame = march();
    frame.turn = 96;
    frame.before = board(96, 0, (57, 13));
    frame.before.units[0].kind = "UNIT_MISSIONARY".into();
    frame.orders.truncate(1);
    frame.orders[0].pos = Some((0, 15));
    let mut next = board(96, 1, (59, 13));
    next.units[0].kind = "UNIT_MISSIONARY".into();
    let mut after = next.clone();
    after.turn = 97;
    after.frame = 0;
    let step = |x: i32| {
        json!({"ctx":"agent","kind":"host_move","run":"game","turn":96,
        "unit":ID,"unit_kind":"UNIT_MISSIONARY","from_x":x,"from_y":13,"x":x+1,"y":13,
        "locally_visible":false,"state_change":false})
    };
    let rows = vec![
        json!({"kind":"state","run":"game","ctx":"agent","turn":96,"frame":0}),
        json!({"kind":"move_capped","run":"game","ctx":"agent","turn":96,
            "unit":ID,"want":[0,15],"sent":[59,13],"turns":3}),
        step(57),
        step(58),
        json!({"kind":"state","run":"game","ctx":"agent","turn":96,"frame":1}),
    ];
    let judge = |events: &[Value]| judge_walk(&frame, &next, &after, events);
    assert_eq!(judge(&rows), [Verdict::Verified]);
    let failed = [Verdict::Failed("moved_away".into())];
    for i in 0..rows.len() {
        let mut missing = rows.clone();
        missing.remove(i);
        assert_eq!(judge(&missing), failed, "missing event {i}");
    }
    for (key, value) in [
        ("turns", json!(1)),
        ("want", json!([0, 14])),
        ("sent", json!([58, 13])),
        ("sent", json!([4294967355_u64, 13])),
        ("unit", json!(5)),
        ("run", json!("other")),
    ] {
        let mut broken = rows.clone();
        broken[1][key] = value;
        assert_eq!(judge(&broken), failed, "{key}");
    }
    let mut late = rows.clone();
    late.swap(1, 2);
    assert_eq!(judge(&late), failed);
    for extra in [
        rows[1].clone(),
        json!({"kind":"order_refused","ctx":"agent","run":"game","turn":96,"unit":ID}),
    ] {
        let mut interrupted = rows.clone();
        interrupted.insert(3, extra);
        assert_eq!(judge(&interrupted), failed);
    }
    let mut stopped = next.clone();
    stopped.units[0].x = 58;
    assert_eq!(judge_walk(&frame, &stopped, &after, &rows), failed);
}

#[test]
fn the_next_board_and_its_steps_confirm_the_spreaders_escape() {
    for kind in ["UNIT_MISSIONARY", "UNIT_APOSTLE"] {
        let (pending, next, rows) = retreat(kind);
        assert_eq!(
            judge_walk(&pending, &next, &next, &rows),
            [Verdict::Verified]
        );
        let mut stalled = pending.before.clone();
        stalled.turn = 182;
        stalled.frame = 0;
        assert_eq!(
            judge_walk(&pending, &stalled, &stalled, &rows),
            [Verdict::Failed("did_not_move".into())]
        );
    }
}

#[test]
fn a_retreat_needs_one_matching_redirect_and_an_unbroken_walk() {
    let (pending, next, rows) = retreat("UNIT_APOSTLE");
    let failed = [Verdict::Failed("moved_away".into())];
    for (key, value) in [
        ("from", json!([49, 7])),
        ("want", json!([48, 5])),
        ("sent", json!([50, 6])),
        ("sent", json!([4294967346_u64, 7])),
        ("unit", json!(1)),
        ("turn", json!(180)),
        ("run", json!("another")),
    ] {
        let mut broken = rows.clone();
        broken[1][key] = value;
        assert_eq!(judge_walk(&pending, &next, &next, &broken), failed, "{key}");
    }
    for i in 0..rows.len() {
        let mut missing = rows.clone();
        missing.remove(i);
        assert_eq!(judge_walk(&pending, &next, &next, &missing), failed, "{i}");
    }
    for event in [
        rows[1].clone(),
        rows[2].clone(),
        json!({"kind":"seat"}),
        json!({"kind":"order_refused","ctx":"agent","run":"game",
                    "turn":181,"unit":ID,"verb":"MOVE_TO","x":50,"y":7}),
    ] {
        let mut broken = rows.clone();
        broken.insert(2, event);
        assert_eq!(judge_walk(&pending, &next, &next, &broken), failed);
    }
    let (wrong, next, rows) = retreat("UNIT_KNIGHT");
    assert_eq!(judge_walk(&wrong, &next, &next, &rows), failed);
}

#[test]
fn an_escape_must_be_a_single_replan_for_the_same_seat() {
    let (mut pending, mut next, mut rows) = retreat("UNIT_MISSIONARY");
    let failed = Verdict::Failed("moved_away".into());
    next.seat.local_player = 2;
    assert_eq!(judge_walk(&pending, &next, &next, &rows)[0], failed);
    next.seat.local_player = 3;
    pending.orders.push(pending.orders[0].clone());
    assert!(!judge_walk(&pending, &next, &next, &rows).contains(&Verdict::Verified));
    pending.orders.pop();
    pending.before.frame = 0;
    pending.frame = 0;
    rows[0]["frame"] = json!(0);
    assert_eq!(judge_walk(&pending, &next, &next, &rows)[0], failed);
}

fn charge() -> (PendingOrders, StateSnapshot, StateSnapshot, Vec<Value>) {
    // Turn 62. A Knight crossed both ordered tiles, struck from the
    // second and advanced. It had died by the opening of turn 63.
    let knight = |turn, frame, y| {
        let mut state = board(turn, frame, (15, y));
        state.units[0].kind = "UNIT_KNIGHT".into();
        state
    };
    let pending = PendingOrders {
        turn: 62,
        frame: 1,
        before: knight(62, 1, 16),
        orders: [("MOVE_TO", 15), ("MOVE_TO", 14), ("ATTACK", 13)]
            .map(|(verb, y)| IssuedOrder {
                kind: "unit".into(),
                subject: Some(ID),
                verb: Some(verb.into()),
                pos: Some((15, y)),
            })
            .to_vec(),
    };
    let mut after = knight(63, 0, 13);
    after.units.clear();
    let step = |y: i32| {
        json!({"kind":"host_move","turn":62,"ctx":"agent","run":"game",
        "from_x":15,"from_y":y+1,"x":15,"y":y,"unit_kind":"UNIT_KNIGHT","unit":ID,
        "locally_visible":false,"state_change":false})
    };
    let rows = vec![
        json!({"kind":"state","turn":62,"frame":1,"ctx":"agent","run":"game"}),
        step(15),
        step(14),
        json!({"kind":"strike","turn":62,"ctx":"agent","run":"game","verb":"ATTACK",
            "unit":ID,"unit_kind":"UNIT_KNIGHT","unit_x":15,"unit_y":14,"x":15,"y":13}),
        step(13),
        json!({"kind":"state","turn":62,"frame":2,"ctx":"agent","run":"game"}),
    ];
    (pending, knight(62, 2, 13), after, rows)
}

#[test]
fn an_advance_after_a_melee_strike_preserves_the_actual_approach_only() {
    let (mut orders, mut next, after, mut rows) = charge();
    let failed = Verdict::Failed("unit_gone".into());
    let no_steps = judge_walk(&orders, &next, &after, &[]);
    assert_eq!(&no_steps[..2], &[failed.clone(), failed]);
    let check = |orders: &PendingOrders, next: &StateSnapshot, rows: &[Value]| {
        let seen = judge_walk(orders, next, &after, rows);
        assert!(
            seen[..seen.len() - 1]
                .iter()
                .all(|v| *v == Verdict::Verified),
            "{seen:?}"
        );
        assert_eq!(seen.last(), no_steps.last(), "only grade the approach");
    };
    check(&orders, &next, &rows);
    // One ordered step, then the advance.
    orders.before.units[0].y = 15;
    orders.orders.remove(0);
    rows.remove(1);
    check(&orders, &next, &rows);
    // The next frame can also precede the advance.
    let (orders, _, _, mut rows) = charge();
    rows.remove(4);
    next.units[0].y = 14;
    check(&orders, &next, &rows);
}

#[test]
fn the_same_knight_must_reach_the_observed_origin_of_the_exact_melee_order() {
    let (mut orders, next, after, rows) = charge();
    let miss = |orders: &PendingOrders, rows: &[Value]| {
        assert_eq!(
            judge_walk(orders, &next, &after, rows)[0],
            Verdict::Failed("unit_gone".into())
        );
    };
    for (k, v) in [
        ("unit", json!(5)),
        ("unit_kind", json!("UNIT_HEAVY_CHARIOT")),
        ("run", json!("other")),
        ("unit_y", json!(15)),
        ("x", json!(14)),
        ("verb", json!("RANGE_ATTACK")),
        ("turn", json!(61)),
    ] {
        let mut wrong = rows.clone();
        wrong[3][k] = v;
        miss(&orders, &wrong);
    }
    for i in 1..=4 {
        let mut missing = rows.clone();
        missing.remove(i);
        miss(&orders, &missing);
        let mut twice = rows.clone();
        twice.insert(i, rows[i].clone());
        miss(&orders, &twice);
    }
    for i in 1..=3 {
        let mut reversed = rows.clone();
        reversed.swap(i, i + 1);
        miss(&orders, &reversed);
    }
    for stop in [
        json!({"kind":"seat"}),
        json!({"kind":"order_refused","turn":62,"run":"game","ctx":"agent","unit":ID,
            "x":15,"y":15,"verb":"MOVE_TO"}),
    ] {
        let mut refused = rows.clone();
        refused.insert(2, stop);
        miss(&orders, &refused);
    }
    let mut later = rows.clone();
    later[5]["turn"] = json!(63);
    later[5]["frame"] = json!(0);
    let mut next_turn = next.clone();
    next_turn.turn = 63;
    next_turn.frame = 0;
    assert_eq!(
        judge_walk(&orders, &next_turn, &after, &later)[0],
        Verdict::Failed("unit_gone".into())
    );
    orders.orders.push(orders.orders[0].clone());
    miss(&orders, &rows);
}
