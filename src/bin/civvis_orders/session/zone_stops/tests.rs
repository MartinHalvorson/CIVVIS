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
            check_receipts(&raw, &walk.now, &mut proofs).unwrap();
            assert_eq!(matches!(proofs[&ACTOR].0, Proof::Arrived), !step.is_empty());
        }
    }
}
