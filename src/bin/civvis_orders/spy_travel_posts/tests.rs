use super::*;
use civvis::{
    hex::axial_to_offset,
    mirror::{StateCity, StateRival, StateSpyCity, StateUnit},
    setup::GameSpeed,
};

const DEPARTING: i64 = 12517418;
const SEAT: usize = 4;

fn travel(id: i64) -> Order {
    Order {
        kind: "unit",
        subject: Some(id),
        verb: Some("SPY_TRAVEL_NEW_CITY".into()),
        pos: Some((41, 23)),
    }
}

fn after_promotion() -> StateSnapshot {
    let mut state = StateSnapshot {
        turn: 150,
        frame: 1,
        units: vec![StateUnit {
            id: DEPARTING,
            kind: "UNIT_SPY".into(),
            moves: 0.0,
            ..Default::default()
        }],
        ..Default::default()
    };
    state.seat.moves_at_turn_start = true;
    state
}

#[test]
fn travel_waits_for_the_turn_after_promotion() {
    let mut state = after_promotion();
    for frame in [1, 2] {
        state.frame = frame;
        let mut orders = vec![travel(DEPARTING)];
        assert_eq!(hold_spent_departures(&mut orders, &state), 1);
        assert!(orders.is_empty());
    }
    state.turn += 1;
    state.units[0].moves = 1.0;
    for frame in [0, 1] {
        state.frame = frame;
        let mut orders = vec![travel(DEPARTING)];
        assert_eq!(hold_spent_departures(&mut orders, &state), 0);
        assert_eq!(orders[0].pos, Some((41, 23)));
    }
}

#[test]
fn only_travel_with_a_trusted_zero_on_a_replan_is_held() {
    let mut state = after_promotion();
    state.seat.moves_at_turn_start = false;
    let mut orders = vec![travel(DEPARTING)];
    assert_eq!(hold_spent_departures(&mut orders, &state), 0);
    state.seat.moves_at_turn_start = true;
    state.frame = 0;
    assert_eq!(hold_spent_departures(&mut orders, &state), 0);
    state.frame = 1;
    state.units[0].moves = -1.0; // No observation.
    assert_eq!(hold_spent_departures(&mut orders, &state), 0);
    state.units[0].moves = 0.0;
    state.units[0].kind = "UNIT_TRADER".into();
    assert_eq!(hold_spent_departures(&mut orders, &state), 0);
    state.units[0].kind = "UNIT_SPY".into();
    orders.push(Order {
        verb: Some("SPY_DISRUPT_ROCKETRY".into()),
        ..travel(DEPARTING)
    });
    orders.push(travel(DEPARTING + 1));
    orders.push(Order {
        verb: Some("PROMOTE:PROMOTION_SPY_CON_ARTIST".into()),
        ..travel(DEPARTING)
    });
    assert_eq!(hold_spent_departures(&mut orders, &state), 1);
    assert_eq!(orders.len(), 3);
    assert_eq!(orders[0].verb.as_deref(), Some("SPY_DISRUPT_ROCKETRY"));
    assert_eq!(orders[1].subject, Some(DEPARTING + 1));
    assert_eq!(
        orders[2].verb.as_deref(),
        Some("PROMOTE:PROMOTION_SPY_CON_ARTIST")
    );
}

fn ledger(lines: &str) -> SpyLossLedger {
    // Parallel tests can observe the very same wall-clock timestamp.
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    let path =
        std::env::temp_dir().join(format!("civvis-spy-post-{}-{serial}", std::process::id()));
    std::fs::write(&path, lines).unwrap();
    let mut ledger = SpyLossLedger::default();
    ledger.refresh(&path);
    std::fs::remove_file(path).unwrap();
    ledger
}

