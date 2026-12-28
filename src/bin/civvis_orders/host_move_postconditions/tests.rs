use super::super::*;
use super::ArrivalLog;
use civvis::mirror::{Seat, Snapshot, StateSnapshot, StateUnit};
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn state(turn: u32, frame: u32, pos: (i32, i32)) -> StateSnapshot {
    StateSnapshot {
        turn,
        frame,
        seat: Seat {
            local_player: 0,
            players: 4,
            civ: "CIVILIZATION_GRAN_COLOMBIA".into(),
            leader: "LEADER_SIMON_BOLIVAR".into(),
            ..Seat::default()
        },
        units: vec![StateUnit {
            id: 131073,
            kind: "UNIT_WARRIOR".into(),
            x: pos.0,
            y: pos.1,
            hp: 100.0,
            ..StateUnit::default()
        }],
        ..StateSnapshot::default()
    }
}

fn fixture(start: (i32, i32), want: (i32, i32)) -> PendingOrders {
    PendingOrders {
        turn: 2,
        frame: 0,
        before: state(2, 0, start),
        orders: vec![IssuedOrder {
            kind: "unit".into(),
            subject: Some(131073),
            verb: Some("MOVE_TO".into()),
            pos: Some(want),
        }],
    }
}

fn checks(
    pending: &PendingOrders,
    after: &StateSnapshot,
    states: &[StateSnapshot],
) -> Vec<OrderCheck> {
    judge_alone(
        pending,
        after,
        &Snapshot::from_chunks(&[]),
        &[],
        &pending.orders,
        states,
        LaterFrames {
            moved: BTreeSet::from([131073]),
            ..Default::default()
        },
    )
}

#[test]
fn native_g66_completed_move_survives_later_replan() {
    // Actual t2/f0 -> t2/f1 -> t3/f0 positions from
    // civvis-20261004T164910Z; its native verdict was superseded_by_move.
    let pending = fixture((15, 7), (16, 6));
    assert_eq!(
        checks(&pending, &state(3, 0, (16, 7)), &[state(2, 1, (16, 6))])[0].verdict,
        Verdict::Verified
    );
}

#[test]
fn native_g73_completed_move_survives_later_replan() {
    // Independent native civvis-20261004T190740Z has the same failure.
    let pending = fixture((40, 24), (40, 23));
    assert_eq!(
        checks(&pending, &state(3, 0, (41, 23)), &[state(2, 1, (40, 23))])[0].verdict,
        Verdict::Verified
    );
}

#[test]
fn completed_move_survives_later_movement_away() {
    let pending = fixture((15, 7), (16, 6));
    assert_eq!(
        checks(&pending, &state(3, 0, (10, 10)), &[state(2, 1, (16, 6))])[0].verdict,
        Verdict::Verified
    );
}

#[test]
fn completed_move_is_not_erased_by_later_unit_loss() {
    let pending = fixture((15, 7), (16, 6));
    let mut after = state(3, 0, (16, 6));
    after.units.clear();
    assert_eq!(
        checks(&pending, &after, &[state(2, 1, (16, 6))])[0].verdict,
        Verdict::Verified
    );
}

#[test]
fn completed_move_clears_refusal_memory() {
    let pending = fixture((15, 7), (16, 6));
    let mut refusals = HostOrderRefusals::default();
    let failed = OrderCheck {
        order: pending.orders[0].clone(),
        verdict: Verdict::Failed("superseded_by_move".into()),
    };
    for turn in 0..ORDER_REFUSAL_STRIKES {
        refusals.observe(std::slice::from_ref(&failed), turn);
    }
    assert!(refusals.seen[&order_identity(&failed.order)]
        .until
        .is_some());
    refusals.observe(
        &checks(&pending, &state(3, 0, (16, 7)), &[state(2, 1, (16, 6))]),
        2,
    );
    assert!(!refusals.seen.contains_key(&order_identity(&failed.order)));
}

