use super::*;
use civvis::mirror::StateUnit;

fn route(subject: i64) -> Order {
    Order {
        kind: "unit",
        subject: Some(subject),
        verb: Some("TRADE_ROUTE".into()),
        pos: Some((19, 31)),
    }
}

fn trader(id: i64, moves: f64) -> StateUnit {
    StateUnit {
        id,
        kind: "UNIT_TRADER".into(),
        x: 13,
        y: 26,
        moves,
        ..StateUnit::default()
    }
}

fn state(units: Vec<StateUnit>, moves_at_turn_start: bool) -> StateSnapshot {
    let mut state = StateSnapshot {
        turn: 16,
        units,
        ..StateSnapshot::default()
    };
    state.seat.moves_at_turn_start = moves_at_turn_start;
    state
}

#[test]
fn a_trader_bought_this_turn_is_not_sent_on_a_route() {
    // Turn 16 of civvis-20261115T071444Z: Trader 393220 was bought in frame 0
    // and read `moves: 0` in frames 1 and 2, where its route was refused twice.
    let state = state(vec![trader(393220, 0.0)], true);
    let mut orders = vec![route(393220)];
    assert_eq!(hold_routes(&mut orders, &state), 1);
    assert!(
        orders.is_empty(),
        "the route waits for the Trader's movement"
    );
}

#[test]
fn a_trader_after_reload_waits_only_while_both_operations_are_denied() {
    let held: StateUnit = serde_json::from_str(
        r#"{"kind":"UNIT_TRADER","id":524293,"x":56,"y":10,"moves":2,"trader_held":true}"#,
    )
    .unwrap();
    let next: StateUnit =
        serde_json::from_str(r#"{"kind":"UNIT_TRADER","id":524293,"x":56,"y":10,"moves":2}"#)
            .unwrap();
    let mut transfer = route(524293);
    transfer.verb = Some("TELEPORT_TO_CITY".into());
    let mut orders = vec![route(524293), transfer, route(9)];
    let mut board = state(vec![held, trader(9, 2.0)], true);
    assert_eq!(hold_routes(&mut orders, &board), 2);
    assert_eq!(orders[0].subject, Some(9));
    board.units[0] = next;
    orders.push(route(524293));
    assert_eq!(hold_routes(&mut orders, &board), 0);
}

#[test]
fn a_trader_with_movement_is_sent_as_before() {
    // Turn 17 of the same game: `moves: 2`, and the host accepted the route.
    let state = state(vec![trader(393220, 2.0)], true);
    let mut orders = vec![route(393220)];
    assert_eq!(hold_routes(&mut orders, &state), 0);
    assert_eq!(orders.len(), 1);
}

#[test]
fn only_the_spent_traders_route_and_transfer_are_held() {
    let state = state(
        vec![
            trader(1, 0.0),
            trader(2, 2.0),
            StateUnit {
                id: 3,
                kind: "UNIT_BUILDER".into(),
                moves: 0.0,
                ..StateUnit::default()
            },
        ],
        true,
    );
    let mut orders = vec![
        route(1),
        route(2),
        Order {
            kind: "unit",
            subject: Some(1),
            verb: Some("TELEPORT_TO_CITY".into()),
            pos: Some((10, 15)),
        },
        Order {
            kind: "unit",
            subject: Some(3),
            verb: Some("IMPROVE:IMPROVEMENT_FARM".into()),
            pos: None,
        },
        Order {
            kind: "produce",
            subject: Some(1),
            verb: Some("UNIT_TRADER".into()),
            pos: None,
        },
    ];
    assert_eq!(hold_routes(&mut orders, &state), 2);
    let kept: Vec<_> = orders
        .iter()
        .map(|order| (order.kind, order.subject, order.verb.as_deref()))
        .collect();
    assert_eq!(
        kept,
        vec![
            ("unit", Some(2), Some("TRADE_ROUTE")),
            ("unit", Some(3), Some("IMPROVE:IMPROVEMENT_FARM")),
            ("produce", Some(1), Some("UNIT_TRADER")),
        ],
        "another unit's orders and a city's order with the same id stand"
    );
}

#[test]
fn an_origin_change_waits_only_for_a_trusted_zero() {
    for (moves, trusted, held) in [
        (0.0, true, 1),
        (2.0, true, 0),
        (-1.0, true, 0),
        (0.0, false, 0),
    ] {
        let state = state(vec![trader(7012362, moves)], trusted);
        let mut orders = vec![Order {
            kind: "unit",
            subject: Some(7012362),
            verb: Some("TELEPORT_TO_CITY".into()),
            pos: Some((27, 33)),
        }];
        assert_eq!(hold_routes(&mut orders, &state), held);
        assert_eq!(orders.len(), 1 - held);
    }
}

#[test]
fn an_export_that_does_not_read_moves_at_turn_start_holds_nothing() {
    // Older exports reported `moves: 0` for every Trader; holding on that
    // reading would silence every route the seat ever sent.
    let state = state(vec![trader(42, 0.0)], false);
    let mut orders = vec![route(42)];
    assert_eq!(hold_routes(&mut orders, &state), 0);
    assert_eq!(orders.len(), 1);
}

#[test]
fn an_unknown_reading_or_an_unseen_trader_holds_nothing() {
    // `moves` deserialises to -1 when the export carried none.
    let state = state(vec![trader(42, -1.0)], true);
    let mut orders = vec![route(42), route(77)];
    assert_eq!(hold_routes(&mut orders, &state), 0);
    assert_eq!(orders.len(), 2);
}
