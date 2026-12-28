use super::*;
use civvis::mirror::{Snapshot, StateSnapshot, StateUnit};
use serde_json::json;

/// Slinger 589824 of `single-20261224T100309Z-p1` shot at (20, 9) on turn 6:
/// the host took the shot, the target lost health, and no fight was reported.
fn shot() -> IssuedOrder {
    IssuedOrder {
        kind: "unit".into(),
        subject: Some(589_824),
        verb: Some("RANGE_ATTACK".into()),
        pos: Some((20, 9)),
    }
}

fn board(turn: u32, target_hp: f64) -> StateSnapshot {
    let unit = |id, player, kind: &str, x, y, hp| StateUnit {
        id,
        player,
        kind: kind.into(),
        x,
        y,
        hp,
        ..StateUnit::default()
    };
    StateSnapshot {
        turn,
        units: vec![unit(589_824, 1, "UNIT_SLINGER", 19, 9, 100.0)],
        hostiles: vec![unit(900, 63, "UNIT_WARRIOR", 20, 9, target_hp)],
        ..StateSnapshot::default()
    }
}

fn sent() -> serde_json::Value {
    json!({"kind":"strike","turn":6,"unit":589_824,"verb":"RANGE_ATTACK","x":20,"y":9})
}

fn own_move(turn: u32, visible: bool) -> serde_json::Value {
    json!({"kind":"host_move","turn":turn,"unit":589_824,"unit_kind":"UNIT_SLINGER",
        "from_x":19,"from_y":10,"x":19,"y":9,"locally_visible":visible})
}

fn verdict(target_hp: f64, evidence: &[serde_json::Value]) -> Verdict {
    verify_order(
        &shot(),
        6,
        &board(6, 100.0),
        &board(7, target_hp),
        &Snapshot::from_chunks(&[]),
        evidence,
    )
}

fn failed(why: &str) -> Verdict {
    Verdict::Failed(why.into())
}

#[test]
fn a_fight_out_of_view_is_no_failure() {
    assert_eq!(
        verdict(62.0, &[own_move(6, false), sent()]),
        Verdict::Unverifiable
    );
}

fn rival_shot() -> serde_json::Value {
    let mut strike = sent();
    strike["solo_rival"] = json!(true);
    strike
}

#[test]
fn a_single_player_rival_can_fire_without_a_fight_on_the_persons_screen() {
    let strike = rival_shot();
    // A stationary siege has no movement callback. A visible move elsewhere
    // on the map also says nothing about this shot.
    for mut events in [vec![], vec![own_move(6, true)]] {
        events.push(strike.clone());
        assert_eq!(verdict(62.0, &events), Verdict::Unverifiable);
        assert_eq!(verdict(100.0, &events), failed("target_unharmed"));
        events.push(json!({"kind":"war_refused","turn":6,"unit":589_824,"x":20,"y":9}));
        assert_eq!(verdict(62.0, &events), failed("would_declare_war"));
    }
    for (key, other) in [
        ("solo_rival", json!("true")),
        ("solo_rival", json!(false)),
        ("kind", json!("move")),
        ("turn", json!(5)),
        ("unit", json!(7)),
        ("verb", json!("ATTACK")),
        ("x", json!(19)),
        ("y", json!(8)),
    ] {
        let mut wrong = strike.clone();
        wrong[key] = other;
        assert_eq!(verdict(62.0, &[sent(), wrong]), failed("attacker_unproven"));
    }
}

#[test]
fn a_seat_that_sees_its_fights_still_needs_the_record() {
    let unproven = failed("attacker_unproven");
    assert_eq!(verdict(62.0, &[sent()]), unproven);
    assert_eq!(verdict(62.0, &[own_move(6, true), sent()]), unproven);
    // Another turn's sight says nothing about this one's.
    assert_eq!(verdict(62.0, &[own_move(5, false), sent()]), unproven);
}