#[test]
fn live_settlement_reads_native_seat_and_intermediate_endpoint() {
    use std::io::Write;
    let initial = fixture((40, 24), (40, 23));
    let identity = order_identity(&initial.orders[0]);
    let mut refusals = HostOrderRefusals::default();
    let failed = OrderCheck {
        order: initial.orders[0].clone(),
        verdict: Verdict::Failed("superseded_by_move".into()),
    };
    for turn in 0..ORDER_REFUSAL_STRIKES {
        refusals.observe(std::slice::from_ref(&failed), turn);
    }
    let mut replan = fixture((40, 23), (41, 23));
    replan.frame = 1;
    replan.before.frame = 1;
    let mut pending = vec![initial, replan];
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "civvis-intermediate-move-{}-{stamp}.jsonl",
        std::process::id()
    ));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    // Native identity is a separate event without a requested turn; native
    // state rows do NOT carry `seat`. Match the actual relay's spaced JSON.
    writeln!(file, "{{\"kind\": \"seat\", \"local_player\": 0, \"players\": 4, \"civ\": \"CIVILIZATION_GRAN_COLOMBIA\", \"leader\": \"LEADER_SIMON_BOLIVAR\"}}").unwrap();
    writeln!(file, "{{\"kind\": \"state\", \"turn\": 2, \"frame\": 1, \"units\": [{{\"id\": 131073, \"kind\": \"UNIT_WARRIOR\", \"x\": 40, \"y\": 23, \"hp\": 100}}]}}").unwrap();
    drop(file);
    let rows = settle_pending_orders(
        &mut pending,
        &path,
        &state(3, 0, (41, 23)),
        &Snapshot::from_chunks(&[]),
        &mut refusals,
    );
    std::fs::remove_file(&path).unwrap();
    assert!(pending.is_empty());
    assert_eq!(
        rows.iter().filter(|r| r.kind == "order_verified").count(),
        2
    );
    assert!(!refusals.seen.contains_key(&identity));
}

#[test]
fn only_strictly_later_frames_of_the_same_turn_can_prove_completion() {
    let pending = fixture((15, 7), (16, 6));
    for (turn, frame) in [(2, 0), (1, 3), (3, 1)] {
        assert_eq!(
            checks(
                &pending,
                &state(3, 0, (16, 7)),
                &[state(turn, frame, (16, 6))]
            )[0]
            .verdict,
            Verdict::Failed("superseded_by_move".into())
        );
    }
    let mut pending = pending;
    pending.frame = 2;
    assert_eq!(
        checks(&pending, &state(3, 0, (16, 7)), &[state(2, 1, (16, 6))])[0].verdict,
        Verdict::Failed("superseded_by_move".into())
    );
}

#[test]
fn another_unit_or_foreign_unit_cannot_prove_completion() {
    let pending = fixture((15, 7), (16, 6));
    let mut other = state(2, 1, (16, 6));
    other.units[0].id += 1;
    let mut foreign = state(2, 1, (16, 6));
    foreign.hostiles = foreign.units.clone();
    foreign.units.clear();
    for later in [other, foreign] {
        assert_eq!(
            checks(&pending, &state(3, 0, (16, 7)), &[later])[0].verdict,
            Verdict::Failed("superseded_by_move".into())
        );
    }
}

#[test]
fn another_native_seat_cannot_prove_completion() {
    let pending = fixture((15, 7), (16, 6));
    for field in 0..4 {
        let mut other = state(2, 1, (16, 6));
        match field {
            0 => other.seat.local_player = 1,
            1 => other.seat.players = 5,
            2 => other.seat.civ = "CIVILIZATION_NUBIA".into(),
            _ => other.seat.leader = "LEADER_AMANITORE".into(),
        }
        assert_eq!(
            checks(&pending, &state(3, 0, (16, 7)), &[other])[0].verdict,
            Verdict::Failed("superseded_by_move".into())
        );
    }
}

fn ledger_seat() -> Value {
    json!({"kind":"seat", "ctx":"agent", "run":"test", "local_player":0, "players":4,
        "civ":"CIVILIZATION_GRAN_COLOMBIA", "leader":"LEADER_SIMON_BOLIVAR"})
}

