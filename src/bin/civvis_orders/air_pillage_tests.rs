use super::*;
use civvis::mirror::{Snapshot, StateSnapshot, StateUnit};
use serde_json::{json, Value};

fn raid_board(frame: u32, attacks: Option<i32>) -> StateSnapshot {
    StateSnapshot {
        turn: 101,
        frame,
        units: vec![StateUnit {
            id: 44,
            kind: "UNIT_BOMBER".into(),
            attacks_remaining: attacks,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn launch() -> Value {
    json!({"kind":"strike","turn":101,"unit":44,"verb":"AIR_ATTACK","x":62,"y":22})
}

fn raid(before: &StateSnapshot, later: &[StateSnapshot], evidence: &[Value]) -> Verdict {
    raid_with(before, later, evidence, None)
}

fn raid_with(
    before: &StateSnapshot,
    later: &[StateSnapshot],
    evidence: &[Value],
    other: Option<IssuedOrder>,
) -> Verdict {
    let order = IssuedOrder {
        kind: "unit".into(),
        subject: Some(44),
        verb: Some("AIR_ATTACK".into()),
        pos: Some((62, 22)),
    };
    let mut orders = vec![order.clone()];
    orders.extend(other);
    let mut after = before.clone();
    after.turn += 1;
    Readback {
        order: &order,
        turn: before.turn,
        before,
        after: &after,
        tiles: &Snapshot::from_chunks(&[]),
        evidence,
        later: Later {
            states: later,
            same_turn_orders: &orders,
            ..Default::default()
        },
    }
    .verdict()
}

#[test]
fn a_bomber_that_spent_its_strike_over_a_district_has_no_health_bar_to_check() {
    // The Encampment in single-20261224T103652Z-p3, t101. A building
    // can take the raid while the district itself still reads intact.
    let before = raid_board(0, Some(1));
    let later = [raid_board(1, Some(0))];
    assert_eq!(raid(&before, &later, &[launch()]), Verdict::Unverifiable);
    let mut refused = launch();
    refused["kind"] = json!("range_attack_refused");
    assert_eq!(
        raid(&before, &later, &[launch(), refused]),
        Verdict::failed("host_refused_strike")
    );
}

#[test]
fn a_terrain_sortie_needs_its_own_launch_and_a_later_same_seat_attack_drop() {
    let before = raid_board(1, Some(1));
    let spent = raid_board(2, Some(0));
    let failed = Verdict::failed("target_unharmed");
    for (key, value) in [
        ("unit", json!(45)),
        ("turn", json!(100)),
        ("x", json!(61)),
        ("y", json!(21)),
        ("verb", json!("RANGE_ATTACK")),
        ("kind", json!("preview")),
    ] {
        let mut other = launch();
        other[key] = value;
        assert_eq!(
            raid(&before, std::slice::from_ref(&spent), &[other]),
            failed
        );
    }
    let mut other = launch();
    other["x"] = json!(61);
    assert_eq!(
        raid(&before, std::slice::from_ref(&spent), &[launch(), other]),
        failed
    );
    let mut rival = spent.clone();
    rival.seat.local_player += 1;
    let mut tomorrow = spent.clone();
    tomorrow.turn += 1;
    let mut another = spent.clone();
    another.units[0].id += 1;
    let mut replaced = spent.clone();
    replaced.units[0].kind = "UNIT_FIGHTER".into();
    for board in [
        raid_board(1, Some(0)),
        raid_board(2, Some(1)),
        raid_board(2, None),
        raid_board(2, Some(-1)),
        tomorrow,
        another,
        rival,
        replaced,
    ] {
        assert_eq!(raid(&before, &[board], &[launch()]), failed);
    }
    assert_eq!(raid(&raid_board(1, None), &[spent], &[launch()]), failed);
}

fn city_raid(frame: u32, attacks: i32, damage: f64) -> StateSnapshot {
    let mut board = raid_board(frame, Some(attacks));
    board.rivals.push(civvis::mirror::StateRival {
        player: 2,
        cities: vec![civvis::mirror::StateCity {
            id: 655365,
            x: 62,
            y: 22,
            damage,
            max_damage: 200.0,
            wall_damage: 400.0,
            max_wall_damage: 400.0,
            ..Default::default()
        }],
        ..Default::default()
    });
    board
}

#[test]
fn a_city_healing_twenty_hp_overnight_does_not_erase_an_observed_air_strike() {
    let start = city_raid(0, 1, 180.0);
    let hit = city_raid(1, 0, 200.0);
    assert_eq!(raid(&start, &[hit], &[launch()]), Verdict::Verified);
    let mut walls = city_raid(1, 1, 0.0);
    walls.rivals[0].cities[0].wall_damage = 350.0;
    assert_eq!(
        raid(&walls, &[city_raid(2, 0, 0.0)], &[launch()]),
        Verdict::Verified
    );
}

#[test]
fn only_credit_the_city_on_the_same_board_as_the_spent_sortie() {
    let start = city_raid(0, 1, 180.0);
    let hit = city_raid(1, 0, 200.0);
    let failed = Verdict::failed("target_unharmed");
    let mut captured = hit.clone();
    captured.rivals[0].player = 3;
    let mut replaced = hit.clone();
    replaced.rivals[0].cities[0].id += 1;
    let mut different = hit.clone();
    different.units[0].id += 1;
    let mut new_seat = hit.clone();
    new_seat.seat.local_player += 1;
    let mut next_day = hit.clone();
    next_day.turn += 1;
    for board in [
        city_raid(0, 0, 200.0),
        city_raid(1, 1, 200.0),
        city_raid(1, 0, 180.0),
        captured,
        replaced,
        different,
        new_seat,
        next_day,
    ] {
        assert_eq!(raid(&start, &[board], &[launch()]), failed);
    }
    assert_eq!(
        raid(
            &start,
            &[city_raid(1, 0, 180.0), city_raid(2, 1, 200.0)],
            &[launch()]
        ),
        failed
    );
    let later = &[hit];
    for kind in [
        "unit",
        "city_strike",
        "district_strike",
        "encampment_strike",
        "wmd_strike",
    ] {
        let mut competing = IssuedOrder {
            kind: kind.into(),
            subject: Some(45),
            verb: (kind == "unit").then(|| "RANGE_ATTACK".into()),
            pos: Some((62, 22)),
        };
        assert_eq!(
            raid_with(&start, later, &[launch()], Some(competing.clone())),
            failed
        );
        competing.pos = Some((63, 22));
        assert_eq!(
            raid_with(&start, later, &[launch()], Some(competing)),
            Verdict::Verified
        );
    }
    let mut other = launch();
    other["unit"] = json!(45);
    for evidence in [vec![], vec![launch(), launch()], vec![launch(), other]] {
        assert_eq!(raid(&start, later, &evidence), failed);
    }
    let mut refused = launch();
    refused["kind"] = json!("range_attack_refused");
    assert_eq!(
        raid(&start, later, &[launch(), refused]),
        Verdict::failed("host_refused_strike")
    );
    let mut veto = launch();
    veto["kind"] = json!("order_refused");
    assert_eq!(raid(&start, later, &[launch(), veto]), failed);
}
#[test]
fn unchanged_defender_still_counts_against_a_spent_plane() {
    let mut before = raid_board(0, Some(1));
    let later = [raid_board(1, Some(0))];
    before.hostiles.push(StateUnit {
        id: 7,
        x: 62,
        y: 22,
        ..Default::default()
    });
    assert_eq!(
        raid(&before, &later, &[launch()]),
        Verdict::failed("target_unharmed")
    );
}

#[test]
fn air_pillage_crosses_as_the_native_air_attack_operation() {
    let (snapshot, mut state) = tests::local_barbarian_defense_board();
    state.units.iter_mut().find(|u| u.id == 100).unwrap().kind = "UNIT_BOMBER".into();
    let mirror = civvis::mirror::LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
    let unit = *mirror
        .civ6_of
        .iter()
        .find(|(_, native)| **native == 100)
        .unwrap()
        .0;
    // Native t154 repeatedly planned this mission without exporting an order.
    let target = civvis::hex::offset_to_axial(18, 20);
    let order = translate(&Action::AirPillage { unit, target }, &mirror, &state)
        .expect("strategic bombing must reach the native operation");
    assert_eq!(order.kind, "unit");
    assert_eq!(order.subject, Some(100));
    assert_eq!(order.verb.as_deref(), Some("AIR_ATTACK"));
    assert_eq!(order.pos, Some((18, 20)));
}

#[test]
fn air_pillage_without_a_native_aircraft_id_is_not_exported() {
    let (snapshot, state) = tests::local_barbarian_defense_board();
    let mirror = civvis::mirror::LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
    assert!(translate(
        &Action::AirPillage {
            unit: u32::MAX,
            target: (8, 20)
        },
        &mirror,
        &state,
    )
    .is_none());
}

#[test]
fn a_terrain_bombing_cooldown_reaches_the_planning_board_and_expires() {
    let (snapshot, mut state) = tests::local_barbarian_defense_board();
    state
        .units
        .iter_mut()
        .find(|unit| unit.id == 100)
        .unwrap()
        .kind = "UNIT_BOMBER".into();
    let mut mirror = civvis::mirror::LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
    let uid = *mirror
        .civ6_of
        .iter()
        .find(|(_, host)| **host == 100)
        .unwrap()
        .0;
    let target = (8, 8);
    let mut refusals = HostOrderRefusals::default();
    refusals.seen.insert(
        (
            "unit".into(),
            Some("AIR_ATTACK".into()),
            Some(100),
            Some(target),
        ),
        RefusalRecord {
            strikes: 3,
            reason: "host_refused_strike".into(),
            until: Some(210),
        },
    );
    let axial = civvis::hex::offset_to_axial(target.0, target.1);
    assert!(
        mirror.game.map.get(axial).is_some(),
        "the planning board knows this plot"
    );
    assert!(
        mirror.game.city_at(axial).is_none(),
        "this is not a city bombing target"
    );
    air_assault::apply_cooldowns(&mut mirror.game, &mirror.civ6_of, 209, &refusals);
    assert!(mirror.game.strike_blocked(uid, axial));
    mirror.game.blocked_strikes = Default::default();
    air_assault::apply_cooldowns(&mut mirror.game, &mirror.civ6_of, 210, &refusals);
    assert!(!mirror.game.strike_blocked(uid, axial));
}

#[test]
fn bombing_cooldowns_keep_exact_unit_verb_target_and_observation_semantics() {
    let (snapshot, mut state) = tests::local_barbarian_defense_board();
    state
        .units
        .iter_mut()
        .find(|unit| unit.id == 100)
        .unwrap()
        .kind = "UNIT_BOMBER".into();
    let mirror = civvis::mirror::LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
    let uid = *mirror
        .civ6_of
        .iter()
        .find(|(_, host)| **host == 100)
        .unwrap()
        .0;
    let target = (8, 8);
    let axial = civvis::hex::offset_to_axial(target.0, target.1);
    for (kind, verb, subject, pos, until) in [
        ("unit", "RANGE_ATTACK", Some(100), Some(target), Some(210)),
        ("unit", "AIR_ATTACK", Some(101), Some(target), Some(210)),
        ("unit", "AIR_ATTACK", Some(100), None, Some(210)),
        ("unit", "AIR_ATTACK", Some(100), Some(target), None),
        ("unit", "AIR_ATTACK", Some(100), Some(target), Some(209)),
        (
            "city_strike",
            "AIR_ATTACK",
            Some(100),
            Some(target),
            Some(210),
        ),
    ] {
        let mut game = mirror.game.clone();
        let mut refusals = HostOrderRefusals::default();
        refusals.seen.insert(
            (kind.into(), Some(verb.into()), subject, pos),
            RefusalRecord {
                strikes: 3,
                reason: "host_refused_strike".into(),
                until,
            },
        );
        air_assault::apply_cooldowns(&mut game, &mirror.civ6_of, 209, &refusals);
        assert!(
            !game.strike_blocked(uid, axial),
            "{kind} {verb} {subject:?} {pos:?} {until:?}"
        );
    }
}

#[test]
fn bombing_cooldowns_follow_matching_failures_verification_and_expiry() {
    let (snapshot, mut state) = tests::local_barbarian_defense_board();
    state
        .units
        .iter_mut()
        .find(|unit| unit.id == 100)
        .unwrap()
        .kind = "UNIT_BOMBER".into();
    let mirror = civvis::mirror::LiveMirror::new(&snapshot, &state, 4, 1, 250, 0);
    let uid = *mirror
        .civ6_of
        .iter()
        .find(|(_, host)| **host == 100)
        .unwrap()
        .0;
    let target = civvis::hex::offset_to_axial(8, 8);
    assert!(mirror.game.map.get(target).is_some());
    let check = |verdict| OrderCheck {
        order: IssuedOrder {
            kind: "unit".into(),
            subject: Some(100),
            verb: Some("AIR_ATTACK".into()),
            pos: Some((8, 8)),
        },
        verdict,
    };
    let mut refusals = HostOrderRefusals::default();
    let blocked = |refusals: &HostOrderRefusals, turn| {
        let mut game = mirror.game.clone();
        air_assault::apply_cooldowns(&mut game, &mirror.civ6_of, turn, refusals);
        game.strike_blocked(uid, target)
    };
    for _ in 0..2 {
        refusals.observe(&[check(Verdict::Failed("host_refused_strike".into()))], 200);
        assert!(
            !blocked(&refusals, 200),
            "one or two failures must allow a retry"
        );
    }
    refusals.observe(&[check(Verdict::Unverifiable)], 200);
    assert!(
        !blocked(&refusals, 200),
        "ambiguous observations must not count"
    );
    refusals.observe(&[check(Verdict::Failed("host_refused_strike".into()))], 200);
    assert!(blocked(&refusals, 200));
    assert!(blocked(&refusals, 209));
    refusals.observe(&[check(Verdict::Unverifiable)], 205);
    assert!(blocked(&refusals, 209));
    assert!(
        !blocked(&refusals, 210),
        "expiry is a host turn, not a replan frame"
    );
    refusals.observe(&[check(Verdict::Verified)], 205);
    assert!(
        !blocked(&refusals, 205),
        "observed success clears the exact cooldown"
    );
    for _ in 0..2 {
        refusals.observe(&[check(Verdict::Failed("host_refused_strike".into()))], 211);
    }
    refusals.observe(&[check(Verdict::Failed("target_unharmed".into()))], 211);
    assert!(
        !blocked(&refusals, 211),
        "different failure causes do not accumulate"
    );
}
