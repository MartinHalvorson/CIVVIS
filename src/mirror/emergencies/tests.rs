use super::super::*;

fn ground(turn: u32) -> Snapshot {
    let plots = (0..10)
        .flat_map(|x| (0..10).map(move |y| (x, y)))
        .map(|(x, y)| {
            serde_json::from_value(serde_json::json!({"x":x,"y":y,"t":"TERRAIN_GRASS"})).unwrap()
        })
        .collect();
    Snapshot::from_chunks(&[TilesChunk {
        turn,
        width: 20,
        height: 20,
        chunk: 1,
        plots,
    }])
}

/// `(type, target, members, turns left, begun)`, as the control mod writes it.
type Row<'a> = (&'a str, i64, &'a [i64], i64, bool);

/// Our Swordsman beside one of player 3's, and player 5 further off.
fn state(turn: u32, emergencies: Option<&[Row]>) -> StateSnapshot {
    let swordsman = |id: i64, x: i32, y: i32| serde_json::json!({"id": id, "kind": "UNIT_SWORDSMAN", "x": x, "y": y, "hp": 100});
    let mut state = serde_json::json!({
        "turn": turn,
        "units": [swordsman(100, 4, 4)],
        "rivals": [
            {"player": 3, "civ": "CIVILIZATION_ROME", "at_war": true,
                "units": [swordsman(200, 5, 4)]},
            {"player": 5, "civ": "CIVILIZATION_KONGO", "at_war": true,
                "units": [swordsman(300, 4, 5)]},
        ],
    });
    if let Some(rows) = emergencies {
        state["emergencies"] = rows
            .iter()
            .map(|(kind, target, members, turns_left, begun)| {
                serde_json::json!({"type": kind, "target": target, "members": members,
                    "turns_left": turns_left, "begun": begun})
            })
            .collect();
    }
    state_from_json(&state.to_string()).unwrap()
}

/// What our Swordsman and the two rivals' have in a fight, `[we strike 3,
/// 3 strikes us, we strike 5, 5 strikes us]`, each `(attacker, defender)`.
fn fights(mirror: &LiveMirror) -> [(f64, f64); 4] {
    let ours = mirror.uid_of[&100];
    let [third, fifth] = [200, 300].map(|host| mirror.foreign_uid_of[&host]);
    [(ours, third), (third, ours), (ours, fifth), (fifth, ours)]
        .map(|(a, d)| mirror.game.melee_exchange_strengths(a, d).unwrap())
}

/// The change against `calm`, in the order of `fights`.
fn change(calm: [(f64, f64); 4], now: [(f64, f64); 4]) -> [(f64, f64); 4] {
    std::array::from_fn(|i| (now[i].0 - calm[i].0, now[i].1 - calm[i].1))
}

const NONE: (f64, f64) = (0.0, 0.0);

#[cfg(any())]
fn an_emergency_against_us_weakens_our_units_against_its_members() {
    let first = state(90, Some(&[]));
    let mut mirror = LiveMirror::new(&ground(90), &first, 4, 0, 250, 0);
    let calm = fights(&mirror);
    let mut next = |turn: u32, rows: Option<&[Row]>| {
        mirror.sync(&ground(turn), &state(turn, rows), 0);
        change(calm, fights(&mirror))
    };

    let military: Row = ("EMERGENCY_MILITARY", 0, &[3], 19, true);
    let two = [(-2.0, 0.0), (0.0, -2.0), NONE, NONE];
    assert_eq!(next(91, Some(&[military])), two);
    // An export without the field says nothing; its last turn is a turn.
    assert_eq!(next(92, None), two);
    assert_eq!(
        next(93, Some(&[("EMERGENCY_MILITARY", 0, &[3], 0, true)])),
        two
    );
    // A Betrayal calls on everyone and takes three, on top of the other.
    let betrayal: Row = ("EMERGENCY_BACKSTAB", 0, &[3, 5], 39, true);
    assert_eq!(
        next(94, Some(&[military, betrayal])),
        [(-5.0, 0.0), (0.0, -5.0), (-3.0, 0.0), (0.0, -3.0)]
    );

    // Proposed, over, or of a kind that gives its members no Strength.
    for quiet in [
        ("EMERGENCY_MILITARY", 0, &[3_i64][..], 30, false),
        ("EMERGENCY_MILITARY", 0, &[3], -1, true),
        ("EMERGENCY_CAPTURE_CITY_STATE", 0, &[3], 30, true),
        ("EMERGENCY_WORLD_FAIR", 0, &[3], 30, true),
        ("EMERGENCY_NUCLEAR", 7, &[3], 30, true),
    ] {
        assert_eq!(next(95, Some(&[quiet])), [NONE; 4], "{quiet:?}");
    }
}

#[cfg(any())]
fn an_emergency_we_joined_weakens_its_target() {
    let first = state(90, Some(&[]));
    let calm = fights(&LiveMirror::new(&ground(90), &first, 4, 0, 250, 0));
    let joined = state(90, Some(&[("EMERGENCY_NUCLEAR", 3, &[0, 5], 12, true)]));
    let mirror = LiveMirror::new(&ground(90), &joined, 4, 0, 250, 0);
    assert_eq!(
        change(calm, fights(&mirror)),
        [(0.0, -2.0), (-2.0, 0.0), NONE, NONE]
    );
}