fn wake(frame: u32) -> Value {
    json!({"kind":"orders_peek_wake", "ctx":"agent", "run":"test", "turn":2, "frame":frame})
}

fn callback() -> Value {
    json!({"kind":"host_move", "ctx":"agent", "run":"test", "turn":2, "unit":131073,
        "unit_kind":"UNIT_WARRIOR", "from_x":15, "from_y":7, "x":16, "y":6,
        "locally_visible":true, "state_change":false})
}

fn arrival_log(rows: &[Value]) -> ArrivalLog {
    let mut log = ArrivalLog::default();
    let mut seat = None;
    for row in rows {
        let kind = row["kind"].as_str().unwrap();
        if kind == "seat" {
            log.note_seat(row);
            seat = serde_json::from_value(row.clone()).ok();
        } else {
            log.note(row, kind, seat.as_ref());
        }
    }
    log
}

fn callback_reaches(rows: &[Value]) -> bool {
    let pending = fixture((15, 7), (16, 6));
    arrival_log(rows).reached(&pending, &pending.orders[0], &pending.orders)
}

#[test]
fn normal_solo_poll_dates_a_walk_before_a_melee_advance() {
    // Turn 184: the Cuirassier walked one tile and took the next by melee.
    // The replan already saw the advance, not the first move's destination.
    let mut sent = fixture((8, 27), (8, 28));
    sent.before.seat.computer = true;
    sent.before.units[0].kind = "UNIT_CUIRASSIER".into();
    sent.orders.push(IssuedOrder {
        kind: "unit".into(),
        subject: Some(131073),
        verb: Some("ATTACK".into()),
        pos: Some((8, 29)),
    });
    let mut rows = vec![
        ledger_seat(),
        json!({"kind":"state","ctx":"agent","run":"test","turn":2,"frame":0}),
        json!({"kind":"orders_dispatch","ctx":"agent","run":"test","turn":2,"frame":0,"seen":2}),
        json!({"kind":"host_move","ctx":"agent","run":"test","turn":2,"unit":131073,
            "unit_kind":"UNIT_CUIRASSIER","from_x":8,"from_y":27,"x":8,"y":28,
            "locally_visible":true,"state_change":false}),
        json!({"kind":"strike","ctx":"agent","run":"test","turn":2,"unit":131073,
            "unit_kind":"UNIT_CUIRASSIER","unit_x":8,"unit_y":28,"x":8,"y":29,"verb":"ATTACK"}),
        json!({"kind":"state","ctx":"agent","run":"test","turn":2,"frame":1}),
    ];
    rows[0]["computer"] = json!(true);
    let reached =
        |events: &[Value]| arrival_log(events).reached(&sent, &sent.orders[0], &sent.orders);
    assert!(reached(&rows));
    for i in [0, 1, 2, 3] {
        let mut missing = rows.clone();
        missing.remove(i);
        assert!(!reached(&missing));
    }
    rows.swap(2, 3);
    assert!(!reached(&rows));
}

#[test]
fn dispatch_needs_an_answer_for_the_same_computer_board() {
    let mut seat = ledger_seat();
    seat["computer"] = json!(true);
    let mut board = wake(0);
    board["kind"] = json!("state");
    let mut dispatch = wake(0);
    dispatch["kind"] = json!("orders_dispatch");
    dispatch["seen"] = json!(1);
    let good = [seat.clone(), board.clone(), dispatch.clone(), callback()];
    assert!(callback_reaches(&good));
    for (field, value) in [
        ("frame", json!(1)),
        ("turn", json!(3)),
        ("run", json!("other")),
        ("ctx", json!("observer")),
        ("seen", json!(0)),
        ("seen", json!(-1)),
        ("seen", Value::Null),
    ] {
        let mut changed = good.clone();
        changed[2][field] = value;
        assert!(!callback_reaches(&changed));
    }
    assert!(!callback_reaches(&[
        ledger_seat(),
        board.clone(),
        dispatch.clone(),
        callback()
    ]));
    assert!(!callback_reaches(&[
        seat.clone(),
        board,
        seat,
        dispatch,
        callback()
    ]));
}

