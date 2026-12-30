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

// The Courser reached Bogotá's ring after the host abandoned its queued attack.
const COURSER: i64 = 10_420_265;
const UNLANDED: &str = r#"{"kind":"queue_follow_up_unlanded","turn":87,"unit":10420265,"origin":[49,13],"want":[48,11],"next_verb":"ATTACK"}"#;

fn bogota() -> (Attacks, PendingOrders, mirror::StateSnapshot) {
    use mirror::{StateCity, StateRival, StateSnapshot, StateUnit};
    let before = StateSnapshot {
        turn: 87,
        units: vec![StateUnit {
            id: COURSER,
            kind: "UNIT_COURSER".into(),
            x: 49,
            y: 13,
            hp: 100.0,
            moves: 6.0,
            attacks_remaining: Some(1),
            activity: Some("awake".into()),
            ..Default::default()
        }],
        rivals: vec![StateRival {
            player: 0,
            at_war: true,
            cities: vec![StateCity {
                id: 65536,
                x: 48,
                y: 10,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut now = before.clone();
    now.frame = 1;
    let u = &mut now.units[0];
    (u.x, u.y, u.moves) = (48, 11, 2.0);
    let mut attacks = Attacks::default();
    let mut orders = vec![
        order(COURSER, "MOVE_TO", Some((48, 11))),
        order(COURSER, "ATTACK", Some((48, 10))),
    ];
    attacks.keep_once(&mut orders, 87, 0, one_attack);
    let issued = orders
        .into_iter()
        .map(|o| IssuedOrder {
            kind: o.kind.into(),
            subject: o.subject,
            verb: o.verb,
            pos: o.pos,
        })
        .collect();
    (
        attacks,
        PendingOrders {
            turn: 87,
            frame: 0,
            orders: issued,
            before,
        },
        now,
    )
}

fn reconcile(
    attacks: &mut Attacks,
    previous: &mut PendingOrders,
    now: &mirror::StateSnapshot,
    events: &str,
) -> DiscardedOrders {
    let path = std::env::temp_dir().join(format!(
        "civvis-queued-strike-{}-{:?}.jsonl",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(&path, format!("{{\"kind\":\"state\",\"turn\":87,\"frame\":0}}\n{events}\n{{\"kind\":\"state\",\"turn\":87,\"frame\":1}}\n")).unwrap();
    let mut canceled = DiscardedOrders::default();
    attacks.release_discarded(previous, now, &path, &mut canceled);
    std::fs::remove_file(path).unwrap();
    canceled
}

#[test]
fn discarded_city_attack_can_be_planned_and_proven_once_after_arrival() {
    let (mut attacks, mut previous, now) = bogota();
    let strike = previous.orders[1].clone();
    let mut canceled = reconcile(
        &mut attacks,
        &mut previous,
        &now,
        &format!("{{\"kind\":\"strike\",\"unit\":123,\"turn\":87}}\n{UNLANDED}"),
    );
    assert_eq!(previous.orders.len(), 1);
    assert_eq!(previous.orders[0].verb.as_deref(), Some("MOVE_TO"));
    let mut retry = vec![order(COURSER, "ATTACK", strike.pos)];
    assert!(attacks.keep_once(&mut retry, 87, 1, one_attack).is_empty());
    assert_eq!(retry.len(), 1);
    assert_eq!(attacks.keep_once(&mut retry, 87, 2, one_attack).len(), 1);
    let mut after = now.clone();
    after.turn += 1;
    let frames = [
        previous,
        PendingOrders {
            turn: 87,
            frame: 1,
            before: now,
            orders: vec![strike],
        },
    ];
    let answer = HostAnswer {
        after: &after,
        tiles: &mirror::Snapshot::default(),
        evidence: &[
            serde_json::json!({"kind":"combat","attacker":{"id":COURSER},"turn":87,"defender":{"x":48,"y":10}}),
        ],
        states: &[],
        arrivals: &Default::default(),
    };
    let mut checks: Vec<_> = judge_turn(&frames, &answer).into_iter().flatten().collect();
    assert_eq!(checks.len(), 2);
    canceled.append_untried(86, &mut checks);
    assert_eq!(checks.len(), 2);
    canceled.append_untried(87, &mut checks);
    canceled.append_untried(87, &mut checks);
    assert_eq!(checks.len(), 3);
    let strikes: Vec<_> = checks
        .iter()
        .filter(|c| c.order.verb.as_deref() == Some("ATTACK"))
        .collect();
    assert_eq!(strikes.len(), 2);
    assert_eq!(strikes[0].verdict, Verdict::Verified);
    assert_eq!(strikes[1].verdict, Verdict::Unverifiable);
    assert_eq!(strikes[1].order, strikes[0].order);
    assert_eq!(
        verdict_rows(87, &checks)
            .iter()
            .filter(|v| v.verb.as_deref() == Some("unit:ATTACK"))
            .count(),
        1
    );
}

#[test]
fn a_late_walk_alone_or_an_unrelated_receipt_never_reopens_a_strike() {
    for events in [
        String::new(),
        UNLANDED.replace("10420265", "123"),
        UNLANDED.replace("87", "86"),
        UNLANDED.replace("49,13", "49,12"),
        UNLANDED.replace("48,11", "49,11"),
        UNLANDED.replace("ATTACK", "RANGE_ATTACK"),
        UNLANDED.replace("queue_follow_up_unlanded", "move_noop"),
        format!("{UNLANDED}\n{{\"kind\":\"state\",\"turn\":87,\"frame\":0}}"),
        format!("{UNLANDED}\n{{\"kind\":\"strike\",\"unit\":10420265,\"turn\":87}}"),
        format!("{{\"kind\":\"combat\",\"attacker\":{{\"id\":10420265}},\"turn\":87}}\n{UNLANDED}"),
    ] {
        let (mut attacks, mut previous, now) = bogota();
        reconcile(&mut attacks, &mut previous, &now, &events);
        assert_eq!(previous.orders.len(), 2, "{events}");
        assert_eq!(attacks.sent.len(), 1, "{events}");
    }
}

#[test]
fn arrival_requires_the_same_ready_unit_and_hostile_city_on_the_next_frame() {
    for change in 0..13 {
        let (mut attacks, mut previous, mut now) = bogota();
        match change {
            0 => now.units[0].x = 49,
            1 => now.units[0].activity = Some("operation".into()),
            2 => now.units[0].moves = 0.0,
            3 => now.units[0].attacks_remaining = None,
            4 => now.units[0].attacks_remaining = Some(0),
            5 => now.units[0].queued_dest = Some((49, 11)),
            6 => now.rivals[0].at_war = false,
            7 => now.rivals[0].cities[0].id += 1,
            8 => now.rivals[0].player += 1,
            9 => now.frame += 1,
            10 => now.seat.local_player += 1,
            11 => previous.orders.reverse(),
            _ => previous.orders.push(previous.orders[0].clone()),
        }
        let original = previous.orders.clone();
        reconcile(&mut attacks, &mut previous, &now, UNLANDED);
        assert_eq!(original, previous.orders, "case {change}");
        assert_eq!(attacks.sent.len(), 1, "case {change}");
    }
    let (_, mut previous, now) = bogota();
    // A disabled attack filter never records a key or changes the verdict list.
    reconcile(&mut Attacks::default(), &mut previous, &now, UNLANDED);
    assert_eq!(previous.orders.len(), 2);
}

// The turn-183 submarine had three moves left. Its range was two, so
// attempting the second row alone from (6,33) could never hit (8,29).
const SUB: i64 = 5_898_249;
const STALLED: &str = r#"{"kind":"queue_follow_up_unlanded","turn":183,"unit":5898249,"unit_kind":"UNIT_NUCLEAR_SUBMARINE","activity":"awake","at":[6,33],"origin":[4,33],"want":[7,31],"next_verb":"RANGE_ATTACK","moves":3,"stalled":true,"cannot_land":false}"#;

fn submarine() -> Vec<Order> {
    vec![
        order(SUB, "MOVE_TO", Some((7, 31))),
        order(SUB, "RANGE_ATTACK", Some((8, 29))),
    ]
}

fn replan_shot(
    events: &str,
    alter: impl FnOnce(&mut Vec<PendingOrders>, &mut mirror::StateSnapshot),
) -> (usize, Vec<String>) {
    replan_shot_on(events, alter, |_, _, _| {})
}

fn replan_shot_on(
    events: &str,
    alter: impl FnOnce(&mut Vec<PendingOrders>, &mut mirror::StateSnapshot),
    retry: impl FnOnce(&HostMoveRefusals, &mirror::StateSnapshot, &mut Vec<Order>),
) -> (usize, Vec<String>) {
    let mut before = mirror::StateSnapshot {
        turn: 183,
        units: vec![mirror::StateUnit {
            id: SUB,
            kind: "UNIT_NUCLEAR_SUBMARINE".into(),
            class: Some("PROMOTION_CLASS_NAVAL_RAIDER".into()),
            x: 4,
            y: 33,
            moves: 5.0,
            range: Some(2),
            attacks_remaining: Some(1),
            activity: Some("awake".into()),
            ..Default::default()
        }],
        ..Default::default()
    };
    before.seat.order_queue = true;
    before.seat.local_player = 3;
    before.seat.players = 4;
    let mut now = before.clone();
    now.frame = 1;
    now.units[0].x = 6;
    now.units[0].moves = 3.0;
    let mut moves = HostMoveRefusals::default();
    let mut orders = submarine();
    let mut ours = Default::default();
    assert_eq!(
        moves.suppress_same_turn_replays(&mut orders, &before, &mut ours),
        0
    );
    let mut pending = vec![PendingOrders {
        turn: 183,
        frame: 0,
        before,
        orders: orders
            .into_iter()
            .map(|o| IssuedOrder {
                kind: o.kind.into(),
                subject: o.subject,
                verb: o.verb,
                pos: o.pos,
            })
            .collect(),
    }];
    alter(&mut pending, &mut now);
    let path = std::env::temp_dir().join(format!(
        "civvis-firing-move-{}-{:?}.jsonl",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(&path, format!("{{\"kind\":\"state\",\"turn\":183,\"frame\":0}}\n{events}\n{{\"kind\":\"state\",\"turn\":183,\"frame\":1}}\n")).unwrap();
    let original = pending.last().unwrap().orders.clone();
    let mut canceled = DiscardedOrders::default();
    moves.resume_firing_move(&mut pending, &now, &path, &mut canceled);
    let mut checks = Vec::new();
    canceled.append_untried(183, &mut checks);
    assert_eq!(
        pending.last().unwrap().orders.len() + checks.len(),
        original.len()
    );
    if let [shot] = checks.as_slice() {
        assert_eq!(shot.order, original[1]);
        assert_eq!(shot.verdict, Verdict::Unverifiable);
        let tally = verdict_rows(183, &checks);
        assert_eq!(tally.len(), 1);
        assert_eq!(
            tally[0].verb.as_deref(),
            Some("issued=1 verified=0 failed=0 unverifiable=1")
        );
    }
    std::fs::remove_file(path).unwrap();
    let mut replanned = submarine();
    retry(&moves, &now, &mut replanned);
    moves.suppress_same_turn_replays(&mut replanned, &now, &mut ours);
    (pending.last().unwrap().orders.len(), shown(&replanned))
}

#[test]
fn a_stopped_approach_needs_its_walk_before_the_planner_can_fire() {
    let (pending, sent) = replan_shot(STALLED, |_, _| {});
    assert_eq!(sent, shown(&submarine()));
    assert_eq!(pending, 1, "the canceled shot did not fire");
}

fn coast(plots: &[(i32, i32)]) -> mirror::Snapshot {
    mirror::Snapshot::from_chunks(&[mirror::TilesChunk {
        width: 60,
        height: 38,
        turn: 183,
        chunk: 1,
        plots: plots
            .iter()
            .map(|&(x, y)| {
                serde_json::from_value(serde_json::json!({"x":x,"y":y,"t":"TERRAIN_COAST"}))
                    .unwrap()
            })
            .collect(),
    }])
}

#[test]
fn a_stalled_ship_does_not_repeat_a_blind_approach_or_fire_from_out_of_range() {
    let fog = coast(&[(6, 33), (8, 29)]);
    let other = || order(SUB + 1, "FORTIFY", None);
    let (pending, sent) = replan_shot_on(
        STALLED,
        |_, _| {},
        |moves, now, orders| {
            orders.insert(1, other());
            assert_eq!(
                moves.hold_uncharted_retries(orders, now, &fog, offset_distance),
                1
            );
        },
    );
    assert_eq!(pending, 1);
    assert_eq!(sent, shown(&[other()]));
}

#[test]
fn a_stall_is_not_a_ban_on_the_plot_the_ship_or_a_first_attempt() {
    let fog = coast(&[(6, 33), (8, 29)]);
    let known = coast(&[(6, 33), (8, 29), (7, 31)]);
    let blank = coast(&[]);
    let (_, sent) = replan_shot_on(
        STALLED,
        |_, _| {},
        |moves, now, orders| {
            let first = HostMoveRefusals::default();
            assert_eq!(
                first.hold_uncharted_retries(orders, now, &fog, offset_distance),
                0
            );
            assert_eq!(
                moves.hold_uncharted_retries(orders, now, &blank, offset_distance),
                0
            );
            assert_eq!(
                moves.hold_uncharted_retries(orders, now, &known, offset_distance),
                0
            );
            // Map wrapping can put the target in range from here.
            assert_eq!(moves.hold_uncharted_retries(orders, now, &fog, |_, _| 2), 0);
            for change in 0..7 {
                let mut plan = submarine();
                let mut state = now.clone();
                match change {
                    0 => state.turn += 1,
                    1 => state.units[0].x += 1,
                    2 => plan[0].pos = Some((8, 31)),
                    3 => plan[1].pos = Some((8, 30)),
                    4 => plan.reverse(),
                    5 => plan.push(order(SUB, "MOVE_TO", Some((7, 31)))),
                    _ => plan.truncate(1),
                }
                let original = shown(&plan);
                assert_eq!(
                    moves.hold_uncharted_retries(&mut plan, &state, &fog, offset_distance),
                    0
                );
                assert_eq!(shown(&plan), original);
            }
        },
    );
    assert_eq!(sent, shown(&submarine()));
}

#[test]
fn the_wrong_receipt_or_an_unfinished_move_never_releases_the_walk() {
    for events in [
        String::new(),
        STALLED.replace("RANGE_ATTACK", "ATTACK"),
        STALLED.replace("awake", "operation"),
        STALLED.replace("SUBMARINE", "CARRIER"),
        STALLED.replace("\"moves\":3", "\"moves\":0"),
        STALLED.replace("[6,33]", "[5,33]"),
        STALLED.replace("[7,31]", "[7,32]"),
        STALLED.replace("true", "false"),
        STALLED.replace("false", "true"),
        format!("{STALLED}\n{STALLED}"),
        format!("{STALLED}\n{{\"kind\":\"strike\",\"turn\":183,\"unit\":5898249}}"),
    ] {
        assert_eq!(
            replan_shot(&events, |_, _| {}),
            (2, shown(&submarine()[1..]))
        );
    }
}

#[test]
fn only_a_new_order_from_the_same_ready_shooter_can_reopen_the_route() {
    let held = || (2, shown(&submarine()[1..]));
    for change in 0..10 {
        assert_eq!(
            replan_shot(STALLED, |pending, now| {
                let unit = &mut now.units[0];
                match change {
                    0 => now.seat.local_player = 1,
                    1 => now.frame += 1,
                    2 => now.seat.order_queue = false,
                    3 => unit.activity = Some("operation".into()),
                    4 => unit.queued_dest = Some((7, 31)),
                    5 => unit.moves = 0.0,
                    6 => unit.attacks_remaining = Some(0),
                    7 => unit.range = Some(4), // already in range
                    8 => unit.range = Some(1), // cannot shoot even after the walk
                    _ => pending[0].orders.swap(0, 1),
                }
            }),
            held(),
            "control {change}",
        );
    }
    // Even a second matching stall cannot release the same walk a third time.
    let again = replan_shot(STALLED, |pending, now| {
        now.frame = 2;
        pending[0].frame = 1;
        pending[0].before.frame = 1;
        let mut before = pending[0].before.clone();
        before.frame = 0;
        let orders = vec![pending[0].orders[0].clone()];
        pending.insert(
            0,
            PendingOrders {
                turn: 183,
                frame: 0,
                before,
                orders,
            },
        );
    });
    assert_eq!(again, held());
}
