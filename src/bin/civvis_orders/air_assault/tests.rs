use super::*;
use civvis::mirror::TilesChunk;

fn order(unit: i64, verb: &str, pos: (i32, i32)) -> Order {
    Order {
        kind: "unit",
        subject: Some(unit),
        verb: Some(verb.into()),
        pos: Some(pos),
    }
}

fn fixture(visible: bool) -> (Vec<Order>, AirCityAssault, Snapshot, BTreeMap<u32, i64>) {
    let target = (11, 8);
    let plan = AirCityAssault {
        target: civvis::hex::offset_to_axial(target.0, target.1),
        cavalry: Some(7),
        spot: civvis::hex::offset_to_axial(9, 8),
        moved_to_spot: true,
        aircraft: vec![20, 21],
    };
    let chunk: TilesChunk = serde_json::from_value(serde_json::json!({
        "turn": 150, "width": 40, "height": 24,
        "plots": [{"x":11,"y":8,"vis":visible}]
    }))
    .unwrap();
    let orders = vec![
        order(7, "MOVE_TO", (9, 8)),
        order(20, "AIR_ATTACK", target),
        order(21, "AIR_ATTACK", target),
        order(7, "MOVE_TO", (10, 8)),
        order(7, "ATTACK", target),
        order(50, "MOVE_TO", (12, 8)),
    ];
    (
        orders,
        plan,
        Snapshot::from_chunks(&[chunk]),
        BTreeMap::from([(7, 7), (20, 20), (21, 21)]),
    )
}

#[test]
fn a_remembered_city_waits_for_the_observed_spot() {
    let (mut orders, plan, snapshot, mapped) = fixture(false);
    assert_eq!(
        defer_followups(&mut orders, Some(&plan), &snapshot, &mapped),
        5
    );
    assert_eq!(orders.len(), 2);
    assert_eq!(orders[0].pos, Some((9, 8)));
    assert_eq!(orders[1].kind, "observe");
}

#[test]
fn visible_city_receives_bombs_before_any_speculative_follow_up() {
    let (mut orders, plan, snapshot, mapped) = fixture(true);
    assert_eq!(
        defer_followups(&mut orders, Some(&plan), &snapshot, &mapped),
        3
    );
    assert_eq!(orders.len(), 4);
    assert!(orders[1..3]
        .iter()
        .all(|order| order.verb.as_deref() == Some("AIR_ATTACK")));
    assert_eq!(orders[3].kind, "observe");
}

/// The volley includes the wing's sorties at the defenders on a breached
/// city's approach, not only those at the city itself.
#[test]
fn approach_sorties_ride_with_the_volley() {
    let (mut orders, plan, snapshot, mapped) = fixture(true);
    orders.insert(3, order(21, "AIR_ATTACK", (12, 9)));
    defer_followups(&mut orders, Some(&plan), &snapshot, &mapped);
    assert!(orders
        .iter()
        .any(|order| order.verb.as_deref() == Some("AIR_ATTACK") && order.pos == Some((12, 9))));
    assert!(
        orders.iter().all(|order| order.subject != Some(50)),
        "other units still wait"
    );
}

#[test]
fn the_post_volley_frame_releases_capture_or_retreat() {
    let (mut orders, mut plan, snapshot, mapped) = fixture(true);
    plan.aircraft.clear();
    assert_eq!(
        defer_followups(&mut orders, Some(&plan), &snapshot, &mapped),
        0
    );
    assert_eq!(orders.len(), 6);
}

#[test]
fn legacy_seats_do_not_invent_a_numeric_replan_budget() {
    let old: civvis::mirror::Seat =
        serde_json::from_value(serde_json::json!({"replan_frames":true})).unwrap();
    let new: civvis::mirror::Seat =
        serde_json::from_value(serde_json::json!({"replan_frames":true,"replan_frame_limit":2}))
            .unwrap();
    assert_eq!(old.replan_frame_limit, None);
    assert_eq!(new.replan_frame_limit, Some(2));
    let mut replay = old;
    super::super::assume_seat_capabilities(&mut replay, &["replan_frame_limit=2".into()]).unwrap();
    assert_eq!(replay.replan_frame_limit, Some(2));
    assert!(super::super::assume_seat_capabilities(
        &mut replay,
        &["replan_frame_limit=unknown".into()]
    )
    .is_err());
}