fn raid() -> (PendingOrders, Vec<Value>) {
    let mut sent = fixture((15, 7), (16, 6));
    sent.orders.push(IssuedOrder {
        kind: "unit".into(),
        subject: Some(131073),
        verb: Some("PILLAGE".into()),
        pos: None,
    });
    sent.orders.push(fixture((16, 6), (17, 6)).orders.remove(0));
    let mut second = callback();
    second["from_x"] = json!(16);
    second["from_y"] = json!(6);
    second["x"] = json!(17);
    let change = json!({"kind":"tiles","ctx":"agent","run":"test","turn":2,"frame":1,
        "delta":true, "plots":[{"x":16,"y":6,"vis":true,"p":true}]});
    (
        sent,
        vec![ledger_seat(), wake(0), callback(), second, change],
    )
}

fn raid_checks(sent: &PendingOrders, log: &ArrivalLog, lost: bool) -> Vec<OrderCheck> {
    let mut after = state(3, 0, (17, 6));
    if lost {
        after.units.clear();
    }
    let answer = HostAnswer {
        after: &after,
        tiles: &Snapshot::from_chunks(&[]),
        evidence: &[],
        states: &[],
        arrivals: log,
    };
    judge_turn(std::slice::from_ref(sent), &answer).remove(0)
}

#[test]
fn a_raid_can_succeed_before_the_ship_leaves_or_is_lost() {
    let (mut sent, rows) = raid();
    let log = arrival_log(&rows);
    let checks = raid_checks(&sent, &log, false);
    assert_eq!(checks[1].verdict, Verdict::Verified);
    assert_eq!(checks[0].verdict, Verdict::Verified);
    sent.orders.pop();
    let checks = raid_checks(&sent, &log, true);
    assert_eq!(checks[1].verdict, Verdict::Verified);
}

#[test]
fn the_live_reader_loads_the_raid_delta_only_when_needed() {
    let (sent, events) = raid();
    let path = std::env::temp_dir().join(format!("civvis-raid-{}.jsonl", std::process::id()));
    let text: String = events.iter().map(|e| format!("{e}\n")).collect();
    std::fs::write(&path, text).unwrap();
    let (_, _, skipped) = ledger_evidence_and_states(&path, &[2], ReceiptNeeds::default());
    let mut pending = vec![sent];
    let rows = settle_pending_orders(
        &mut pending,
        &path,
        &state(3, 0, (17, 6)),
        &Snapshot::from_chunks(&[]),
        &mut HostOrderRefusals::default(),
    );
    std::fs::remove_file(&path).unwrap();
    assert!(skipped.pillaged.is_empty());
    assert!(rows.iter().any(|order| {
        order.kind == "order_verified"
            && order.subject == Some(131073)
            && order
                .verb
                .as_deref()
                .is_some_and(|v| v.ends_with("PILLAGE"))
    }));
}