#[test]
fn an_attack_that_never_went_out_or_did_nothing_still_fails() {
    let unseen = own_move(6, false);
    assert_eq!(
        verdict(62.0, std::slice::from_ref(&unseen)),
        failed("attacker_unproven")
    );
    for (key, other) in [
        ("unit", json!(7)),
        ("verb", json!("ATTACK")),
        ("x", json!(21)),
        ("y", json!(8)),
        ("turn", json!(5)),
    ] {
        let mut another = sent();
        another[key] = other;
        assert_eq!(
            verdict(62.0, &[unseen.clone(), another]),
            failed("attacker_unproven"),
            "a strike with another {key} is not this one"
        );
    }
    assert_eq!(
        verdict(100.0, &[unseen.clone(), sent()]),
        failed("target_unharmed")
    );
    let refused = json!({"kind":"war_refused","turn":6,"unit":589_824,"x":20,"y":9});
    assert_eq!(
        verdict(62.0, &[unseen, sent(), refused]),
        failed("would_declare_war")
    );
}

#[test]
fn a_siege_out_of_view_is_never_held_back() {
    let siege = |evidence: &[serde_json::Value]| {
        let mut refusals = HostOrderRefusals::default();
        let check = OrderCheck {
            order: shot(),
            verdict: verdict(62.0, evidence),
        };
        for turn in 6..12 {
            refusals.observe(std::slice::from_ref(&check), turn);
        }
        refusals
    };
    assert!(siege(&[own_move(6, false), sent()]).seen.is_empty());
    assert!(siege(&[rival_shot()]).seen.is_empty());
    assert_eq!(siege(&[sent()]).seen.len(), 1);
}

#[test]
fn a_guru_can_heal_before_the_apostles_attack_is_checked() {
    let mut attack = shot();
    attack.verb = Some("ATTACK".into());
    let mut before = board(6, 100.0);
    before.frame = 1;
    before.units[0].kind = "UNIT_APOSTLE".into();
    before.units[0].attacks_remaining = Some(1);
    let mut guru = before.hostiles.pop().unwrap();
    guru.kind = "UNIT_GURU".into();
    // The rival, not each of its units, carries the owner in the export.
    guru.player = -1;
    before.rivals.push(civvis::mirror::StateRival {
        player: 2,
        units: vec![guru],
        ..Default::default()
    });
    let mut during = before.clone();
    during.frame = 2;
    during.units[0].hp = 80.0;
    during.units[0].attacks_remaining = Some(0);
    during.rivals[0].units[0].hp = 68.0;
    let mut after = before.clone();
    after.turn = 7;
    after.frame = 0;
    let mut strike = sent();
    strike["verb"] = json!("ATTACK");
    let mut unseen = own_move(6, false);
    unseen["unit_kind"] = json!("UNIT_APOSTLE");
    let evidence = [unseen, strike];
    let check = |frames: &[StateSnapshot], events: &[serde_json::Value]| {
        verify_order_later(
            &attack,
            6,
            &before,
            &after,
            &Snapshot::from_chunks(&[]),
            events,
            Later {
                states: frames,
                ..Default::default()
            },
        )
    };
    let states = std::slice::from_ref(&during);
    assert_eq!(check(states, &evidence), Verdict::Unverifiable);
    let miss = failed("target_unharmed");
    assert_eq!(check(&[], &evidence), miss);
    assert_eq!(check(states, &evidence[..1]), miss);
    assert_eq!(check(states, &evidence[1..]), miss);
    let mut refused = evidence.to_vec();
    refused.push(json!({"kind":"war_refused","turn":6,"unit":589_824,"x":20,"y":9}));
    assert_eq!(check(states, &refused), failed("would_declare_war"));

    // Neither an unrelated fight nor a board from another frame will do.
    let unrelated = |change: fn(&mut StateSnapshot)| {
        let mut other = during.clone();
        change(&mut other);
        assert_eq!(check(&[other], &evidence), miss);
    };
    unrelated(|s| s.turn += 1);
    unrelated(|s| s.frame -= 1);
    unrelated(|s| s.frame += 1);
    unrelated(|s| s.seat.local_player += 1);
    unrelated(|s| s.units[0].attacks_remaining = None);
    unrelated(|s| s.units[0].attacks_remaining = Some(1));
    unrelated(|s| s.units[0].hp = 100.0);
    unrelated(|s| s.units[0].id += 1);
    unrelated(|s| s.rivals[0].player += 1);
    unrelated(|s| s.rivals[0].units[0].hp = 100.0);
    unrelated(|s| s.rivals[0].units[0].id += 1);
    unrelated(|s| s.rivals[0].units[0].x += 1);
    unrelated(|s| s.rivals[0].units.clear());
}