#[test]
fn a_native_cooldown_is_visible_before_the_assault_is_planned() {
    let mut g = civvis::game::Game::new_full(2, 40, 24, 377301, 300, 0, false);
    let settler = g
        .units
        .values()
        .find(|unit| unit.owner == 1 && unit.kind == "settler")
        .unwrap()
        .id;
    g.current = 1;
    g.apply(1, &civvis::game::Action::FoundCity { unit: settler })
        .unwrap();
    let target = g.cities.values().find(|city| city.owner == 1).unwrap().pos;
    let uid = g
        .units
        .values()
        .find(|unit| unit.owner == 0 && unit.kind == "warrior")
        .unwrap()
        .id;
    g.units.get_mut(&uid).unwrap().kind = civvis::name!("bomber");
    g.at_war.insert((0, 1));
    let mut refusals = super::super::HostOrderRefusals::default();
    refusals.seen.insert(
        (
            "unit".into(),
            Some("AIR_ATTACK".into()),
            Some(20),
            Some(civvis::hex::axial_to_offset(target.0, target.1)),
        ),
        super::super::RefusalRecord {
            strikes: 3,
            reason: "cannot_air_attack".into(),
            until: Some(151),
        },
    );
    let mapped = BTreeMap::from([(uid, 20)]);
    std::sync::Arc::make_mut(&mut g.air_city_fog_only).insert((uid, target));
    apply_cooldowns(&mut g, &mapped, 150, &refusals);
    assert!(g.strike_blocked(uid, target));
    assert!(!g.air_city_fog_only.contains(&(uid, target)));
    g.blocked_strikes = Default::default();
    apply_cooldowns(&mut g, &mapped, 151, &refusals);
    assert!(!g.strike_blocked(uid, target));
}

fn independent() -> (StateSnapshot, LiveMirror, AdvancedAi) {
    let plots = (0..26)
        .flat_map(|x| {
            (0..18).map(move |y| {
                serde_json::json!({
                    "x":x,"y":y,"t":"TERRAIN_GRASS","o":-1,"vis":true
                })
            })
        })
        .collect::<Vec<_>>();
    let chunk: TilesChunk = serde_json::from_value(serde_json::json!({
        "turn":84, "width":26, "height":18, "plots":plots
    }))
    .unwrap();
    let snapshot = Snapshot::from_chunks(&[chunk]);
    let mut state: StateSnapshot = serde_json::from_value(serde_json::json!({
        "turn":84, "frame":0,
        "cities":[{"id":1,"name":"Athens","x":4,"y":8,"pop":10,"defense":55}],
        "units":[
            {"id":20,"kind":"UNIT_BOMBER","x":4,"y":8,"hp":100,"moves":1,"attacks_remaining":1},
            {"id":7,"kind":"UNIT_MUSKETMAN","x":11,"y":9,"hp":75,"moves":2,"attacks_remaining":1,"embarked":false}
        ],
        "rivals":[{"player":1,"civ":"CIVILIZATION_GEORGIA","at_war":true,"met":true,"cities":[
            {"id":2,"name":"Tskhumi","x":11,"y":8,"pop":6,"defense":32,"damage":0,"max_damage":200},
            {"id":3,"name":"Tbilisi","x":19,"y":10,"pop":7,"defense":50}
        ]}]
    })).unwrap();
    state.seat = serde_json::from_value(serde_json::json!({
        "players":2, "local_player":0, "civ":"CIVILIZATION_GREECE",
        "tile_delta":true,"replan_frames":true,"replan_frame_limit":2,"moves_at_turn_start":true
    }))
    .unwrap();
    let mirror = LiveMirror::new(&snapshot, &state, 2, 84, 500, 0);
    let mut ai = AdvancedAi::targeting(civvis::ai::VictoryTarget::Domination);
    super::super::configure_live_bridge(&mut ai, &["air-surge-2"], &[]).unwrap();
    observe(&mut ai, &snapshot, &state);
    // Establish the Conquest plan without handing this aircraft to the
    // coordinated maneuver. The real sortie below comes from the unit loop.
    let mut planning = mirror.game.speculative_clone();
    planning
        .units
        .get_mut(&mirror.uid_of[&20])
        .unwrap()
        .moves_left = 0.0;
    ai.plan_observed_turn(&mut planning, 0);
    assert!(ai.planned_air_city_assault().is_none());
    (state, mirror, ai)
}

fn departures() -> Vec<Order> {
    vec![
        order(20, "AIR_ATTACK", (11, 8)),
        order(7, "MOVE_TO", (11, 10)),
        order(7, "MOVE_TO", (10, 10)),
        order(50, "MOVE_TO", (15, 9)),
    ]
}

#[test]
fn independent_sortie_waits_for_a_fresh_breach_without_ordering_the_attack() {
    let (state, mirror, ai) = independent();
    let mut orders = departures();
    assert_eq!(
        hold_breach_walk(&mut orders, &ai, &mirror, &state, &Default::default()),
        2
    );
    assert_eq!(orders.len(), 3);
    assert_eq!(orders[0].verb.as_deref(), Some("AIR_ATTACK"));
    assert_eq!(orders[1].subject, Some(50));
    assert_eq!(orders[2].kind, "observe");
    assert_eq!(orders[2].verb.as_deref(), Some("AIR_ASSAULT"));
    let cid = mirror
        .game
        .city_at(civvis::hex::offset_to_axial(11, 8))
        .unwrap();
    assert_eq!(mirror.game.cities[&cid].hp, 200);
    assert!(ai.planned_air_city_assault().is_none());
}