#[test]
fn another_unit_or_old_damage_does_not_confirm_the_raid() {
    for reason in [
        "no wake",
        "not a delta",
        "two ships",
        "early change",
        "different seat",
        "wrong ship",
        "hidden move",
        "elsewhere",
        "already damaged",
        "no damage",
        "fog",
        "wrong turn",
        "old frame",
        "refused",
        "ambiguous landing",
        "two raids",
        "intervening order",
    ] {
        let (mut sent, mut rows) = raid();
        match reason {
            "not a delta" => rows[4]["delta"] = json!(false),
            "two ships" => {
                let mut other = sent.orders[0].clone();
                other.subject = Some(999);
                sent.orders.push(other);
            }
            "early change" => rows.swap(2, 4),
            "no wake" => {
                rows.remove(1);
            }
            "different seat" => {
                rows.insert(3, ledger_seat());
            }
            "wrong ship" => rows[2]["unit"] = json!(131074),
            "hidden move" => rows[2]["locally_visible"] = json!(false),
            "elsewhere" => rows[4]["plots"][0]["x"] = json!(14),
            "already damaged" => {
                let mut old = rows[4].clone();
                old["frame"] = json!(0);
                rows.insert(1, old);
            }
            "no damage" => rows[4]["plots"][0]["p"] = json!(false),
            "fog" => rows[4]["plots"][0]["vis"] = json!(false),
            "wrong turn" => rows[4]["turn"] = json!(3),
            "old frame" => rows[4]["frame"] = json!(0),
            "refused" => rows.push(json!({"kind":"order_refused","verb":"PILLAGE",
                "unit":131073,"turn":2,"run":"test","ctx":"agent"})),
            "ambiguous landing" => sent.orders.push(sent.orders[0].clone()),
            "two raids" => sent.orders.push(sent.orders[1].clone()),
            "intervening order" => {
                let mut before = sent.orders[1].clone();
                before.verb = Some("FORTIFY".into());
                sent.orders.insert(1, before);
            }
            _ => unreachable!(),
        }
        let log = arrival_log(&rows);
        let checks = raid_checks(&sent, &log, false);
        assert!(
            checks
                .iter()
                .filter(|c| c.order.verb.as_deref() == Some("PILLAGE"))
                .all(|c| c.verdict != Verdict::Verified),
            "{reason}"
        );
    }
}

#[test]
fn callback_accepts_exact_arrival_after_original_or_later_frame_wake() {
    assert!(callback_reaches(&[ledger_seat(), wake(0), callback()]));
    assert!(callback_reaches(&[
        ledger_seat(),
        wake(0),
        wake(1),
        callback()
    ]));
    assert!(!callback_reaches(&[ledger_seat(), wake(1), callback()]));
    assert!(!callback_reaches(&[
        ledger_seat(),
        wake(1),
        callback(),
        wake(0)
    ]));
    assert!(!callback_reaches(&[ledger_seat(), callback(), wake(0)]));
    assert!(!callback_reaches(&[wake(0), callback()]));
}

#[test]
fn callback_rejects_other_tiles_units_turns_contexts_and_non_movement() {
    for (key, value) in [
        ("x", json!(17)),
        ("y", json!(7)),
        ("unit", json!(131074)),
        ("unit_kind", json!("UNIT_ARCHER")),
        ("turn", json!(3)),
        ("ctx", json!("mirror")),
        ("run", json!("another")),
        ("locally_visible", json!(false)),
        ("from_x", Value::Null),
        ("from_y", json!(-1)),
    ] {
        let mut native = callback();
        native[key] = value;
        assert!(
            !callback_reaches(&[ledger_seat(), wake(0), native]),
            "{key}"
        );
    }
    let mut repeated = callback();
    repeated["from_x"] = json!(16);
    repeated["from_y"] = json!(6);
    assert!(!callback_reaches(&[ledger_seat(), wake(0), repeated]));
}

#[test]
fn callback_cannot_borrow_a_seat_or_certify_multiple_walks() {
    let mut other = ledger_seat();
    other["local_player"] = json!(1);
    assert!(!callback_reaches(&[other.clone(), wake(0), callback()]));
    assert!(!callback_reaches(&[
        ledger_seat(),
        wake(0),
        other,
        callback()
    ]));
    let mut pending = fixture((15, 7), (16, 6));
    let log = arrival_log(&[ledger_seat(), wake(0), callback()]);
    let command = pending.orders[0].clone();
    let mut different = command.clone();
    different.pos = Some((12, 8));
    assert!(!log.reached(&pending, &command, &[command.clone(), different]));
    assert!(!log.reached(&pending, &command, &[command.clone(), command.clone()]));
    pending.before.units.clear();
    assert!(!log.reached(&pending, &command, &pending.orders));
    for kind in ["UNIT_TRADER", "UNIT_BUILDER", "UNIT_SETTLER", "UNIT_SPY"] {
        let mut civilian = fixture((15, 7), (16, 6));
        civilian.before.units[0].kind = kind.into();
        let mut native = callback();
        native["unit_kind"] = json!(kind);
        let log = arrival_log(&[ledger_seat(), wake(0), native]);
        assert!(!log.reached(&civilian, &civilian.orders[0], &civilian.orders));
    }
}