#[test]
fn a_promotion_can_hide_an_offscreen_crossbow_hit() {
    // Rome's Heavy Chariot, T70. PROMOTION_CHARGE took it from 42 to
    // 92 before the Crossbowman's next turn.
    let before: StateSnapshot = serde_json::from_value(json!({
        "turn":70, "seat":{"local_player":3},
        "units":[{"id":1_507_343,"kind":"UNIT_CROSSBOWMAN","x":13,"y":13,
                  "hp":100,"attacks_remaining":1}],
        "rivals":[{"player":1,"at_war":true,"units":[
            {"id":1_966_083,"kind":"UNIT_HEAVY_CHARIOT","x":13,"y":11,"hp":84}
        ]}]
    }))
    .unwrap();
    let mut during = before.clone();
    during.frame = 1;
    during.units[0].attacks_remaining = Some(0);
    during.rivals[0].units[0].hp = 42.0;
    let mut after = before.clone();
    after.turn += 1;
    after.rivals[0].units[0].hp = 92.0;
    let order = IssuedOrder {
        subject: Some(1_507_343),
        pos: Some((13, 11)),
        ..shot()
    };
    let evidence = [
        own_move(70, false),
        json!({"kind":"strike","turn":70,"unit":1_507_343,"verb":"RANGE_ATTACK","x":13,"y":11}),
    ];
    let check = |states: &[StateSnapshot], events: &[serde_json::Value], orders: &[IssuedOrder]| {
        verify_order_later(
            &order,
            70,
            &before,
            &after,
            &Snapshot::from_chunks(&[]),
            events,
            Later {
                states,
                same_turn_orders: orders,
                ..Default::default()
            },
        )
    };
    let states = std::slice::from_ref(&during);
    let orders = std::slice::from_ref(&order);
    let observed = check(states, &evidence, orders);
    assert_eq!(observed, Verdict::Unverifiable);
    let miss = failed("target_unharmed");
    assert_eq!(check(&[], &evidence, orders), miss);
    assert_eq!(check(states, &evidence, &[]), miss);
    assert_eq!(
        check(&[during.clone(), during.clone()], &evidence, orders),
        miss
    );
    assert_eq!(check(states, &evidence[..1], orders), miss);
    assert_eq!(check(states, &evidence[1..], orders), miss);
    let unrelated = |change: fn(&mut StateSnapshot)| {
        let mut other = during.clone();
        change(&mut other);
        assert_eq!(check(&[other], &evidence, orders), miss);
    };
    unrelated(|s| s.frame += 1);
    unrelated(|s| s.turn += 1);
    unrelated(|s| s.seat.local_player += 1);
    unrelated(|s| s.units[0].attacks_remaining = Some(1));
    unrelated(|s| s.units[0].attacks_remaining = None);
    unrelated(|s| s.units[0].kind = "UNIT_ARCHER".into());
    unrelated(|s| s.units[0].x += 1);
    unrelated(|s| s.rivals[0].at_war = false);
    unrelated(|s| s.rivals[0].units[0].hp = 84.0);
    unrelated(|s| s.rivals[0].units[0].hp = 0.0);
    unrelated(|s| s.rivals[0].units[0].id += 1);
    unrelated(|s| s.rivals[0].units[0].kind = "UNIT_WARRIOR".into());
    unrelated(|s| s.rivals[0].units[0].y += 1);
    unrelated(|s| s.rivals[0].units.clear());
    unrelated(|s| {
        // The injured namesake belongs to a third player.
        let mut other = s.rivals[0].clone();
        other.player = 2;
        s.rivals[0].units[0].hp = 84.0;
        s.rivals[0].units[0].x += 1;
        s.rivals.push(other);
    });
    for other in [
        order.clone(),
        IssuedOrder {
            subject: Some(9),
            ..order.clone()
        },
        IssuedOrder {
            pos: Some((14, 11)),
            ..order.clone()
        },
        IssuedOrder {
            kind: "city_strike".into(),
            subject: Some(3),
            verb: None,
            pos: order.pos,
        },
    ] {
        assert_eq!(check(states, &evidence, &[order.clone(), other]), miss);
    }
    let extra = |event| {
        check(
            states,
            &[evidence[0].clone(), evidence[1].clone(), event],
            orders,
        )
    };
    assert_eq!(extra(evidence[1].clone()), miss);
    assert_eq!(
        extra(json!({"kind":"order_refused","turn":70,"unit":1_507_343,"verb":"RANGE_ATTACK"})),
        miss
    );
    assert_eq!(
        extra(json!({"kind":"range_attack_refused","turn":70,"unit":1_507_343,"x":13,"y":11})),
        failed("host_refused_strike")
    );
    let mut refusals = HostOrderRefusals::default();
    for t in 70..70 + ORDER_REFUSAL_STRIKES {
        refusals.observe(
            &[OrderCheck {
                order: order.clone(),
                verdict: observed.clone(),
            }],
            t,
        );
    }
    assert!(refusals.seen.is_empty());
}

