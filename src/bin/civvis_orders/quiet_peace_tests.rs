//! A quiet war is asked for peace every second turn, and a plain "no" does not
//! silence the asks after it.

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
fn a_quiet_war_is_asked_every_second_turn_once_it_is_eight_turns_old() {
    assert_eq!(
        sent(2, (50..64).map(|turn| board(turn, 0.0))),
        [50, 55, 58, 60, 62]
    );
}

#[test]
fn a_hit_or_lost_city_brings_the_five_turn_wait_back_for_four_turns() {
    // Hit on turn 61: the ask of 60 is followed at the full five turns, and
    // the two-turn window opens again behind it.
    let hit = |turn: u32| board(turn, if turn >= 61 { 40.0 } else { 0.0 });
    assert_eq!(sent(2, (50..70).map(hit)), [50, 55, 58, 60, 65, 67, 69]);
    // Standing damage is not a new hit, and healing is not one either.
    let healing = |turn: u32| board(turn, 90.0 - f64::from(turn));
    assert_eq!(sent(2, (50..61).map(healing)), [50, 55, 58, 60]);
    let lost = |turn: u32| {
        let mut state = board(turn, 0.0);
        if turn >= 61 {
            state.cities.clear();
        }
        state
    };
    assert_eq!(sent(2, (50..70).map(lost)), [50, 55, 58, 60, 65, 67, 69]);
}

#[test]
fn a_city_state_and_a_reloaded_game_keep_the_full_wait() {
    assert_eq!(
        sent(9, (50..66).map(|turn| board(turn, 0.0))),
        [50, 55, 60, 65]
    );
    // The save of turn 52 is loaded on turn 62: the watch starts again.
    let reloaded = (50..62).chain(52..64).map(|turn| board(turn, 0.0));
    assert_eq!(sent(2, reloaded), [50, 55, 58, 60, 52, 57, 60, 62]);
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