#[test]
fn callback_never_reinterprets_an_explicit_refusal_of_this_leg_as_applied() {
    for kind in ["move_refused", "order_refused"] {
        let refusal = json!({"kind":kind,"ctx":"agent","run":"test", "turn":2,
            "unit":131073, "x":16, "y":6, "verb":"MOVE_TO"});
        assert!(!callback_reaches(&[
            ledger_seat(),
            wake(0),
            refusal.clone(),
            callback()
        ]));
        assert!(callback_reaches(&[
            ledger_seat(),
            wake(1),
            refusal.clone(),
            wake(0),
            callback()
        ]));
        let mut different = refusal;
        different["x"] = json!(17);
        assert!(callback_reaches(&[
            ledger_seat(),
            wake(0),
            different,
            callback()
        ]));
    }
}

#[test]
fn live_settlement_reads_native_callback_and_does_not_remember_false_failure() {
    use std::io::Write;
    let initial = fixture((15, 7), (16, 6));
    let order = initial.orders[0].clone();
    let identity = order_identity(&order);
    let mut refusals = HostOrderRefusals::default();
    refusals.observe(
        &[OrderCheck {
            order,
            verdict: Verdict::Failed("did_not_move".into()),
        }],
        1,
    );
    assert!(refusals.seen.contains_key(&identity));
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "civvis-native-arrival-{}-{stamp}.jsonl",
        std::process::id()
    ));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    for row in [ledger_seat(), wake(0), wake(1), callback()] {
        writeln!(file, "{row}").unwrap();
    }
    drop(file);
    let mut after = state(3, 0, (16, 7));
    after.units.clear();
    let mut pending = vec![initial];
    let rows = settle_pending_orders(
        &mut pending,
        &path,
        &after,
        &Snapshot::from_chunks(&[]),
        &mut refusals,
    );
    std::fs::remove_file(path).unwrap();
    assert!(pending.is_empty());
    assert_eq!(
        rows.iter()
            .filter(|row| row.kind == "order_verified")
            .count(),
        1
    );
    assert!(!refusals.seen.contains_key(&identity));
}

#[test]
fn another_destination_cannot_prove_completion() {
    let pending = fixture((15, 7), (16, 6));
    assert_eq!(
        checks(&pending, &state(3, 0, (16, 7)), &[state(2, 1, (15, 6))])[0].verdict,
        Verdict::Failed("superseded_by_move".into())
    );
}

#[test]
fn actor_missing_from_decision_frame_stays_unverifiable() {
    let mut pending = fixture((15, 7), (16, 6));
    pending.before.units.clear();
    assert_eq!(
        checks(&pending, &state(3, 0, (16, 7)), &[state(2, 1, (16, 6))])[0].verdict,
        Verdict::Unverifiable
    );
}

#[test]
fn requested_replan_without_observed_endpoint_stays_failed() {
    let pending = fixture((15, 7), (16, 6));
    assert_eq!(
        checks(&pending, &state(3, 0, (16, 7)), &[])[0].verdict,
        Verdict::Failed("superseded_by_move".into())
    );
}

#[test]
fn movement_postcondition_does_not_verify_other_verbs() {
    let mut pending = fixture((15, 7), (16, 6));
    pending.orders[0].verb = Some("FORTIFY".into());
    assert_ne!(
        checks(&pending, &state(3, 0, (16, 7)), &[state(2, 1, (16, 6))])[0].verdict,
        Verdict::Verified
    );
}