#[test]
fn the_log_reader_keeps_one_sign_a_turn() {
    let file =
        std::env::temp_dir().join(format!("civvis-unseen-fights-{}.jsonl", std::process::id()));
    let log: String = [
        json!({"kind":"seat","local_player":1,"players":6}),
        own_move(6, true),
        own_move(6, false),
        own_move(6, false),
        sent(),
        own_move(7, false),
        own_move(8, false),
    ]
    .iter()
    .map(|event| format!("{event}\n"))
    .collect();
    std::fs::write(&file, log).unwrap();
    let (evidence, _, _) = ledger_evidence_and_states(&file, &[6, 7], ReceiptNeeds::default());
    std::fs::remove_file(&file).unwrap();
    assert_eq!(evidence, [own_move(6, false), sent(), own_move(7, false)]);
}

// single-20261225T185725Z-p4, turn 106. Dumbarton lost one city and
// fifteen wall HP. Only the second of the Bombard's two requests failed.
fn twice_at_the_city(evidence: &[serde_json::Value]) -> Vec<Verdict> {
    let mut before = StateSnapshot {
        turn: 106,
        units: vec![StateUnit {
            id: 7_602_188,
            kind: "UNIT_BOMBARD".into(),
            attacks_remaining: Some(1),
            ..Default::default()
        }],
        ..Default::default()
    };
    before.rivals.push(civvis::mirror::StateRival {
        player: 1,
        cities: vec![civvis::mirror::StateCity {
            x: 25,
            y: 27,
            ..Default::default()
        }],
        ..Default::default()
    });
    let frames = [0, 1].map(|frame| PendingOrders {
        turn: before.turn,
        frame,
        before: StateSnapshot {
            frame,
            ..before.clone()
        },
        orders: vec![IssuedOrder {
            kind: "unit".into(),
            subject: Some(7_602_188),
            verb: Some("RANGE_ATTACK".into()),
            pos: Some((25, 27)),
        }],
    });
    let mut after = before;
    after.turn += 1;
    after.rivals[0].cities[0].damage = 1.0;
    after.rivals[0].cities[0].wall_damage = 15.0;
    let answer = HostAnswer {
        after: &after,
        tiles: &Snapshot::from_chunks(&[]),
        evidence,
        states: &[],
        arrivals: &Default::default(),
    };
    judge_turn(&frames, &answer)
        .into_iter()
        .flatten()
        .map(|check| check.verdict)
        .collect()
}

