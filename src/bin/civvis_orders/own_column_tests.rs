use super::*;
use civvis::mirror::{
    LiveMirror, Plot, Snapshot, StateRival, StateSnapshot, StateUnit, TilesChunk,
};

fn walk(subject: i64, pos: (i32, i32)) -> Order {
    Order {
        kind: "unit",
        subject: Some(subject),
        verb: Some("MOVE_TO".to_string()),
        pos: Some(pos),
    }
}

#[test]
fn open_walk_steps_keep_each_units_opening_walk_only() {
    let orders = vec![
        walk(7, (3, 3)),
        walk(9, (8, 8)),
        walk(7, (4, 3)),
        walk(7, (5, 3)),
        Order {
            kind: "unit",
            subject: Some(7),
            verb: Some("FORTIFY".to_string()),
            pos: None,
        },
        walk(7, (6, 3)),
    ];
    let steps = open_walk_steps(&orders);
    assert_eq!(steps.get(&7), Some(&vec![(3, 3), (4, 3), (5, 3)]));
    assert!(
        !steps.contains_key(&9),
        "a single step has no earlier hex to fall back to"
    );
}

/// G104-style column: the walk folds to its last hex, a column mate stands
/// there and does not move first, so the walk is cut back to the last free
/// hex of the same path instead of being refused whole.
#[test]
fn a_walk_ending_on_a_held_hex_is_cut_back_to_the_last_free_hex() {
    let raw = vec![walk(7, (3, 3)), walk(7, (4, 3)), walk(7, (5, 3))];
    let steps = open_walk_steps(&raw);
    let (mut orders, _, _) = coalesce_unit_paths(raw, true);
    assert_eq!(
        orders[0].pos,
        Some((5, 3)),
        "the walk folds to its last hex"
    );
    let held = |_: i64, hex: (i32, i32), _: usize| hex == (5, 3);
    assert_eq!(retarget_friendly_held_walks(&mut orders, &steps, held), 1);
    assert_eq!(orders[0].pos, Some((4, 3)));
}

#[test]
fn a_walk_whose_every_hex_is_held_is_left_for_the_host() {
    let raw = vec![walk(7, (3, 3)), walk(7, (4, 3))];
    let steps = open_walk_steps(&raw);
    let (mut orders, _, _) = coalesce_unit_paths(raw, true);
    let held = |_: i64, _: (i32, i32), _: usize| true;
    assert_eq!(retarget_friendly_held_walks(&mut orders, &steps, held), 0);
    assert_eq!(orders[0].pos, Some((4, 3)));
}

#[test]
fn a_free_end_and_an_attack_are_untouched() {
    let raw = vec![walk(7, (3, 3)), walk(7, (4, 3))];
    let steps = open_walk_steps(&raw);
    let (mut orders, _, _) = coalesce_unit_paths(raw, true);
    orders.push(Order {
        kind: "unit",
        subject: Some(7),
        verb: Some("CAPTURE".to_string()),
        pos: Some((4, 3)),
    });
    let held = |_: i64, hex: (i32, i32), index: usize| index == 1 && hex == (4, 3);
    assert_eq!(retarget_friendly_held_walks(&mut orders, &steps, held), 0);
    assert_eq!(orders[0].pos, Some((4, 3)));
    assert_eq!(orders[1].pos, Some((4, 3)));
}

#[test]
fn planned_movers_split_by_what_crossed() {
    let civ6_of: std::collections::BTreeMap<u32, i64> = [(1, 101), (2, 102), (3, 103)].into();
    let planned = [
        (
            0,
            Action::Move {
                unit: 1,
                to: (0, 0),
            },
        ),
        (
            0,
            Action::MoveTo {
                unit: 2,
                to: (0, 0),
            },
        ),
        (0, Action::Fortify { unit: 3 }),
        (
            1,
            Action::Move {
                unit: 3,
                to: (0, 0),
            },
        ),
    ];
    let orders = vec![walk(101, (1, 1))];
    let (sent, unsent) = split_planned_movers(
        &orders,
        planned.iter().map(|(seat, action)| (*seat, action)),
        &civ6_of,
    );
    assert_eq!(sent, [1].into());
    assert_eq!(
        unsent,
        [2].into(),
        "a fortify is no move, and a rival seat is not ours"
    );
}