#[test]
fn builder_and_settler_with_same_turn_work_verify_while_standalone_and_automated_stay_strict() {
    let mut builder = fixture((15, 7), (16, 6));
    builder.before.units[0].kind = "UNIT_BUILDER".into();
    let mut native = callback();
    native["unit_kind"] = json!("UNIT_BUILDER");
    let log = arrival_log(&[ledger_seat(), wake(0), native]);
    let move_order = builder.orders[0].clone();

    // Standalone Builder MOVE_TO remains excluded.
    assert!(!log.reached(&builder, &move_order, std::slice::from_ref(&move_order)));

    // Paired with a same-turn IMPROVE:* (consuming its last charge): verified.
    let improve = IssuedOrder {
        kind: "unit".into(),
        subject: Some(131073),
        verb: Some("IMPROVE:IMPROVEMENT_MINE".into()),
        pos: Some((16, 6)),
    };
    assert!(log.reached(
        &builder,
        &move_order,
        &[move_order.clone(), improve.clone()]
    ));

    // Paired with host-retargeted IMPROVE_AUTOMATED: still rejected.
    let automated = IssuedOrder {
        kind: "unit".into(),
        subject: Some(131073),
        verb: Some("IMPROVE_AUTOMATED".into()),
        pos: None,
    };
    assert!(!log.reached(
        &builder,
        &move_order,
        &[move_order.clone(), improve, automated]
    ));

    // Settler paired with FOUND_CITY verifies; standalone Settler stays rejected.
    let mut settler = fixture((15, 7), (16, 6));
    settler.before.units[0].kind = "UNIT_SETTLER".into();
    let mut settler_cb = callback();
    settler_cb["unit_kind"] = json!("UNIT_SETTLER");
    let settler_log = arrival_log(&[ledger_seat(), wake(0), settler_cb]);
    let found = IssuedOrder {
        kind: "unit".into(),
        subject: Some(131073),
        verb: Some("FOUND_CITY".into()),
        pos: Some((16, 6)),
    };
    assert!(!settler_log.reached(&settler, &move_order, std::slice::from_ref(&move_order)));
    assert!(settler_log.reached(&settler, &move_order, &[move_order.clone(), found]));
}

