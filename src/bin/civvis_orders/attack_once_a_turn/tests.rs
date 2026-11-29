//! `attack-goes-once-a-turn`: the frames copy `open3-fortify` seat p2 turn 27
//! (`decisions.jsonl`:52-54): Warrior 393218 at (60,13) sent `ATTACK (59,13)`
//! in frames 0, 1 and 2 while a Settler walked, and both later boards showed
//! the Warrior with its whole movement and one attack left. Each case keeps an
//! order beside the one it drops, so a rule that dropped everything, or
//! nothing, fails it.

use super::*;

fn order(subject: i64, verb: &str, pos: Option<(i32, i32)>) -> Order {
    Order {
        kind: "unit",
        subject: Some(subject),
        verb: Some(verb.to_string()),
        pos,
    }
}

fn shown(orders: &[Order]) -> Vec<String> {
    orders
        .iter()
        .map(|order| {
            format!(
                "{}:{}:{:?}:{:?}",
                order.kind,
                order.verb.as_deref().unwrap_or("-"),
                order.subject,
                order.pos
            )
        })
        .collect()
}

/// One attack left for every unit, as both later boards of p2 turn 27 read.
fn one_attack(_unit: i64) -> Option<i32> {
    Some(1)
}

/// A frame of p2 turn 27: the Warrior's ATTACK and, in frame 0, the
/// Settler's walk.
fn p2_turn_27_frame(frame: u32) -> Vec<Order> {
    let mut orders = vec![order(393_218, "ATTACK", Some((59, 13)))];
    if frame == 0 {
        orders.push(order(458_755, "MOVE_TO", Some((58, 13))));
    }
    orders
}

#[test]
fn the_strike_frames_do_not_send_the_same_attack_again() {
    let mut attacks = Attacks::default();
    let mut first = p2_turn_27_frame(0);
    assert!(attacks.keep_once(&mut first, 27, 0, one_attack).is_empty());
    assert_eq!(
        first.len(),
        2,
        "frame 0 sends everything: {:?}",
        shown(&first)
    );
    for frame in [1, 2] {
        let mut again = p2_turn_27_frame(frame);
        again.push(order(131_073, "MOVE_TO", Some((60, 12))));
        let dropped = attacks.keep_once(&mut again, 27, frame, one_attack);
        assert_eq!(dropped, vec!["393218@59,13".to_string()], "frame {frame}");
        assert_eq!(
            shown(&again),
            vec!["unit:MOVE_TO:Some(131073):Some((60, 12))".to_string()],
            "frame {frame} keeps the other unit's walk"
        );
    }
}

#[test]
fn a_new_turn_attacks_again() {
    let mut attacks = Attacks::default();
    let mut first = p2_turn_27_frame(0);
    attacks.keep_once(&mut first, 27, 0, one_attack);
    let mut next = p2_turn_27_frame(1);
    assert!(attacks.keep_once(&mut next, 28, 1, one_attack).is_empty());
    assert_eq!(next.len(), 1, "turn 28 sends the ATTACK");
}

/// Another target for the same unit, another unit at the same target, a
/// ranged shot, a capture and a move are new orders on a later frame.
#[test]
fn only_the_same_unit_at_the_same_plot_is_dropped() {
    let mut attacks = Attacks::default();
    let frame = || {
        vec![
            order(7, "ATTACK", Some((3, 5))),
            order(8, "RANGE_ATTACK", Some((3, 5))),
            order(9, "CAPTURE", Some((4, 4))),
            order(10, "MOVE_TO", Some((2, 2))),
        ]
    };
    let mut first = frame();
    attacks.keep_once(&mut first, 9, 0, one_attack);
    let mut second = frame();
    second.push(order(7, "ATTACK", Some((3, 6))));
    second.push(order(11, "ATTACK", Some((3, 5))));
    let dropped = attacks.keep_once(&mut second, 9, 1, one_attack);
    assert_eq!(dropped, vec!["7@3,5".to_string()]);
    assert_eq!(
        shown(&second),
        vec![
            "unit:RANGE_ATTACK:Some(8):Some((3, 5))".to_string(),
            "unit:CAPTURE:Some(9):Some((4, 4))".to_string(),
            "unit:MOVE_TO:Some(10):Some((2, 2))".to_string(),
            "unit:ATTACK:Some(7):Some((3, 6))".to_string(),
            "unit:ATTACK:Some(11):Some((3, 5))".to_string(),
        ]
    );
}

/// A unit the board shows with a second attack (a promotion's
/// `MODIFIER_UNIT_ADJUST_NUM_ATTACKS`) may strike the same plot again; one
/// with one attack left, none left or no reading may not.
#[test]
fn a_unit_with_a_second_attack_keeps_its_repeat() {
    let mut attacks = Attacks::default();
    let frame = || {
        vec![
            order(1, "ATTACK", Some((5, 5))),
            order(2, "ATTACK", Some((6, 6))),
            order(3, "ATTACK", Some((7, 7))),
            order(4, "ATTACK", Some((8, 8))),
        ]
    };
    let left = |unit: i64| match unit {
        1 => Some(2),
        2 => Some(1),
        3 => Some(0),
        _ => None,
    };
    let mut first = frame();
    attacks.keep_once(&mut first, 40, 0, left);
    let mut second = frame();
    let dropped = attacks.keep_once(&mut second, 40, 1, left);
    assert_eq!(
        dropped,
        vec![
            "2@6,6".to_string(),
            "3@7,7".to_string(),
            "4@8,8".to_string()
        ]
    );
    assert_eq!(
        shown(&second),
        vec!["unit:ATTACK:Some(1):Some((5, 5))".to_string()]
    );
}

/// A frame the mod asks again is the same frame: its ATTACK goes again,
/// and the next frame's repeat is still dropped.
#[test]
fn a_frame_asked_twice_sends_its_attack_both_times() {
    let mut attacks = Attacks::default();
    for frame in [0, 0, 1, 1] {
        let mut asked = vec![order(5, "ATTACK", Some((frame as i32, 9)))];
        assert!(
            attacks
                .keep_once(&mut asked, 12, frame, one_attack)
                .is_empty(),
            "frame {frame}"
        );
        assert_eq!(asked.len(), 1, "frame {frame}");
    }
    let mut later = vec![order(5, "ATTACK", Some((0, 9)))];
    assert_eq!(
        attacks.keep_once(&mut later, 12, 2, one_attack),
        vec!["5@0,9".to_string()]
    );
    assert!(later.is_empty());
}