fn repeated_shot() -> Vec<serde_json::Value> {
    let strike =
        json!({"kind":"strike","turn":106,"unit":7_602_188,"verb":"RANGE_ATTACK","x":25,"y":27});
    vec![
        own_move(106, false),
        strike.clone(),
        strike,
        json!({"kind":"range_attack_refused","turn":106,"unit":7_602_188,"x":25,"y":27,
            "attacks":0,"why":"can_start=false,no_reasons [p4r]"}),
        json!({"kind":"order_refused","ctx":"agent","turn":106,"frame":1,"unit":7_602_188,
            "verb":"RANGE_ATTACK","why":"RANGE_ATTACK","x":25,"y":27}),
    ]
}

#[test]
fn the_refusal_of_a_second_shot_does_not_fail_the_first() {
    assert_eq!(
        twice_at_the_city(&repeated_shot()),
        [Verdict::Unverifiable, failed("host_refused_strike")]
    );
}

#[test]
fn combat_for_the_first_shot_cannot_credit_a_refused_second_shot() {
    let mut events = repeated_shot();
    events.push(
        json!({"kind":"combat","turn":106,"attacker":{"id":7_602_188},
        "defender":{"x":25,"y":27}}),
    );
    assert_eq!(
        twice_at_the_city(&events),
        [Verdict::Verified, failed("host_refused_strike")]
    );
}

#[test]
fn a_refused_first_shot_does_not_take_credit_for_the_retry() {
    let mut events = repeated_shot();
    events.last_mut().unwrap()["frame"] = json!(0);
    let second = events.remove(2);
    events.push(second);
    events.push(
        json!({"kind":"combat","turn":106,"attacker":{"id":7_602_188},
        "defender":{"x":25,"y":27}}),
    );
    assert_eq!(
        twice_at_the_city(&events),
        [failed("host_refused_strike"), Verdict::Verified]
    );
}

#[test]
fn ambiguous_or_unrelated_receipts_do_not_clear_a_refusal() {
    let failed_twice = [failed("host_refused_strike"), failed("host_refused_strike")];
    for (key, value) in [
        ("frame", json!(null)),
        ("frame", json!(2)),
        ("turn", json!(105)),
        ("unit", json!(12)),
        ("verb", json!("ATTACK")),
        ("ctx", json!("ui")),
        ("why", json!("ATTACK")),
        ("x", json!(24)),
        ("y", json!(28)),
    ] {
        let mut events = repeated_shot();
        events.last_mut().unwrap()[key] = value;
        assert_eq!(twice_at_the_city(&events), failed_twice, "{key}");
    }
    let mut double = repeated_shot();
    double.push(double[3].clone());
    assert_eq!(twice_at_the_city(&double), failed_twice);
    let mut no_second_send = repeated_shot();
    no_second_send.remove(2);
    assert_eq!(twice_at_the_city(&no_second_send), failed_twice);
}

// Steam v13, turn 181. A submarine fired at a hostile that still appeared
// on the next board. Civ VI refused the retry and the target disappeared.
// With no combat callback the first shot remains unproven.
fn twice_at_a_unit(mut second: StateSnapshot, refused: u32, combat: bool) -> Vec<Verdict> {
    second.frame = 1;
    let frames = [board(6, 100.0), second].map(|before| PendingOrders {
        turn: 6,
        frame: before.frame,
        before,
        orders: vec![shot()],
    });
    let mut after = board(7, 100.0);
    after.hostiles.clear();
    let mut evidence = vec![
        own_move(6, false),
        sent(),
        sent(),
        json!({"kind":"range_attack_refused","turn":6,"unit":589_824,"x":20,"y":9}),
        json!({"kind":"order_refused","ctx":"agent","turn":6,"frame":refused,"unit":589_824,
            "verb":"RANGE_ATTACK","why":"RANGE_ATTACK","x":20,"y":9}),
    ];
    if combat {
        evidence.push(json!({"kind":"combat","turn":6,"attacker":{"id":589_824},
            "defender":{"x":20,"y":9}}));
    }
    let answer = HostAnswer {
        after: &after,
        tiles: &Snapshot::from_chunks(&[]),
        evidence: &evidence,
        states: &[],
        arrivals: &Default::default(),
    };
    judge_turn(&frames, &answer)
        .into_iter()
        .flatten()
        .map(|check| check.verdict)
        .collect()
}

