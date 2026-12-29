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

/// `EMERGENCY_PREVENT_FREE_CITY_BUFF`: live Deity civvis-20261102T101533Z held Indrapura
/// at 33 Loyalty a turn while the others fought to free it, and at 13 from the turn the
/// Emergency was over.
#[cfg(any())]
fn the_city_an_emergency_is_about_gains_its_loyalty() {
    let with = |turn: u32, kind: &str, city: Option<&str>, turns_left: i64| {
        let town = |id: i64, name: &str, x: i32| serde_json::json!({"id": id, "name": name, "x": x, "y": 6, "pop": 5, "loyalty": 60.0});
        let row = serde_json::json!({"type": kind, "target": 0, "members": [3],
            "turns_left": turns_left, "begun": true, "target_city_name": city});
        let state = serde_json::json!({"turn": turn, "emergencies": [row],
            "cities": [town(1, "Mutal", 2), town(2, "Indrapura", 7)]});
        state_from_json(&state.to_string()).unwrap()
    };
    let named = Some("Indrapura");
    let calm = with(90, "EMERGENCY_MILITARY", None, 18);
    let mut mirror = LiveMirror::new(&ground(90), &calm, 4, 0, 250, 0);
    let read = |mirror: &LiveMirror| {
        ["Mutal", "Indrapura"].map(|name| {
            let city = mirror.game.cities.values().find(|city| city.name == name);
            mirror.game.city_loyalty_per_turn(city.unwrap())
        })
    };
    let [home, taken] = read(&mirror);
    for (turn, kind, city, turns_left, held) in [
        (91, "EMERGENCY_MILITARY", named, 18, 20.0),
        (92, "EMERGENCY_CAPTURE_CITY_STATE", named, 0, 20.0),
        (93, "EMERGENCY_MILITARY", named, -2, 0.0),
        (94, "EMERGENCY_NUCLEAR", named, 3, 20.0),
        (95, "EMERGENCY_RELIGIOUS", named, 3, 0.0),
        (96, "EMERGENCY_MILITARY", Some("Kyoto"), 3, 0.0),
    ] {
        mirror.sync(&ground(turn), &with(turn, kind, city, turns_left), 0);
        let [now_home, now_taken] = read(&mirror);
        assert!(
            (now_home - home).abs() < 1e-9,
            "{turn} {kind}: {home} {now_home}"
        );
        assert!(
            (now_taken - taken - held).abs() < 1e-9,
            "{turn} {kind}: {taken} {now_taken}"
        );
    }
}
