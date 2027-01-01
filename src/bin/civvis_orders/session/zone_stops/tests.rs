use super::*;
use civvis::hex::offset_to_axial as at;
use civvis::mirror::{Seat, StateCity, StateRival, StateUnit, TilesChunk};

const ACTOR: i64 = 1376269;
const MOVE: &str = r#"{"ctx":"agent","from_x":12,"from_y":15,"kind":"host_move","locally_visible":false,"run":"embedded-p3","state_change":false,"turn":62,"unit":1376269,"unit_kind":"UNIT_TREBUCHET","x":13,"y":14}"#;

struct Walk {
    previous: PendingOrders,
    now: StateSnapshot,
    receipt: String,
}

impl Walk {
    // T62. The Trebuchet walked one tile beside a Roman Heavy Chariot.
    // The second MOVE_TO (12,13) stalled with one point and an attack left.
    fn recorded(kind: &str) -> Self {
        let mut before = StateSnapshot {
            turn: 62,
            frame: 0,
            seat: Seat {
                players: 4,
                local_player: 3,
                moves_at_turn_start: true,
                order_queue: true,
                replan_frames: true,
                ..Default::default()
            },
            units: vec![StateUnit {
                id: ACTOR,
                kind: kind.into(),
                x: 12,
                y: 15,
                hp: 97.0,
                moves: 2.0,
                attacks_remaining: Some(1),
                embarked: Some(false),
                activity: Some("operation".into()),
                promotions: Some(vec![]),
                ..Default::default()
            }],
            rivals: vec![StateRival {
                player: 1,
                civ: "CIVILIZATION_ROME".into(),
                at_war: true,
                units: vec![StateUnit {
                    id: 2031626,
                    kind: "UNIT_HEAVY_CHARIOT".into(),
                    x: 13,
                    y: 13,
                    hp: 88.0,
                    embarked: Some(false),
                    promotions: Some(vec![]),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        if kind == "UNIT_TREBUCHET" {
            before.units[0].promotions = Some(vec!["PROMOTION_CREW_WEAPONS".into()]);
        }
        let mut now = before.clone();
        now.frame = 1;
        now.rivals[0].units[0].hp = 62.0;
        let actor = &mut now.units[0];
        (actor.x, actor.y) = (13, 14);
        actor.activity = Some("awake".into());
        actor.moves = 1.0;
        Self {
            previous: PendingOrders {
                before,
                turn: 62,
                frame: 0,
                orders: vec![IssuedOrder {
                    kind: "unit".into(),
                    subject: Some(ACTOR),
                    verb: Some("MOVE_TO".into()),
                    pos: Some((13, 14)),
                }],
            },
            now,
            receipt: MOVE.replace("UNIT_TREBUCHET", kind),
        }
    }

    fn board(&self) -> (Snapshot, LiveMirror) {
        let snapshot = Snapshot::from_chunks(&[TilesChunk {
            turn: 62,
            width: 20,
            height: 18,
            chunk: 1,
            plots: (0..20)
                .flat_map(|x| {
                    (0..18).map(move |y| {
                        serde_json::from_value(
                            serde_json::json!({"x":x,"y":y,"t":"TERRAIN_GRASS","vis":true}),
                        )
                        .unwrap()
                    })
                })
                .collect(),
        }]);
        let board = LiveMirror::new(&snapshot, &self.now, 4, 1, 250, 0);
        (snapshot, board)
    }

    fn apply(&self, snapshot: &Snapshot, board: &mut LiveMirror) -> Stops {
        let raw = format!(
            r#"{{"kind":"seat","ctx":"agent","run":"embedded-p3","local_player":3}}
{{"kind":"state","ctx":"agent","run":"embedded-p3","turn":62,"frame":0}}
{}
{{"kind":"state","ctx":"agent","run":"embedded-p3","turn":62,"frame":1}}
"#,
            self.receipt
        );
        let mut stops = Stops::default();
        stops.restore(board, snapshot, &self.previous, &self.now, &raw);
        stops
    }

    fn stopped(&self) -> bool {
        let (snapshot, mut board) = self.board();
        self.apply(&snapshot, &mut board);
        board.game.units[&board.uid_of[&ACTOR]].zoc_stopped
    }
}

#[test]
fn replan_does_not_walk_a_trebuchet_out_of_a_confirmed_stop() {
    let walk = Walk::recorded("UNIT_TREBUCHET");
    let (snapshot, mut board) = walk.board();
    let uid = board.uid_of[&ACTOR];
    let again = at(12, 13);
    assert!(board.game.can_move(uid, again));
    walk.apply(&snapshot, &mut board);
    assert!(!board.game.can_move(uid, again));
    assert!(board.game.units[&uid].zoc_stopped);
    assert_eq!(board.game.units[&uid].moves_left, 1.0);
}

#[test]
fn a_walk_outside_the_zone_can_still_disqualify_the_receipts() {
    let mut walk = Walk::recorded("UNIT_TREBUCHET");
    let other = ACTOR + 1;
    for state in [&mut walk.previous.before, &mut walk.now] {
        let mut far = state.units[0].clone();
        far.id = other;
        far.x -= 6;
        state.units.push(far);
    }
    let mut order = walk.previous.orders[0].clone();
    order.subject = Some(other);
    order.pos = Some((7, 14));
    walk.previous.orders.push(order);
    assert_eq!(
        candidates(&walk.previous, &walk.now, &BTreeMap::new()).len(),
        2
    );
    let receipt = MOVE
        .replace(&ACTOR.to_string(), &other.to_string())
        .replace("\"from_x\":12", "\"from_x\":6")
        .replace("\"x\":13", "\"x\":7");
    walk.receipt = format!("{MOVE}\n{receipt}");
    let (snapshot, mut board) = walk.board();
    let stops = walk.apply(&snapshot, &mut board);
    assert!(stops.0.contains_key(&ACTOR));
    assert!(!stops.0.contains_key(&other));
    walk.receipt = format!("{MOVE}\n{}", receipt.replace("embedded-p3", "another-run"));
    assert!(!walk.stopped());
}

#[test]
fn stopped_melee_can_still_attack_the_controller() {
    let walk = Walk::recorded("UNIT_MAN_AT_ARMS");
    let (snapshot, mut board) = walk.board();
    let uid = board.uid_of[&ACTOR];
    walk.apply(&snapshot, &mut board);
    let strike = Action::Attack {
        unit: uid,
        target: at(13, 13),
    };
    assert!(board.game.legal_actions(0).contains(&strike));
    assert!(board.game.units[&uid].zoc_stopped);
    board.game.apply(0, &strike).unwrap();
}

#[test]
fn only_currently_visible_city_on_both_frames_projects_a_stop() {
    let mut walk = Walk::recorded("UNIT_MAN_AT_ARMS");
    for state in [&mut walk.previous.before, &mut walk.now] {
        let rome = &mut state.rivals[0];
        rome.units[0].kind = "UNIT_ARCHER".into();
        rome.cities.push(StateCity {
            id: 327684,
            x: 13,
            y: 13,
            name: "Lugdunum".into(),
            pop: 2,
            ranged_strength: Some(25.0),
            ..Default::default()
        });
    }
    assert!(walk.stopped());
    walk.previous.before.rivals[0].cities[0].ranged_strength = None;
    assert!(!walk.stopped());
}

#[test]
fn limited_to_one_exact_fresh_walk_in_the_same_seat_and_turn() {
    fn excluded(reason: &str, edit: impl FnOnce(&mut Walk)) {
        let mut w = Walk::recorded("UNIT_TREBUCHET");
        edit(&mut w);
        assert!(!w.stopped(), "unexpected stop for {reason}");
    }
    excluded("conflicting earlier queue", |w| {
        w.previous.before.units[0].queued_dest = Some((15, 13))
    });
    excluded("formation changed", |w| {
        w.previous.before.units[0].formation_count = 2
    });
    excluded("dead controller", |w| w.now.rivals[0].units[0].hp = 0.0);
    excluded("other seat", |w| w.previous.before.seat.local_player = 0);
    excluded("rollover", |w| w.now.turn += 1);
    excluded("skipped frame", |w| w.now.frame += 1);
    excluded("legacy moves", |w| w.now.seat.moves_at_turn_start = false);
    excluded("unrequested movement", |w| w.previous.orders.clear());
    excluded("combat advance", |w| {
        w.previous.orders[0].verb = Some("ATTACK".into())
    });
    excluded("capped path", |w| w.previous.orders[0].pos = Some((12, 13)));
    excluded("pending attack", |w| {
        let mut tail = w.previous.orders[0].clone();
        tail.verb = Some("ATTACK".into());
        w.previous.orders.push(tail);
    });
    excluded("unchanged points", |w| {
        w.previous.before.units[0].moves = 1.0
    });
    excluded("attack spent", |w| {
        w.now.units[0].attacks_remaining = Some(0)
    });
    excluded("queued destination", |w| {
        w.now.units[0].queued_dest = Some((12, 13))
    });
    excluded("operation in flight", |w| {
        w.now.units[0].activity = Some("operation".into())
    });
    excluded("embarked", |w| {
        w.previous.before.units[0].embarked = Some(true)
    });
    excluded("unit replaced", |w| {
        w.previous.before.units[0].kind = "UNIT_CATAPULT".into()
    });
    excluded("new enemy", |w| w.previous.before.rivals[0].units.clear());
    excluded("changed controller", |w| {
        w.previous.before.rivals[0].units[0].id += 1
    });
    excluded("changed owner", |w| w.previous.before.rivals[0].player = 2);
    excluded("war just declared", |w| {
        w.previous.before.rivals[0].at_war = false
    });
}

#[test]
fn receipt_must_be_unique_and_match_the_walk() {
    for receipt in [
        String::new(),
        MOVE.replace("embedded-p3", "wrong"),
        MOVE.replace("false,\"turn", "true,\"turn"),
        MOVE.replace("from_x\":12", "from_x\":11"),
        MOVE.replace("turn\":62", "turn\":61"),
        MOVE.replace("TREBUCHET", "CATAPULT"),
        format!("{MOVE}\n{MOVE}"),
        format!("{MOVE}\n{{\"kind\":\"strike\",\"unit\":{ACTOR}}}"),
        format!("{MOVE}\n{{\"kind\":\"move_noop\",\"unit\":{ACTOR}}}"),
        format!("{MOVE}\n{{\"kind\":\"seat\",\"local_player\":0}}"),
        format!("{MOVE}\n{{\"kind\":\"state\",\"turn\":62}}"),
    ] {
        let mut w = Walk::recorded("UNIT_TREBUCHET");
        w.receipt = receipt;
        assert!(!w.stopped(), "unexpected stop for {}", w.receipt);
    }
}

#[test]
fn cavalry_civilians_and_unpromoted_archers_keep_legal_walks() {
    for actor in [
        "UNIT_KNIGHT",
        "UNIT_HORSEMAN",
        "UNIT_BUILDER",
        "UNIT_BATTERING_RAM",
    ] {
        assert!(!Walk::recorded(actor).stopped(), "{actor}");
    }
    let mut w = Walk::recorded("UNIT_TREBUCHET");
    for state in [&mut w.previous.before, &mut w.now] {
        let enemy = &mut state.rivals[0].units[0];
        enemy.kind = "UNIT_ARCHER".into();
        enemy.promotions = Some(vec!["PROMOTION_GARRISON".into()]);
    }
    assert!(!w.stopped());
    w.now.rivals[0].units[0].promotions = Some(vec!["PROMOTION_SUPPRESSION".into()]);
    assert!(!w.stopped(), "new promotion");
    w.previous.before.rivals[0].units[0].promotions = Some(vec!["PROMOTION_SUPPRESSION".into()]);
    assert!(w.stopped(), "the same visible Suppression on both frames");
}

#[test]
fn river_and_missing_sight_exclude_control_and_existing_limits_survive() {
    let walk = Walk::recorded("UNIT_TREBUCHET");
    let (snapshot, mut board) = walk.board();
    let uid = board.uid_of[&ACTOR];
    assert!(board.game.map.set_river_edge(at(13, 13), at(13, 14), true));
    walk.apply(&snapshot, &mut board);
    assert!(!board.game.units[&uid].zoc_stopped);
    assert!(board.game.map.set_river_edge(at(13, 13), at(13, 14), false));
    walk.apply(&Snapshot::default(), &mut board);
    assert!(!board.game.units[&uid].zoc_stopped);
    let unit = board.game.units.get_mut(&uid).unwrap();
    unit.zoc_stopped = true;
    unit.moves_left = 0.0;
    walk.apply(&snapshot, &mut board);
    assert!(board.game.units[&uid].zoc_stopped);
    assert_eq!(board.game.units[&uid].moves_left, 0.0);
}

#[test]
fn hold_only_while_the_actor_and_controller_are_still_there() {
    fn second(receipt: &str, edit: impl FnOnce(&mut Walk)) -> bool {
        let mut w = Walk::recorded("UNIT_TREBUCHET");
        let (snap, mut board) = w.board();
        let mut stops = w.apply(&snap, &mut board);
        w.previous.before = w.now.clone();
        w.previous.frame = 1;
        w.previous.orders.clear();
        w.now.frame = 2;
        edit(&mut w);
        let (snapshot, mut next) = w.board();
        let raw = format!(
            r#"{{"kind":"seat","ctx":"agent","run":"embedded-p3","local_player":3}}
{{"kind":"state","turn":62,"frame":1}}
{receipt}
{{"kind":"state","turn":62,"frame":2}}
"#
        );
        stops.restore(&mut next, &snapshot, &w.previous, &w.now, &raw);
        next.game.units[&next.uid_of[&ACTOR]].zoc_stopped
    }

    assert!(second("", |_| {}));
    assert!(second(
        r#"{"kind":"move_noop","ctx":"agent","run":"embedded-p3","turn":62,"unit":1376269}"#,
        |w| {
            w.now.units[0].queued_dest = Some((12, 13));
            w.now.units[0].activity = Some("operation".into());
        }
    ));
    assert!(!second("", |w| w.now.frame = 3));
    assert!(!second("", |w| w.now.turn = 63));
    assert!(!second("", |w| w.now.rivals[0].units[0].id += 1));
    assert!(!second("", |w| w.now.units[0].moves = 2.0));
    assert!(!second("", |w| w.now.units[0].x -= 1));
    assert!(!second(MOVE, |_| {}));
    assert!(!second("", |w| w.previous.orders.push(IssuedOrder {
        kind: "unit".into(),
        subject: Some(ACTOR),
        verb: Some("ATTACK".into()),
        pos: Some((13, 13))
    })));
}

#[test]
fn compacting_an_older_turn_cannot_supply_or_erase_this_steps_only_witness() {
    let walk = Walk::recorded("UNIT_TREBUCHET");
    // The Workshop removes older host_move rows and shrinks their boards.
    // Give the old row even the same turn number to catch a stale scan.
    let whole = format!("{{\"kind\":\"state\",\"turn\":61,\"units\":[]}}\n{MOVE}");
    for history in [whole.as_str(), r#"{"kind":"state","turn":61}"#] {
        for step in ["", MOVE] {
            let raw = format!(
                r#"{{"kind":"seat","ctx":"agent","run":"embedded-p3","local_player":3}}
{history}
{{"kind":"state","turn":62,"frame":0}}
{step}
{{"kind":"state","turn":62,"frame":1}}
"#
            );
            let mut proofs = candidates(&walk.previous, &walk.now, &BTreeMap::new());
            check_receipts(&raw, &walk.now, &Snapshot::default(), &mut proofs).unwrap();
            assert_eq!(matches!(proofs[&ACTOR].0, Proof::Arrived), !step.is_empty());
        }
    }
}

fn religious_step(actor: &str, other: &str) -> Walk {
    let mut walk = Walk::recorded(actor);
    for state in [&mut walk.previous.before, &mut walk.now] {
        let unit = &mut state.units[0];
        unit.formation_count = 1;
        unit.religion = Some("RELIGION_BUDDHISM".into());
        let rival = &mut state.rivals[0];
        rival.at_war = false;
        let source = &mut rival.units[0];
        source.kind = other.into();
        source.hp = 100.0;
        source.religion = Some("RELIGION_ORTHODOXY".into());
    }
    walk
}

#[test]
fn religious_stop_at_peace_preserves_an_attack_in_place() {
    fn check(walk: Walk) {
        assert!(faith::possible(&walk.now));
        let (snapshot, mut board) = walk.board();
        let uid = board.uid_of[&ACTOR];
        let again = at(12, 13);
        let strike = Action::TheologicalAttack {
            unit: uid,
            target: at(13, 13),
        };
        assert!(board.game.can_move(uid, again));
        assert!(!board.game.in_enemy_zoc(0, at(13, 14)));
        let stops = walk.apply(&snapshot, &mut board);
        assert!(matches!(
            stops.0.get(&ACTOR),
            Some(Source::Religious(1, 2031626))
        ));
        assert!(!board.game.can_move(uid, again));
        assert_eq!(board.game.units[&uid].moves_left, 1.0);
        assert!(board.game.legal_actions(0).contains(&strike));
        board.game.apply(0, &strike).unwrap();
    }
    for kind in ["UNIT_APOSTLE", "UNIT_INQUISITOR"] {
        check(religious_step(kind, "UNIT_MISSIONARY"));
        check(approach(religious_step(kind, "UNIT_MISSIONARY"), 11, 15));
    }
}

#[test]
fn religious_stop_needs_the_same_creeds_units_and_land_on_both_boards() {
    fn excluded(reason: &str, edit: impl FnOnce(&mut Walk)) {
        let mut w = religious_step("UNIT_APOSTLE", "UNIT_GURU");
        edit(&mut w);
        assert!(!w.stopped(), "unexpected stop for {reason}");
    }
    let w = religious_step("UNIT_APOSTLE", "UNIT_GURU");
    assert!(w.stopped());
    assert!(!religious_step("UNIT_MISSIONARY", "UNIT_APOSTLE").stopped());
    assert!(!religious_step("UNIT_WARRIOR", "UNIT_APOSTLE").stopped());
    assert!(!religious_step("UNIT_APOSTLE", "UNIT_WARRIOR").stopped());
    excluded("shared religion", |w| {
        for s in [&mut w.previous.before, &mut w.now] {
            s.rivals[0].units[0]
                .religion
                .clone_from(&s.units[0].religion);
        }
    });
    excluded("newly seen", |w| w.previous.before.rivals[0].units.clear());
    excluded("other believer", |w| w.now.rivals[0].units[0].id += 1);
    excluded("different owner", |w| {
        w.previous.before.rivals[0].player = 2
    });
    excluded("new crew", |w| w.now.units[0].formation_count = 2);
    excluded("unknown creed", |w| {
        w.now.rivals[0].units[0].religion = None
    });
    excluded("converted", |w| {
        w.previous.before.units[0].religion = Some("RELIGION_ISLAM".into())
    });
    excluded("unknown embarked", |w| {
        w.previous.before.rivals[0].units[0].embarked = None
    });
    excluded("came ashore", |w| {
        w.previous.before.units[0].embarked = Some(true)
    });
    excluded("lost health", |w| w.now.units[0].hp -= 1.0);
    excluded("no movement receipt", |w| w.receipt.clear());
    excluded("duplicate receipt", |w| {
        w.receipt = format!("{}\n{}", w.receipt, w.receipt)
    });
    let (snapshot, mut board) = w.board();
    assert!(board.game.map.set_river_edge(at(13, 13), at(13, 14), true));
    w.apply(&snapshot, &mut board);
    assert!(!board.game.units[&board.uid_of[&ACTOR]].zoc_stopped);
}

#[test]
fn an_apostle_can_keep_walking_past_a_hostile_soldier() {
    for kind in ["UNIT_APOSTLE", "UNIT_INQUISITOR"] {
        let mut w = religious_step(kind, "UNIT_HEAVY_CHARIOT");
        for s in [&mut w.previous.before, &mut w.now] {
            s.rivals[0].at_war = true;
            s.rivals[0].units[0].religion = None;
        }
        let (snapshot, mut board) = w.board();
        let uid = board.uid_of[&ACTOR];
        let again = at(12, 13);
        assert!(board.game.in_enemy_zoc(0, at(13, 14)));
        assert!(board.game.can_move(uid, again));
        w.apply(&snapshot, &mut board);
        assert!(!board.game.units[&uid].zoc_stopped);
        assert!(board.game.can_move(uid, again));
    }
}

fn next_to_enemy_city() -> Walk {
    let mut w = religious_step("UNIT_APOSTLE", "UNIT_ARCHER");
    for s in [&mut w.previous.before, &mut w.now] {
        let rival = &mut s.rivals[0];
        rival.at_war = true;
        rival.units.clear();
        rival.cities.push(StateCity {
            id: 12,
            x: 13,
            y: 13,
            name: "Gordian".into(),
            pop: 8,
            ranged_strength: Some(85.0),
            ..Default::default()
        });
    }
    w
}

#[test]
fn opening_apostle_can_clear_a_stale_destination_after_a_confirmed_walk() {
    // Turn 192, Gordian. Yesterday's walk to (23,23) was still pending.
    // The host walked to (23,22) instead, cleared the path and left three
    // points. It accepted a walk to (22,23) twice without taking either.
    let mut w = next_to_enemy_city();
    w.previous.before.units[0].moves = 4.0;
    w.now.units[0].moves = 3.0;
    w.previous.before.units[0].queued_dest = Some((12, 13));
    assert!(w.stopped());
    w.now.units[0].queued_dest = Some((12, 13));
    assert!(!w.stopped());
    w.now.units[0].queued_dest = None;
    w.previous.before.frame = 1;
    w.previous.frame = 1;
    w.now.frame = 2;
    assert!(!w.stopped());
}

/// Prepend an observed edge to the same MOVE_TO, keeping the arrival fixed.
fn approach(mut walk: Walk, x: i32, y: i32) -> Walk {
    let was = &mut walk.previous.before.units[0];
    let mut edge: Value = serde_json::from_str(walk.receipt.lines().next().unwrap()).unwrap();
    edge["x"] = was.x.into();
    edge["y"] = was.y.into();
    edge["from_x"] = x.into();
    edge["from_y"] = y.into();
    (was.x, was.y) = (x, y);
    was.moves += 1.0;
    walk.receipt = format!("{edge}\n{}", walk.receipt);
    walk
}

#[test]
fn an_apostle_can_reach_a_city_zone_in_several_steps_of_one_order() {
    let mut walk = approach(next_to_enemy_city(), 11, 15);
    assert!(walk.stopped());
    walk.previous.before.units[0].queued_dest = Some((12, 13));
    assert!(walk.stopped());
    assert!(approach(walk, 10, 15).stopped());
    // Stepping away from the target then doubling back is ambiguous.
    assert!(!approach(approach(next_to_enemy_city(), 11, 15), 12, 15).stopped());
    assert!(!approach(Walk::recorded("UNIT_TREBUCHET"), 11, 15).stopped());
}

#[test]
fn religious_approach_needs_every_edge_once_and_in_order() {
    let mut walk = approach(religious_step("UNIT_APOSTLE", "UNIT_MISSIONARY"), 11, 15);
    let original = walk.receipt.clone();
    let (first, last) = original.split_once('\n').unwrap();
    for bad in [
        first.to_owned(),
        last.to_owned(),
        format!("{first}\n{first}\n{last}"),
        format!("{last}\n{first}"),
        last.replace("from_x\":12", "from_x\":11"),
        original.replace("from_x\":12", "from_x\":10"),
        first.replace("embedded-p3", "other") + "\n" + last,
        format!("{first}\n{last}\n{last}"),
    ] {
        walk.receipt = bad;
        assert!(!walk.stopped(), "unexpected stop for {}", walk.receipt);
    }
    walk.receipt = original;
    assert!(walk.stopped());
    // An intervening water tile, unknown terrain or an unseen source
    // cannot establish an uninterrupted approach on land.
    let (snapshot, mut board) = walk.board();
    let mut plots: Vec<_> = [(11, 15), (13, 14), (13, 13)]
        .into_iter()
        .map(|p| snapshot.plot(p).unwrap().clone())
        .collect();
    for water in [false, true] {
        if water {
            let mut sea = snapshot.plot((12, 15)).unwrap().clone();
            sea.w = true;
            plots.push(sea);
        }
        let partial = Snapshot::from_chunks(&[TilesChunk {
            turn: 62,
            width: 20,
            height: 18,
            chunk: 1,
            plots: plots.clone(),
        }]);
        assert!(walk.apply(&partial, &mut board).0.is_empty());
    }
    walk.previous.before.rivals[0].units.clear();
    assert!(!walk.stopped());
}
