use super::super::*;
use civvis::mirror::{Seat, Snapshot, StateSnapshot, StateTradeRoute, StateUnit};
use std::collections::BTreeSet;

const TRADER: i64 = 1310721;
const KTY: (i32, i32) = (42, 37);

fn order(destination: (i32, i32)) -> IssuedOrder {
    IssuedOrder {
        kind: "unit".into(),
        subject: Some(TRADER),
        verb: Some("TRADE_ROUTE".into()),
        pos: Some(destination),
    }
}

fn state(turn: u32, frame: u32) -> StateSnapshot {
    StateSnapshot {
        turn,
        frame,
        seat: Seat {
            local_player: 0,
            players: 6,
            civ: "CIVILIZATION_PHOENICIA".into(),
            leader: "LEADER_DIDO".into(),
            ..Seat::default()
        },
        ..StateSnapshot::default()
    }
}

fn request() -> PendingOrders {
    let mut before = state(75, 0);
    before.units.push(StateUnit {
        id: TRADER,
        kind: "UNIT_TRADER".into(),
        x: 42,
        y: 33,
        ..StateUnit::default()
    });
    PendingOrders {
        turn: 75,
        frame: 0,
        before,
        orders: vec![order(KTY)],
    }
}

fn route(turn: u32, frame: u32) -> StateSnapshot {
    let mut running = state(turn, frame);
    running.trade_routes.push(StateTradeRoute {
        trader: TRADER,
        origin_x: 42,
        origin_y: 33,
        destination_x: KTY.0,
        destination_y: KTY.1,
        ..StateTradeRoute::default()
    });
    running
}

fn check(p: &PendingOrders, later: &[StateSnapshot], after: &StateSnapshot) -> Vec<Verdict> {
    verify_orders_with_later_fortifications(
        p,
        after,
        &Snapshot::from_chunks(&[]),
        &[],
        &p.orders,
        LaterOrderEvidence {
            states: later,
            fortified: &BTreeSet::new(),
            moved: &BTreeSet::new(),
            policy_deck: false,
        },
    )
    .into_iter()
    .map(|check| check.verdict)
    .collect()
}

#[test]
fn a_route_seen_before_the_city_falls_counts_as_started() {
    // civvis-20261223T170821Z, Ziz to Kty. By turn 76 Ziz was lost
    // and this Trader had no active route.
    let mut after = state(76, 0);
    let p = request();
    let started = route(75, 1);
    after.units = p.before.units.clone();
    after.units[0].x = KTY.0;
    after.units[0].y = KTY.1;
    assert_eq!(check(&p, &[], &after), [Verdict::Failed("no_route".into())]);
    assert_eq!(
        check(&p, std::slice::from_ref(&started), &after),
        [Verdict::Verified]
    );
    after.units.clear();
    assert_eq!(check(&p, &[started], &after), [Verdict::Verified]);
}

#[test]
fn a_second_destination_does_not_get_credit_for_the_first() {
    let mut p = request();
    p.orders.push(order((47, 36)));
    assert_eq!(
        check(&p, &[], &route(76, 0)),
        [Verdict::Verified, Verdict::Failed("different_route".into())]
    );
    let mut wrong_origin = route(75, 1);
    wrong_origin.trade_routes[0].origin_y += 1;
    assert_eq!(
        check(&request(), &[wrong_origin], &state(76, 0)),
        [Verdict::Failed("different_route".into())]
    );
}

#[test]
fn only_later_frames_of_this_trader_and_seat_can_confirm_the_route() {
    let mut p = request();
    p.frame = 2;
    p.before.frame = 2;
    let mut other = route(75, 3);
    other.seat.local_player = 1;
    let mut peer = route(75, 3);
    peer.trade_routes[0].trader += 1;
    let irrelevant = [
        route(75, 1),
        route(75, 2),
        route(74, 3),
        route(76, 3),
        other,
        peer,
    ];
    assert_eq!(
        check(&p, &irrelevant, &state(76, 0)),
        [Verdict::Failed("no_route".into())]
    );
    let mut foreign = route(76, 0);
    foreign.seat.civ = "CIVILIZATION_GREECE".into();
    assert_eq!(check(&p, &[], &foreign), [Verdict::Unverifiable]);
}

#[test]
fn a_route_does_not_verify_a_request_from_a_non_trader() {
    let mut p = request();
    p.before.units[0].kind = "UNIT_WARRIOR".into();
    assert_eq!(check(&p, &[], &route(76, 0)), [Verdict::Unverifiable]);
}

#[test]
fn an_unknown_endpoint_or_an_already_active_trader_is_inconclusive() {
    let mut legacy = route(76, 0);
    legacy.trade_routes[0].destination_x = -1;
    let mut p = request();
    assert_eq!(check(&p, &[], &legacy), [Verdict::Unverifiable]);
    assert_eq!(check(&p, &[route(75, 1)], &legacy), [Verdict::Verified]);
    p.before.trade_routes = route(75, 0).trade_routes;
    assert_eq!(check(&p, &[], &route(76, 0)), [Verdict::Unverifiable]);
}
