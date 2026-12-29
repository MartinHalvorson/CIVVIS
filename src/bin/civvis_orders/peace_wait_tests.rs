//! A major at war is asked for peace every turn, whatever happens to our
//! cities, and a plain "no" does not silence the asks after it.

use super::*;
use civvis::mirror::{StateCity, StateMinor, StateRival, StateSnapshot};

fn board(turn: u32, wall_damage: f64) -> StateSnapshot {
    StateSnapshot {
        turn,
        rivals: vec![StateRival {
            player: 2,
            at_war: true,
            ..StateRival::default()
        }],
        minors: vec![StateMinor {
            player: 9,
            at_war: true,
            ..StateMinor::default()
        }],
        cities: vec![StateCity {
            x: 4,
            y: 7,
            wall_damage,
            ..StateCity::default()
        }],
        ..StateSnapshot::default()
    }
}

fn peace(target: i64) -> Order {
    Order {
        kind: "peace",
        subject: Some(target),
        verb: Some("MAKE_PEACE".to_string()),
        pos: None,
    }
}

/// The turns on which an ask to `target` goes out, asked for every turn.
fn sent(target: i64, boards: impl Iterator<Item = StateSnapshot>) -> Vec<u32> {
    let mut retries = HostPeaceRetries::default();
    boards
        .filter_map(|state| {
            let (orders, _) = defer_host_peace_retries(vec![peace(target)], &state, &mut retries);
            (!orders.is_empty()).then_some(state.turn)
        })
        .collect()
}

#[test]
fn a_major_is_asked_every_turn_with_or_without_a_city_under_attack() {
    let every_turn: Vec<u32> = (50..64).collect();
    assert_eq!(sent(2, (50..64).map(|turn| board(turn, 0.0))), every_turn);
    let hit_every_turn = |turn: u32| board(turn, f64::from(turn));
    assert_eq!(sent(2, (50..64).map(hit_every_turn)), every_turn);
}

#[test]
fn a_major_is_asked_once_in_a_turn_of_many_frames() {
    let frames = (50..53)
        .flat_map(|turn| [turn; 3])
        .map(|turn| board(turn, 0.0));
    assert_eq!(sent(2, frames), [50, 51, 52]);
}

/// Two enemies wait for one leader screen. The one that went unheard is asked
/// first the next turn, and orders of other kinds keep their places.
#[test]
fn the_enemy_that_went_unheard_is_asked_first_the_next_turn() {
    let mut retries = HostPeaceRetries::default();
    let mut ask = |turn: u32, unheard: &[i64]| -> Vec<Option<i64>> {
        let mut state = board(turn, 0.0);
        state.rivals = [2, 3, 4]
            .map(|player| StateRival {
                player,
                at_war: true,
                ..StateRival::default()
            })
            .into();
        let visit = Order {
            kind: "delegation",
            ..peace(9)
        };
        let batch = vec![visit, peace(2), peace(3), peace(4)];
        let (orders, _) = defer_host_peace_retries(batch, &state, &mut retries);
        assert_eq!(orders[0].kind, "delegation");
        let verdicts: Vec<Order> = unheard
            .iter()
            .map(|&target| Order {
                kind: "order_failed",
                verb: Some(format!("MAKE_PEACE:{PEACE_NOT_ASKED}")),
                ..peace(target)
            })
            .collect();
        retries.forget_unasked(&verdicts);
        orders[1..].iter().map(|order| order.subject).collect()
    };
    assert_eq!(ask(60, &[3, 4]), [Some(2), Some(3), Some(4)]);
    assert_eq!(ask(61, &[4]), [Some(3), Some(4), Some(2)]);
    assert_eq!(ask(62, &[]), [Some(4), Some(2), Some(3)]);
}

#[test]
fn a_city_state_and_a_hotseat_table_keep_the_mods_five_turns() {
    let five = [50, 55, 60, 65];
    assert_eq!(sent(9, (50..66).map(|turn| board(turn, 0.0))), five);
    let hotseat = |turn: u32| StateSnapshot {
        deals: Some(serde_json::json!({})),
        ..board(turn, 0.0)
    };
    assert_eq!(sent(2, (50..66).map(hotseat)), five);
}

#[test]
fn a_reloaded_game_is_asked_at_once() {
    // The save of turn 52 is loaded on turn 55.
    let reloaded = (50..55).chain(52..56).map(|turn| board(turn, 0.0));
    assert_eq!(sent(2, reloaded), [50, 51, 52, 53, 54, 52, 53, 54, 55]);
}

#[test]
fn a_plain_no_never_silences_the_next_ask_but_silence_does() {
    let order = |reason: &str| {
        (
            OrderCheck {
                order: IssuedOrder {
                    kind: "peace".to_string(),
                    subject: Some(2),
                    verb: Some("MAKE_PEACE".to_string()),
                    pos: None,
                },
                verdict: Verdict::Failed(reason.to_string()),
            },
            reason.to_string(),
        )
    };
    for (reason, goes_out) in [("peace_declined", true), ("no_peace_response", false)] {
        let mut refusals = HostOrderRefusals::default();
        for turn in [60, 62, 64] {
            refusals.observe(&[order(reason).0], turn);
        }
        let (allowed, withheld, spared) = withhold_refused_orders_sparing(
            vec![peace(2)],
            &board(66, 0.0),
            &mut refusals,
            declined_peace_is_paced_elsewhere,
        );
        assert_eq!(allowed.len() == 1, goes_out, "{reason}");
        assert_eq!(
            (withheld.is_empty(), spared),
            (goes_out, usize::from(goes_out))
        );
    }
}
