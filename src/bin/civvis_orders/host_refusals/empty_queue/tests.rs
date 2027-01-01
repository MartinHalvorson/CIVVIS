//! A failed replacement and a fresh choice for an empty city are different requests.

use super::*;
use civvis::mirror::{StateCity, StateMenuItem, StateMenuPlot, StateSnapshot};

const CITY: i64 = 196610;
const SPACEPORT: &str = "DISTRICT_SPACEPORT";
const SETTLER: &str = "producing=UNIT_SETTLER";

fn opening() -> StateSnapshot {
    StateSnapshot {
        turn: 191,
        cities: vec![StateCity {
            id: CITY,
            producing_hash: Some(0),
            buildable: Some(vec![StateMenuItem {
                t: SPACEPORT.into(),
                s: Some(vec![StateMenuPlot { x: 55, y: 14 }]),
                ..Default::default()
            }]),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn request() -> Order {
    Order {
        kind: "produce",
        subject: Some(CITY),
        verb: Some(SPACEPORT.into()),
        pos: Some((55, 14)),
    }
}

fn receipt(order: &Order, verdict: Verdict) -> OrderCheck {
    OrderCheck {
        order: IssuedOrder {
            kind: order.kind.into(),
            subject: order.subject,
            verb: order.verb.clone(),
            pos: order.pos,
        },
        verdict,
    }
}

fn cooldown(order: &Order, reason: &str, end: u32) -> HostOrderRefusals {
    let mut ledger = HostOrderRefusals::default();
    let check = receipt(order, Verdict::Failed(reason.into()));
    for turn in end - ORDER_REFUSAL_STRIKES..end {
        ledger.observe(std::slice::from_ref(&check), turn);
    }
    assert_eq!(ledger.withheld(order, end), Some(reason));
    ledger
}

#[test]
fn only_one_start_until_the_original_cooldown_expires() {
    for verdict in [
        Verdict::Failed("producing=nothing".into()),
        Verdict::Failed(SETTLER.into()),
        Verdict::Unverifiable,
    ] {
        let mut state = opening();
        let mut ledger = cooldown(&request(), SETTLER, 188);
        let (allowed, held) =
            withhold_refused_orders(vec![request(), request()], &state, &mut ledger);
        assert_eq!((allowed.len(), held.len()), (1, 1));
        ledger.observe(&[receipt(&request(), verdict)], 192);
        let until = 187 + ORDER_REFUSAL_COOLDOWN_TURNS;
        for turn in 192..=until {
            state.turn = turn;
            let (allowed, _) = withhold_refused_orders(vec![request()], &state, &mut ledger);
            assert_eq!(!allowed.is_empty(), turn == until, "turn {turn}");
        }
        assert!(ledger.reopened_production.is_empty());
    }
}

#[test]
fn a_verified_start_clears_both_the_refusal_and_the_exception() {
    let mut ledger = cooldown(&request(), SETTLER, 188);
    let (allowed, _) = withhold_refused_orders(vec![request()], &opening(), &mut ledger);
    assert_eq!(allowed.len(), 1);
    ledger.observe(&[receipt(&request(), Verdict::Verified)], 192);
    assert_eq!(ledger.withheld(&request(), 192), None);
    assert!(ledger.reopened_production.is_empty());
}

fn sent(state: &StateSnapshot, order: Order, reason: &str) -> bool {
    let mut ledger = cooldown(&order, reason, 191);
    let (allowed, held) = withhold_refused_orders(vec![order], state, &mut ledger);
    assert_eq!(allowed.len() + held.len(), 1);
    !allowed.is_empty()
}

#[test]
fn mediolanum_can_start_its_spaceport_after_the_settler_finishes() {
    let mut state = opening();
    assert!(sent(&state, request(), SETTLER));
    state.cities[0].producing_hash = Some(44);
    assert!(!sent(&state, request(), SETTLER));
    state.cities[0].producing_hash = None;
    assert!(!sent(&state, request(), SETTLER));
    state.cities[0].producing_hash = Some(0);
    state.cities[0].producing = Some("UNIT_SETTLER".into());
    assert!(!sent(&state, request(), SETTLER));
}

/// Paris kept its Settler on turns 85-87 of civvis-t12-20261220T183325Z.
/// On 93, a repair was on the menu again. Replay the choice if made.
#[test]
fn paris_can_reconsider_the_repair_while_its_old_cooldown_is_live() {
    let item = "PROJECT_REPAIR_OUTER_DEFENSES";
    let id = 65536;
    let mut state = opening();
    state.turn = 93;
    state.cities[0].id = id;
    state.cities[0].buildable = Some(vec![StateMenuItem {
        t: item.into(),
        c: 1.0,
        p: 1.0,
        ..Default::default()
    }]);
    let repair = || Order {
        kind: "produce",
        subject: Some(id),
        verb: Some(item.into()),
        pos: None,
    };
    let mut ledger = cooldown(&repair(), SETTLER, 88);
    assert_eq!(ledger.withheld(&repair(), 93), Some(SETTLER));
    let (allowed, held) = withhold_refused_orders(vec![repair()], &state, &mut ledger);
    assert_eq!((allowed.len(), held.len()), (1, 0));
    assert_eq!(ledger.withheld(&repair(), 93), Some(SETTLER));
}

#[test]
fn only_the_same_city_and_exact_offered_site_qualify() {
    for change in 0..6 {
        let mut state = opening();
        let city = &mut state.cities[0];
        match change {
            0 => city.id += 1,
            1 => city.buildable = None,
            2 => city.buildable = Some(vec![]),
            3 => city.buildable.as_mut().unwrap()[0].t = "DISTRICT_CAMPUS".into(),
            4 => city.buildable.as_mut().unwrap()[0].s = None,
            _ => city.buildable.as_mut().unwrap()[0].s.as_mut().unwrap()[0].x += 1,
        }
        assert!(!sent(&state, request(), SETTLER), "case {change}");
    }
}

#[test]
fn an_empty_queue_does_not_override_an_actual_refusal_or_a_carried_menu() {
    let mut state = opening();
    for reason in [
        "producing=nothing",
        "producing=DISTRICT_SPACEPORT",
        "producing=",
        "unavailable",
    ] {
        assert!(!sent(&state, request(), reason), "{reason}");
    }
    let mut purchase = request();
    purchase.kind = "purchase";
    assert!(!sent(&state, purchase, SETTLER));
    state.frame = 1;
    assert!(!sent(&state, request(), SETTLER));
    // After orders planned ahead of the turn, this board is the turn's first.
    state.planned_ahead = true;
    assert!(sent(&state, request(), SETTLER));
    state.frame = 0;
    state
        .refused_production
        .entry(CITY)
        .or_default()
        .insert(SPACEPORT.into());
    assert!(!sent(&state, request(), SETTLER));
}

#[test]
fn a_corps_offer_cannot_reopen_a_single_unit() {
    let mut state = opening();
    let item = "UNIT_FIELD_CANNON";
    state.cities[0].buildable = Some(vec![StateMenuItem {
        t: item.into(),
        f: Some(1),
        ..Default::default()
    }]);
    let cannon = || Order {
        verb: Some(item.into()),
        pos: None,
        ..request()
    };
    assert!(!sent(&state, cannon(), SETTLER));
    state.cities[0].buildable.as_mut().unwrap()[0].f = Some(0);
    assert!(sent(&state, cannon(), SETTLER));
}

#[test]
fn a_building_needs_no_plot_and_the_regular_same_turn_lease_still_applies() {
    let mut state = opening();
    state.cities[0].buildable = Some(vec![StateMenuItem {
        t: "BUILDING_GRANARY".into(),
        ..Default::default()
    }]);
    let granary = || Order {
        verb: Some("BUILDING_GRANARY".into()),
        pos: None,
        ..request()
    };
    let mut ledger = cooldown(&granary(), SETTLER, 191);
    let mut moves = HostMoveRefusals::default();
    let mut ours = Default::default();
    let mut orders = vec![granary()];
    assert_eq!(
        moves.suppress_same_turn_replays(&mut orders, &state, &mut ours),
        0
    );
    let (allowed, held, spared) =
        withhold_refused_orders_sparing(orders, &state, &mut ledger, |_, _| false);
    assert_eq!((allowed.len(), held.len(), spared), (1, 0, 0));
    state.frame += 1;
    let mut again = vec![granary()];
    assert_eq!(
        moves.suppress_same_turn_replays(&mut again, &state, &mut ours),
        1
    );
    assert!(again.is_empty());
}