#[test]
fn lateral_detour_with_host_move_verifies_while_standstill_and_bounce_back_fail_did_not_move() {
    // Unit starts at (15, 7) targeting (17, 7) (hex distance 2). Moving
    // laterally around an obstacle to (15, 6) or (16, 5) keeps hex distance 2
    // to (17, 7) (`start == end == 2`, `now != was`). With locally-visible
    // `host_move` callbacks after `orders_peek_wake` and no refusal, it DID
    // move and must verify instead of feeding `did_not_move` strikes into
    // `HostOrderRefusals`.
    let pending = fixture((15, 7), (17, 7));
    let detour_tile = (16, 5);
    assert_eq!(offset_distance((15, 7), (17, 7)), 2);
    assert_eq!(offset_distance(detour_tile, (17, 7)), 2);

    let step1 = json!({"kind":"host_move", "ctx":"agent", "run":"test", "turn":2,
        "unit":131073, "unit_kind":"UNIT_WARRIOR", "from_x":15, "from_y":7,
        "x":15, "y":6, "locally_visible":true, "state_change":false});
    let step2 = json!({"kind":"host_move", "ctx":"agent", "run":"test", "turn":2,
        "unit":131073, "unit_kind":"UNIT_WARRIOR", "from_x":15, "from_y":6,
        "x":16, "y":5, "locally_visible":true, "state_change":false});
    let arrivals = arrival_log(&[ledger_seat(), wake(0), step1.clone(), step2]);
    let after_detour = state(3, 0, detour_tile);
    let answer = HostAnswer {
        after: &after_detour,
        tiles: &Snapshot::from_chunks(&[]),
        evidence: &[],
        states: &[],
        arrivals: &arrivals,
    };
    let judged = judge_turn(std::slice::from_ref(&pending), &answer);
    assert_eq!(judged[0][0].verdict, Verdict::Verified);

    // Bounce-back (15,7) -> (15,6) -> (15,7) ends on the origin (`now == was`)
    // and must STILL fail as `did_not_move`.
    let bounce_back = json!({"kind":"host_move", "ctx":"agent", "run":"test", "turn":2,
        "unit":131073, "unit_kind":"UNIT_WARRIOR", "from_x":15, "from_y":6,
        "x":15, "y":7, "locally_visible":true, "state_change":false});
    let bounce_arrivals = arrival_log(&[ledger_seat(), wake(0), step1.clone(), bounce_back]);
    let after_bounce = state(3, 0, (15, 7));
    let bounce_answer = HostAnswer {
        after: &after_bounce,
        tiles: &Snapshot::from_chunks(&[]),
        evidence: &[],
        states: &[],
        arrivals: &bounce_arrivals,
    };
    let bounce_judged = judge_turn(std::slice::from_ref(&pending), &bounce_answer);
    assert_eq!(
        bounce_judged[0][0].verdict,
        Verdict::Failed("did_not_move".into())
    );

    // True zero-movement standstill (`now == was`, no `host_move`) still fails.
    let empty_arrivals = arrival_log(&[ledger_seat(), wake(0)]);
    let standstill_answer = HostAnswer {
        after: &after_bounce,
        tiles: &Snapshot::from_chunks(&[]),
        evidence: &[],
        states: &[],
        arrivals: &empty_arrivals,
    };
    let standstill_judged = judge_turn(std::slice::from_ref(&pending), &standstill_answer);
    assert_eq!(
        standstill_judged[0][0].verdict,
        Verdict::Failed("did_not_move".into())
    );

    // Explicit `move_refused` / `order_refused` on this leg still blocks credit.
    let refused = json!({"kind":"order_refused", "ctx":"agent", "run":"test", "turn":2,
        "frame":0, "unit":131073, "verb":"MOVE_TO", "x":17, "y":7, "why":"move_no_path",
        "at":[15,7]});
    let refused_arrivals = arrival_log(&[
        ledger_seat(),
        wake(0),
        refused.clone(),
        step1,
        json!({"kind":"host_move", "ctx":"agent", "run":"test", "turn":2,
            "unit":131073, "unit_kind":"UNIT_WARRIOR", "from_x":15, "from_y":6,
            "x":16, "y":5, "locally_visible":true, "state_change":false}),
    ]);
    let refused_answer = HostAnswer {
        after: &after_detour,
        tiles: &Snapshot::from_chunks(&[]),
        evidence: &[refused],
        states: &[],
        arrivals: &refused_arrivals,
    };
    let refused_judged = judge_turn(std::slice::from_ref(&pending), &refused_answer);
    assert_eq!(
        refused_judged[0][0].verdict,
        Verdict::Failed("host_refused_no_path".into())
    );

    // A same-turn ATTACK onto `detour_tile` must not credit an unrelated MOVE_TO.
    let attack = IssuedOrder {
        kind: "unit".into(),
        subject: Some(131073),
        verb: Some("ATTACK".into()),
        pos: Some(detour_tile),
    };
    assert!(!arrivals.progressed(
        &pending,
        &pending.orders[0],
        &after_detour,
        &[pending.orders[0].clone(), attack]
    ));

    // A replan frame whose reply arrived before an `orders_peek_wake` poll uses
    // its `state` frame boundary, and a departure from `was` still verifies even
    // when a later step to `now` crossed a callback gap (civvis-20261224T012700Z
    // t=77 & t=137).
    let state_f1 = json!({"kind":"state", "ctx":"agent", "run":"test", "turn":2, "frame":1});
    let depart_only = json!({"kind":"host_move", "ctx":"agent", "run":"test", "turn":2,
        "unit":131073, "unit_kind":"UNIT_WARRIOR", "from_x":15, "from_y":7,
        "x":15, "y":6, "locally_visible":true, "state_change":false});
    let mut pending_f1 = fixture((15, 7), (17, 7));
    pending_f1.frame = 1;
    pending_f1.before.frame = 1;
    let f1_arrivals = arrival_log(&[ledger_seat(), state_f1, depart_only]);
    assert!(f1_arrivals.progressed(
        &pending_f1,
        &pending_f1.orders[0],
        &after_detour,
        &pending_f1.orders
    ));
}