#[test]
fn a_refused_second_shot_at_one_unit_cannot_poison_the_first() {
    let rejected = || failed("host_refused_strike");
    assert_eq!(
        twice_at_a_unit(board(6, 100.0), 1, false),
        [Verdict::Unverifiable, rejected()]
    );
    assert_eq!(
        twice_at_a_unit(board(6, 85.0), 1, true),
        [Verdict::Verified, rejected()]
    );
    assert_eq!(
        twice_at_a_unit(board(6, 100.0), 0, true),
        [rejected(), Verdict::Verified]
    );
}

#[test]
fn a_changed_or_ambiguous_defender_keeps_the_refusal() {
    let check = |second| {
        assert_eq!(
            twice_at_a_unit(second, 1, false),
            [failed("host_refused_strike"), failed("host_refused_strike")]
        );
    };
    let mut second = board(6, 100.0);
    second.hostiles[0].id += 1;
    check(second);
    let mut second = board(6, 100.0);
    second.hostiles[0].player = 4;
    check(second);
    let mut second = board(6, 100.0);
    second.hostiles[0].kind = "UNIT_SCOUT".into();
    check(second);
    let mut second = board(6, 100.0);
    second.hostiles.push(second.hostiles[0].clone());
    check(second);
    let mut second = board(6, 100.0);
    second.hostiles.clear();
    check(second);
    let mut second = board(6, 100.0);
    second.seat.local_player = 2;
    check(second);
    check(board(7, 100.0));
}

// Only the move reached the game. Turn 183, submarine off a hidden tundra tile.
#[test]
fn a_refused_approach_cancels_the_queued_shot() {
    let receipt = json!({"kind":"order_refused","ctx":"agent","turn":6,"frame":1,
        "unit":589_824,"unit_kind":"UNIT_SLINGER","verb":"MOVE_TO","why":"move_no_path",
        "issued_frame":1,"issued_want":[19,10],"x":19,"y":10});
    let judge = |queued, extra, evidence: &[serde_json::Value]| {
        let mut before = board(6, 100.0);
        before.frame = 1;
        before.seat.order_queue = queued;
        let step = IssuedOrder {
            verb: Some("MOVE_TO".into()),
            pos: Some((19, 10)),
            ..shot()
        };
        let mut orders = vec![step, shot()];
        if extra {
            orders.push(shot());
        }
        let frame = PendingOrders {
            turn: 6,
            frame: 1,
            before,
            orders,
        };
        let answer = HostAnswer {
            after: &board(7, 100.0),
            tiles: &Snapshot::from_chunks(&[]),
            evidence,
            states: &[],
            arrivals: &Default::default(),
        };
        judge_turn(&[frame], &answer)[0]
            .iter()
            .map(|c| c.verdict.clone())
            .collect::<Vec<_>>()
    };
    let receipt_only = std::slice::from_ref(&receipt);
    assert_eq!(
        judge(true, false, receipt_only),
        [failed("host_refused_no_path"), Verdict::Unverifiable]
    );
    let missed = failed("target_unharmed");
    assert_eq!(judge(false, false, receipt_only)[1], missed);
    assert_eq!(judge(true, true, receipt_only)[1], missed);
    assert_eq!(judge(true, false, &[receipt.clone(), sent()])[1], missed);
    for (key, value) in [
        ("issued_frame", json!(0)),
        ("issued_want", json!([18, 10])),
        ("issued_frame", json!(null)),
        ("unit_kind", json!("UNIT_ARCHER")),
        ("why", json!("other")),
        ("ctx", json!("autoclose")),
        ("after_fallback", json!(true)),
    ] {
        let mut other = receipt.clone();
        other[key] = value;
        assert_eq!(judge(true, false, &[other])[1], missed, "{key}");
    }
}
