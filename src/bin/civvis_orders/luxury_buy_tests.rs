//! `luxury-buy-asks`: a round asks as many sellers as the shortage wants.

use super::{append_luxury_buy_order, luxury_copies_to_happy, luxury_copies_wanted, Order};
use civvis::mirror::{StateCity, StateRival, StateSnapshot};

fn city(short: f64) -> StateCity {
    StateCity {
        amenities: 4.0,
        amenities_needed: 4.0 + short,
        ..StateCity::default()
    }
}

fn seller(player: usize, gold: f64, luxury: &str) -> StateRival {
    StateRival {
        player,
        gold,
        tradeable_luxuries: Some(vec![luxury.to_string()]),
        ..StateRival::default()
    }
}

/// Four peaceful sellers, three cities one Amenity short, the lane's turn.
fn board() -> StateSnapshot {
    StateSnapshot {
        turn: 100,
        gold: 200,
        gold_per_turn: Some(20.0),
        cities: vec![city(1.0), city(1.0), city(1.0)],
        luxury_counts: Some([("RESOURCE_SILK".to_string(), 1.0)].into()),
        rivals: vec![
            seller(1, 400.0, "RESOURCE_AMBER"),
            seller(2, 300.0, "RESOURCE_WINE"),
            seller(3, 200.0, "RESOURCE_JADE"),
            seller(4, 900.0, "RESOURCE_SILK"),
        ],
        ..StateSnapshot::default()
    }
}

#[test]
fn exact_quotes_keep_both_reserves_and_reject_bundles() {
    use super::luxury_bid;
    use civvis::game::DealItems;
    let mut s = board();
    s.gold = 88;
    s.gold_per_turn = Some(6.0);
    let bid = DealItems {
        gold: 26.0,
        gold_per_turn: 2.0,
        ..Default::default()
    };
    assert_eq!(luxury_bid(&s, &bid), Some((76, 26, 2)));
    let fractional = DealItems {
        gold_per_turn: 2.9,
        ..Default::default()
    };
    assert_eq!(luxury_bid(&s, &fractional), Some((72, 22, 2)));
    s.gold = 83;
    assert!(luxury_bid(&s, &fractional).is_none());
    s.gold = 88;
    for bad in [-1.0, f64::INFINITY, f64::NAN, 301.0] {
        assert!(luxury_bid(
            &s,
            &DealItems {
                gold: bad,
                ..bid.clone()
            }
        )
        .is_none());
        assert!(luxury_bid(
            &s,
            &DealItems {
                gold_per_turn: bad,
                ..bid.clone()
            }
        )
        .is_none());
    }
    assert!(luxury_bid(
        &s,
        &DealItems {
            open_borders: true,
            ..bid.clone()
        }
    )
    .is_none());
    assert!(luxury_bid(
        &s,
        &DealItems {
            diplomatic_favor: 1.0,
            ..bid.clone()
        }
    )
    .is_none());
    assert!(luxury_bid(&s, &DealItems::default()).is_none());
    s.gold -= 1;
    assert!(luxury_bid(&s, &bid).is_none());
    s.gold += 1;
    for income in [None, Some(5.99), Some(f64::NAN)] {
        s.gold_per_turn = income;
        assert!(luxury_bid(&s, &bid).is_none());
        assert_eq!(
            luxury_bid(
                &s,
                &DealItems {
                    gold_per_turn: 0.0,
                    ..bid.clone()
                }
            ),
            Some((26, 26, 0))
        );
    }
}

fn asked(state: &StateSnapshot, orders: &mut Vec<Order>) -> Vec<(i64, i32)> {
    let before = orders.len();
    append_luxury_buy_order(state, orders);
    orders[before..]
        .iter()
        .map(|order| (order.subject.unwrap(), order.pos.unwrap().0))
        .collect()
}

#[test]
fn a_copy_reaches_four_cities_and_the_worst_city_sets_the_floor() {
    let mut state = board();
    for (cities, copies) in [
        (vec![1.0, 1.0, 1.0, 1.0], 1),
        (vec![1.0; 5], 2),
        (vec![3.0, 0.0], 3),
        (vec![-2.0, 0.0], 0),
    ] {
        state.cities = cities.into_iter().map(city).collect();
        assert_eq!(luxury_copies_wanted(&state), copies);
    }
    // War Weariness below zero counts; a read that failed (-1 and -1) does not.
    let weary = |amenities, amenities_needed| StateCity {
        amenities,
        amenities_needed,
        ..StateCity::default()
    };
    state.cities = vec![weary(-2.0, 3.0), weary(-1.0, -1.0)];
    assert_eq!(luxury_copies_wanted(&state), 5);
}

#[test]
fn the_asks_follow_the_shortage_the_sellers_and_the_budget() {
    // One copy wanted, two asks. Seat 4 is the richest and sells only the
    // Silk we own.
    let mut state = board();
    assert_eq!(asked(&state, &mut Vec::new()), [(1, 150), (2, 150)]);
    // A city two short wants two copies: every seller, a third of the cap.
    state.cities[0] = city(2.0);
    assert_eq!(
        asked(&state, &mut Vec::new()),
        [(1, 100), (2, 100), (3, 100)]
    );
    // 10 a turn carries 150: one ask keeps it whole.
    state.gold_per_turn = Some(10.0);
    assert_eq!(asked(&state, &mut Vec::new()), [(1, 150)]);
}

#[test]
fn a_swap_on_the_slot_counts_and_a_busy_rival_is_passed_over() {
    let state = board();
    let order = |kind, seat, verb: &str| Order {
        kind,
        subject: Some(seat),
        verb: Some(verb.to_string()),
        pos: None,
    };
    let mut swap = vec![order("buy", 1, "LUXURY_ANY;RESOURCE_SILK=1")];
    assert_eq!(asked(&state, &mut swap), [(2, 165)]);
    for kind in ["friendship", "peace", "alliance", "aid_gift", "sell"] {
        let mut orders = vec![order(kind, 1, "X")];
        assert_eq!(asked(&state, &mut orders), [(2, 150), (3, 150)], "{kind}");
    }
}

#[test]
fn with_no_city_short_it_buys_on_until_every_city_is_happy() {
    let mut state = board();
    for (cities, copies) in [
        (vec![0.0], 3),
        (vec![0.0; 8], 6),
        (vec![-2.0, -3.0], 1),
        (vec![-3.0, -4.0], 0),
    ] {
        state.cities = cities.into_iter().map(city).collect();
        assert_eq!(luxury_copies_to_happy(&state), copies);
    }
    assert!(asked(&state, &mut Vec::new()).is_empty(), "all Happy");

    // One Amenity under Happy: one copy, two asks, each at the small price.
    state.cities = vec![city(-2.0), city(-3.0)];
    assert_eq!(asked(&state, &mut Vec::new()), [(1, 75), (2, 75)]);
    // Three copies wanted: every seller of a kind we lack.
    state.cities[0] = city(0.0);
    assert_eq!(asked(&state, &mut Vec::new()), [(1, 75), (2, 75), (3, 75)]);
    // The same reserve, turn and income floor as a shortage.
    let holds: [fn(&mut StateSnapshot); 3] = [
        |state| state.gold = 59,
        |state| state.turn = 101,
        |state| state.gold_per_turn = Some(5.0),
    ];
    for change in holds {
        let mut held = state.clone();
        change(&mut held);
        assert!(asked(&held, &mut Vec::new()).is_empty());
    }
    // A city short again: the shortage's own price.
    state.cities[0] = city(1.0);
    assert_eq!(asked(&state, &mut Vec::new()), [(1, 150), (2, 150)]);
}
