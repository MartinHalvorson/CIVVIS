//! A build bought in a later frame of a turn leaves the city with an empty queue, and the
//! next build goes out in the same answer. It was dropped as a second request until
//! 2027-01-02, and the city stood idle.

use super::*;
use civvis::mirror::{StateCity, StateSnapshot};
use std::collections::BTreeMap;

const CITY: i64 = 720906;
const LIBRARY: &str = "BUILDING_LIBRARY";
const BANK: &str = "BUILDING_BANK";

fn state(frame: u32, producing: Option<&str>) -> StateSnapshot {
    StateSnapshot {
        turn: 126,
        frame,
        gold: 900,
        cities: vec![StateCity {
            id: CITY,
            producing: producing.map(str::to_string),
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    }
}

fn order(kind: &'static str, verb: &str) -> Order {
    Order {
        kind,
        subject: Some(CITY),
        verb: Some(verb.to_string()),
        pos: None,
    }
}

/// One turn: what each answer asked for, and what of it went out.
#[derive(Default)]
struct Turn {
    refusals: HostMoveRefusals,
    ours: BTreeMap<i64, String>,
}

impl Turn {
    fn sends(&mut self, state: &StateSnapshot, asked: &[(&'static str, &str)]) -> Vec<String> {
        let mut orders: Vec<_> = asked.iter().map(|(kind, verb)| order(kind, verb)).collect();
        self.refusals
            .suppress_same_turn_replays(&mut orders, state, &mut self.ours);
        orders
            .iter()
            .map(|order| format!("{} {}", order.kind, order.verb.as_deref().unwrap()))
            .collect()
    }

    fn ours(&self) -> Option<&str> {
        self.ours.get(&CITY).map(String::as_str)
    }
}

#[test]
fn a_bought_build_is_followed_by_the_next_one() {
    for purchase in ["purchase", "purchase_faith"] {
        for bought in [LIBRARY, "DISTRICT_CAMPUS"] {
            let mut turn = Turn::default();
            turn.sends(&state(0, None), &[("produce", bought)]);
            let asked = [(purchase, bought), ("produce", BANK)];
            let sent = turn.sends(&state(1, Some(bought)), &asked);
            assert_eq!(
                sent,
                [format!("{purchase} {bought}"), format!("produce {BANK}")]
            );
            assert_eq!(turn.ours(), Some(BANK));
            // The next board can still be the old one. The new build stands.
            for again in [BANK, LIBRARY, "BUILDING_ARENA"] {
                let sent = turn.sends(&state(2, Some(bought)), &[("produce", again)]);
                assert!(sent.is_empty(), "{sent:?}");
                assert_eq!(turn.ours(), Some(BANK));
            }
        }
    }
}

#[test]
fn a_later_look_can_fill_the_queue_that_a_purchase_emptied() {
    for (asked, bought) in [(0, 1), (0, 0)] {
        let mut turn = Turn::default();
        let mut first = vec![("produce", LIBRARY)];
        if bought == asked {
            first.push(("purchase", LIBRARY));
        }
        turn.sends(&state(asked, None), &first);
        if bought > asked {
            turn.sends(&state(bought, Some(LIBRARY)), &[("purchase", LIBRARY)]);
        }
        // Still there: the purchase was refused, or has yet to be carried out.
        let board = state(2, Some(LIBRARY));
        assert!(turn.sends(&board, &[("produce", BANK)]).is_empty());
        assert_eq!(turn.ours(), Some(LIBRARY));
        let sent = turn.sends(&state(3, None), &[("produce", BANK)]);
        assert_eq!(sent, [format!("produce {BANK}")]);
        assert_eq!(turn.ours(), Some(BANK));
    }
}

#[test]
fn a_purchase_that_leaves_the_queue_alone_changes_nothing() {
    for (asked, bought) in [
        // Civ VI goes on with a unit of which another one was bought.
        ("UNIT_BUILDER", "UNIT_BUILDER"),
        (LIBRARY, "BUILDING_MONUMENT"),
    ] {
        let mut turn = Turn::default();
        turn.sends(&state(0, None), &[("produce", asked)]);
        let answer = [("purchase", bought), ("produce", BANK)];
        let sent = turn.sends(&state(1, Some(asked)), &answer);
        assert_eq!(sent, [format!("purchase {bought}")]);
        assert_eq!(turn.ours(), Some(asked));
    }
}

#[test]
fn a_purchase_that_will_not_be_sent_ends_no_build() {
    let mut turn = Turn::default();
    turn.sends(&state(0, None), &[("produce", LIBRARY)]);
    // With `purchases-and-founds-go-once-a-turn` a later frame that still shows the Gold
    // of the last purchase buys nothing.
    let mut first = vec![order("purchase", "UNIT_BUILDER")];
    turn.refusals
        .purchases_and_founds
        .keep(&mut first, &state(0, None));
    let answer = [("purchase", LIBRARY), ("produce", BANK)];
    let sent = turn.sends(&state(1, Some(LIBRARY)), &answer);
    assert_eq!(sent, [format!("purchase {LIBRARY}")]);
    let mut paid = state(1, Some(LIBRARY));
    paid.gold = 400;
    assert_eq!(turn.sends(&paid, &answer).len(), 2);
}

#[test]
fn the_next_turn_starts_anew() {
    let mut turn = Turn::default();
    let answer = [("produce", LIBRARY), ("purchase", LIBRARY)];
    turn.sends(&state(0, None), &answer);
    let mut next = state(0, Some(LIBRARY));
    next.turn = 127;
    assert_eq!(turn.sends(&next, &[("produce", LIBRARY)]).len(), 1);
    next.frame = 1;
    assert!(turn.sends(&next, &[("produce", BANK)]).is_empty());
}
