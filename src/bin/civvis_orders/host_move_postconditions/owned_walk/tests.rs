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
        after: &board(80, 0, (19, 11)),
        tiles: &Snapshot::from_chunks(&[]),
        states: std::slice::from_ref(next),
        arrivals: &arrivals,
        evidence: &[],
    };
    judge_turn(std::slice::from_ref(pending), &answer)[0][0]
        .verdict
        .clone()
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
