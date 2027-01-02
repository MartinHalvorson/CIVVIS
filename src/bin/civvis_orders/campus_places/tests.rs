use super::*;
use civvis::game::{Game, GameOptions};
use serde_json::json;

/// A city with a Campus of three places where `seated` citizens sit.
fn state(frame: u32, seated: usize) -> StateSnapshot {
    let jobs = vec!["DISTRICT_SEOWON"; seated];
    serde_json::from_value(json!({
        "turn": 90, "frame": frame, "cities": [
            {"id": 65_537, "x": 10, "y": 8, "pop": 9, "specialists": jobs, "districts": [
                {"type": "DISTRICT_CITY_CENTER", "x": 10, "y": 8},
                {"type": "DISTRICT_SEOWON", "x": 11, "y": 7}
            ]}
        ]
    }))
    .unwrap()
}

/// The planned board wants `seats` citizens in the Campus of city 4.
fn planned(seats: usize) -> (Game, BTreeMap<i64, u32>) {
    let mut game = Game::new_with(GameOptions::new(1, 24, 16, 774_301, 120, 0));
    let wanted = BTreeMap::from([("campus".to_string(), seats)]);
    game.players[0].specialist_locks.insert(4, wanted);
    (game, BTreeMap::from([(65_537, 4)]))
}

fn sent(order: &Order) -> IssuedOrder {
    IssuedOrder {
        kind: order.kind.into(),
        subject: order.subject,
        verb: order.verb.clone(),
        pos: order.pos,
    }
}

#[test]
fn a_free_place_is_asked_for_once_a_turn() {
    let (game, ids) = planned(3);
    let orders = choose(&game, &ids, &state(0, 1));
    assert_eq!(orders.len(), 1);
    let order = &orders[0];
    assert_eq!((order.kind, order.subject), ("seat_citizen", Some(65_537)));
    assert_eq!(order.verb.as_deref(), Some("DISTRICT_SEOWON"));
    assert_eq!(order.pos, Some((11, 7)));
    // Later boards of the turn, and a Campus as full as it should be.
    assert!(choose(&game, &ids, &state(1, 1)).is_empty());
    assert!(choose(&game, &ids, &state(0, 3)).is_empty());
    // No Campus to sit in: a city the host has not named, or a pillaged district.
    assert!(choose(&game, &BTreeMap::new(), &state(0, 1)).is_empty());
    let mut raided = state(0, 1);
    raided.cities[0].districts[1].pillaged = true;
    assert!(choose(&game, &ids, &raided).is_empty());
    raided.cities[0].districts[1].pillaged = false;
    raided.cities[0].specialists = None;
    assert!(choose(&game, &ids, &raided).is_empty());
}

#[test]
fn the_next_board_shows_whether_the_citizen_sits_there() {
    let (game, ids) = planned(2);
    let order = sent(&choose(&game, &ids, &state(0, 1))[0]);
    let verdict = |after| verify(&order, &state(0, 1), &after);
    assert!(matches!(verdict(state(0, 2)), Verdict::Verified));
    assert!(matches!(verdict(state(0, 1)), Verdict::Failed(_)));
    let mut unread = state(0, 1);
    unread.cities[0].specialists = None;
    assert!(matches!(verdict(unread), Verdict::Unverifiable));
    let mut lost = state(0, 1);
    lost.cities.clear();
    assert!(matches!(verdict(lost), Verdict::Failed(_)));
}