#[test]
fn no_independent_wait_without_a_ready_body_and_an_uncommitted_walk() {
    let (state, mirror, ai) = independent();
    for case in [
        "no frame",
        "legacy seat",
        "spent",
        "unknown attacks",
        "escort",
        "peace",
        "no sortie",
        "before sortie",
        "stays nearby",
        "other job",
        "tile needed",
        "another attack",
        "attack refused",
        "no sight",
    ] {
        let mut state = state.clone();
        let mut ai = ai.clone();
        let mut orders = departures();
        let mut refusals = super::super::HostOrderRefusals::default();
        match case {
            "no frame" => state.frame = 2,
            "legacy seat" => state.seat.replan_frame_limit = None,
            "spent" => state.units[1].moves = 0.0,
            "unknown attacks" => state.units[1].attacks_remaining = None,
            "escort" => state.units[1].formation_count = 2,
            "peace" => state.rivals[0].at_war = false,
            "no sortie" => orders[0].verb = Some("REBASE".into()),
            "before sortie" => orders.swap(0, 1),
            "stays nearby" => orders[2].pos = Some((12, 8)),
            "other job" => orders.push(order(7, "ATTACK", (10, 11))),
            "tile needed" => orders[3].pos = Some((11, 9)),
            "another attack" => orders.push(order(50, "ATTACK", (11, 8))),
            "attack refused" => {
                refusals.seen.insert(
                    ("unit".into(), Some("ATTACK".into()), Some(7), Some((11, 8))),
                    super::super::RefusalRecord {
                        strikes: 3,
                        reason: "cannot_attack".into(),
                        until: Some(85),
                    },
                );
            }
            "no sight" => ai.observe_air_assault_frame(BTreeSet::new(), 1),
            _ => unreachable!(),
        }
        let before = orders.len();
        assert_eq!(
            hold_breach_walk(&mut orders, &ai, &mirror, &state, &refusals),
            0,
            "{case}"
        );
        assert_eq!(orders.len(), before, "{case}");
        assert!(orders.iter().all(|o| o.kind != "observe"), "{case}");
    }
}

#[test]
fn a_sortie_must_change_the_city_and_make_an_immediate_capture_safe() {
    let (state, mut mirror, ai) = independent();
    let target = civvis::hex::offset_to_axial(11, 8);
    let cid = mirror.game.city_at(target).unwrap();
    let taker = mirror.uid_of[&7];
    let mut orders = departures();
    let original = mirror.game.speculative_clone();
    for case in [
        "walls stand",
        "already breached",
        "too hurt",
        "bomber spent",
    ] {
        mirror.game = original.speculative_clone();
        match case {
            "walls stand" => mirror.game.cities.get_mut(&cid).unwrap().wall_hp = 400,
            "already breached" => mirror.game.cities.get_mut(&cid).unwrap().hp = 1,
            "too hurt" => mirror.game.units.get_mut(&taker).unwrap().hp = 10,
            "bomber spent" => {
                mirror
                    .game
                    .units
                    .get_mut(&mirror.uid_of[&20])
                    .unwrap()
                    .moves_left = 0.0
            }
            _ => unreachable!(),
        }
        assert_eq!(
            hold_breach_walk(&mut orders, &ai, &mirror, &state, &Default::default()),
            0,
            "{case}"
        );
    }
}

#[test]
fn a_scout_only_observation_requires_the_post_and_its_actual_mover() {
    for case in [
        "actual",
        "other spot",
        "other soldier",
        "missing",
        "already visible",
    ] {
        let (mut orders, mut plan, snapshot, mapped) = fixture(case == "already visible");
        plan.aircraft.clear();
        orders.truncate(1);
        match case {
            "other spot" => orders[0].pos = Some((8, 8)),
            "other soldier" => orders[0].subject = Some(8),
            "missing" => orders.clear(),
            _ => (),
        }
        orders.push(order(50, "MOVE_TO", (8, 7)));
        let before = orders.len();
        let deferred = defer_followups(&mut orders, Some(&plan), &snapshot, &mapped);
        assert_eq!(deferred, 0, "{case}");
        assert_eq!(orders.len(), before + usize::from(case == "actual"));
        assert_eq!(orders[before - 1].subject, Some(50));
        assert_eq!(
            orders.last().unwrap().kind == "observe",
            case == "actual",
            "{case}"
        );
    }
}