fn native() -> (Game, u32, StateSnapshot, IssuedOrder) {
    let mut game = Game::new_full(2, 36, 26, 6570, 250, 0, false);
    game.turn = 168;
    game.game_speed = GameSpeed::Online;
    let pos = game
        .player_unit_ids(1)
        .into_iter()
        .find_map(|id| (game.units[&id].kind == "settler").then_some(game.units[&id].pos))
        .unwrap();
    let cid = game.place_city(1, pos, None);
    let (q, r) = game.cities[&cid].pos;
    let (x, y) = axial_to_offset(q, r);
    let state = StateSnapshot {
        turn: 168,
        units: vec![StateUnit {
            id: DEPARTING,
            kind: "UNIT_SPY".into(),
            ..Default::default()
        }],
        rivals: vec![StateRival {
            player: SEAT,
            cities: vec![StateCity {
                x,
                y,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let order = IssuedOrder {
        kind: "unit".into(),
        subject: Some(DEPARTING),
        verb: Some("SPY_TRAVEL_NEW_CITY".into()),
        pos: Some((x, y)),
    };
    (game, cid, state, order)
}

fn spy_in_destination(order: &IssuedOrder, id: i64) -> StateUnit {
    let (x, y) = order.pos.unwrap();
    StateUnit {
        id,
        kind: "UNIT_SPY".into(),
        spy_city: Some(StateSpyCity {
            id: 196610,
            player: SEAT,
            x,
            y,
        }),
        ..Default::default()
    }
}

fn departure() -> SpyLossLedger {
    ledger(concat!(
        r#"{"kind":"unit_lost","unit":12517418,"unit_kind":"UNIT_SPY","cause":"spy_travel","turn":168}"#,
        "\n"
    ))
}

#[test]
fn confirm_departure_and_clear_on_recreated_spy_in_that_city() {
    let (mut game, city, mut state, order) = native();
    let mut posts = Posts::default();
    let evidence = departure();
    state.units.push(spy_in_destination(&order, 11));
    posts.note_orders(&state, std::slice::from_ref(&order));
    posts.observe(&state, &evidence);
    posts.apply(&mut game);
    assert!(
        game.host_inbound_spy_posts.is_empty(),
        "old Spy still present"
    );

    state.turn += 1;
    game.turn += 1;
    state.units.remove(0);
    posts.observe(&state, &evidence);
    posts.apply(&mut game);
    assert!(game.host_inbound_spy_posts.contains(&city));
    assert!(
        game.spies.is_empty(),
        "reservation must not fabricate a Spy"
    );

    state.units.push(spy_in_destination(&order, 15));
    posts.observe(&state, &evidence);
    posts.apply(&mut game);
    assert!(
        game.host_inbound_spy_posts.is_empty(),
        "different ID arrived"
    );
    assert!(evidence.through(170).is_empty(), "travel is not a loss");
}

#[test]
fn do_not_book_a_loss_or_an_event_later_than_the_board() {
    let (mut game, _, mut state, order) = native();
    let mut posts = Posts::default();
    posts.note_orders(&state, &[order]);
    state.units.clear();
    let evidence = ledger(concat!(
        r#"{"kind":"unit_lost","unit":12517418,"unit_kind":"UNIT_SPY","turn":168}"#,
        "\n",
        r#"{"kind":"unit_lost","unit":12517418,"unit_kind":"UNIT_SPY","cause":"spy_travel","turn":169}"#,
        "\n",
    ));
    posts.observe(&state, &evidence);
    posts.apply(&mut game);
    assert!(game.host_inbound_spy_posts.is_empty());
    assert_eq!(evidence.through(168), vec![168]);
}

#[test]
fn a_departure_without_an_unambiguous_destination_does_not_book_a_city() {
    let (mut game, _, mut state, order) = native();
    let mut posts = Posts::default();
    let mut second = order.clone();
    let (x, y) = order.pos.unwrap();
    let other = (x + 1, y);
    state.rivals[0].cities.push(StateCity {
        x: other.0,
        y: other.1,
        ..Default::default()
    });
    second.pos = Some(other);
    posts.note_orders(&state, &[second, order]);
    state.units.clear();
    posts.observe(&state, &departure());
    posts.apply(&mut game);
    assert_eq!(posts.trips.len(), 0);
    assert!(game.host_inbound_spy_posts.is_empty());
}

#[test]
fn stale_travel_and_a_city_that_changes_owner_stop_holding_the_post() {
    let (mut game, city, mut state, order) = native();
    let mut posts = Posts::default();
    let evidence = departure();
    posts.note_orders(&state, std::slice::from_ref(&order));
    state.units.clear();
    posts.observe(&state, &evidence);
    posts.apply(&mut game);
    assert!(game.host_inbound_spy_posts.contains(&city));
    state.rivals[0].player = 2;
    posts.observe(&state, &evidence);
    posts.apply(&mut game);
    assert!(game.host_inbound_spy_posts.is_empty());

    let (mut game, city, mut state, order) = native();
    posts.note_orders(&state, &[order]);
    state.units.clear();
    posts.observe(&state, &evidence);
    posts.apply(&mut game);
    assert!(game.host_inbound_spy_posts.contains(&city));
    let expiry = game.standard_duration(SPY_TRAVEL_STANDARD) + 1;
    game.turn += expiry;
    posts.apply(&mut game);
    assert!(game.host_inbound_spy_posts.is_empty());
}