fn verbs_and_hexes(orders: &[Order]) -> Vec<(&str, Option<(i32, i32)>)> {
    orders
        .iter()
        .map(|order| (order.verb.as_deref().unwrap_or(""), order.pos))
        .collect()
}

fn act(subject: i64, verb: &str) -> Order {
    Order {
        kind: "unit",
        subject: Some(subject),
        verb: Some(verb.to_string()),
        pos: None,
    }
}

/// Live civvis-t11-20261222T204318Z, turn 139: a Courser at (52,11) told to
/// step onto our Archer's hex and four hexes on. The host refused the first
/// step, dropped the other four, and the Courser stood where it was.
#[test]
fn a_stepped_walk_crosses_our_own_unit_instead_of_stopping_on_it() {
    let hexes = [(51, 11), (50, 11), (50, 10), (49, 9), (50, 8)];
    let mut orders: Vec<Order> = hexes.iter().map(|hex| walk(7, *hex)).collect();
    let archer = |_: i64, hex: (i32, i32), _: usize| hex == (51, 11);
    assert_eq!(cross_held_steps(&mut orders, archer), 1);
    let (orders, _, coalesced) =
        coalesce_unit_paths_except(orders, true, &[7].into(), &Default::default());
    assert_eq!(coalesced, 0, "a wounded unit keeps its other steps");
    let sent: Vec<_> = orders.iter().filter_map(|order| order.pos).collect();
    assert_eq!(sent, hexes[1..]);
}

#[test]
fn every_held_hex_with_a_step_behind_it_is_crossed_and_no_other() {
    // 7 crosses two mates in a row; 8 ends on a held hex, which is not a
    // crossing; 9 fortifies there; 7's step after its act is a walk again.
    let mut orders = vec![
        walk(7, (3, 3)),
        walk(8, (3, 3)),
        walk(7, (4, 3)),
        walk(9, (4, 3)),
        walk(7, (5, 3)),
        act(9, "FORTIFY"),
        act(7, "RANGE_ATTACK"),
        walk(7, (4, 3)),
        walk(7, (4, 2)),
    ];
    let held = |_: i64, hex: (i32, i32), _: usize| hex == (3, 3) || hex == (4, 3);
    assert_eq!(cross_held_steps(&mut orders, held), 3);
    assert_eq!(
        verbs_and_hexes(&orders),
        [
            ("MOVE_TO", Some((3, 3))),
            ("MOVE_TO", Some((4, 3))),
            ("MOVE_TO", Some((5, 3))),
            ("FORTIFY", None),
            ("RANGE_ATTACK", None),
            ("MOVE_TO", Some((4, 2))),
        ]
    );
}

fn unit(id: i64, kind: &str, x: i32) -> StateUnit {
    StateUnit {
        id,
        kind: kind.into(),
        x,
        y: 3,
        hp: 60.0,
        moves: 2.0,
        ..Default::default()
    }
}

fn board(state: StateSnapshot) -> LiveMirror {
    let snapshot = Snapshot::from_chunks(&[TilesChunk {
        turn: 1,
        width: 20,
        height: 20,
        chunk: 1,
        plots: (0..8)
            .flat_map(|x| (0..8).map(move |y| (x, y)))
            .map(|(x, y)| {
                serde_json::from_value::<Plot>(serde_json::json!({
                    "x": x, "y": y, "t": "TERRAIN_GRASS"
                }))
                .unwrap()
            })
            .collect(),
    }]);
    LiveMirror::new(&snapshot, &state, 2, 1, 250, 0)
}

/// The live board says who holds a hex: a mate on the same stacking layer, not
/// a Builder, and not a mate whose own order to leave comes first.
#[test]
fn a_hex_is_held_by_a_staying_mate_on_the_same_layer() {
    let state = StateSnapshot {
        turn: 1,
        units: vec![
            unit(7, "UNIT_WARRIOR", 3),
            unit(8, "UNIT_ARCHER", 4),
            unit(9, "UNIT_BUILDER", 2),
        ],
        ..Default::default()
    };
    let mirror = board(state);
    let staying = held_on_board(&[], &mirror);
    assert!(staying(7, (4, 3), 0), "the Archer stays");
    assert!(!staying(7, (2, 3), 0), "a Builder shares the hex");
    assert!(!staying(7, (5, 3), 0), "nobody stands there");
    let leaving = held_on_board(&[walk(8, (5, 3))], &mirror);
    assert!(!leaving(7, (4, 3), 1), "the Archer walks off first");
    assert!(leaving(7, (4, 3), 0), "it has not walked off yet");
}

fn crossing_board(own: &str, others: &[&str], hostile: bool) -> LiveMirror {
    let mut mover = unit(7, own, 3);
    mover.hp = 34.0;
    let state = StateSnapshot {
        turn: 142,
        units: vec![mover],
        rivals: vec![StateRival {
            player: 1,
            civ: "CIVILIZATION_ROME".into(),
            at_war: hostile,
            units: others
                .iter()
                .enumerate()
                .map(|(i, k)| unit(7 + i as i64, k, 4 + i as i32))
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    };
    board(state)
}

#[test]
fn a_wounded_crossbowman_crosses_a_peaceful_field_cannon() {
    // Turn 142. The host refused the first step at (15,14) and three
    // queued steps never moved. Both owners can have the same unit id.
    let mirror = crossing_board(
        "UNIT_CROSSBOWMAN",
        &[
            "UNIT_FIELD_CANNON",
            "UNIT_LINE_INFANTRY",
            "UNIT_PIKE_AND_SHOT",
        ],
        false,
    );
    let mut orders = vec![
        walk(7, (4, 3)),
        walk(7, (5, 3)),
        walk(7, (6, 3)),
        walk(7, (7, 3)),
    ];
    let held = held_on_board(&orders, &mirror);
    assert_eq!(cross_held_steps(&mut orders, held), 3);
    assert_eq!(verbs_and_hexes(&orders), [("MOVE_TO", Some((7, 3)))]);
}

#[test]
fn keep_the_legal_stops_and_never_skip_an_attack_or_the_last_step() {
    for (kind, war) in [
        ("UNIT_TRADER", false),
        ("UNIT_APOSTLE", false),
        ("UNIT_FIELD_CANNON", true),
        ("UNIT_BUILDER", true),
    ] {
        let mirror = crossing_board("UNIT_CROSSBOWMAN", &[kind], war);
        let pos = civvis::hex::offset_to_axial(4, 3);
        assert!(!mirror.game.unit_ids_at(pos).is_empty(), "{kind}");
        let held = held_on_board(&[], &mirror);
        assert!(!held(7, (4, 3), 0), "{kind} war={war}");
    }
    let mirror = crossing_board("UNIT_CROSSBOWMAN", &["UNIT_FIELD_CANNON"], false);
    for mut orders in [
        vec![walk(7, (4, 3))],
        vec![walk(7, (4, 3)), act(7, "RANGE_ATTACK"), walk(7, (5, 3))],
    ] {
        let held = held_on_board(&orders, &mirror);
        assert_eq!(cross_held_steps(&mut orders, held), 0);
    }
}

#[test]
fn a_pilgrim_can_cross_a_different_layer_and_must_cross_another_pilgrim() {
    let mirror = crossing_board("UNIT_MISSIONARY", &["UNIT_WARRIOR", "UNIT_APOSTLE"], false);
    let held = held_on_board(&[], &mirror);
    assert!(!held(7, (4, 3), 0));
    assert!(held(7, (5, 3), 1));
}
