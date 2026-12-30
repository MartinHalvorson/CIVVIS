use super::*;
use civvis::mirror::{
    Snapshot, StateCity, StateGovernor, StateGreatPerson, StateMinor, StateRival, StateSnapshot,
    StateTradeRoute, StateUnit, TilesChunk,
};

/// The modules that judge orders. Their kinds and verbs are not ours to send.
const JUDGES: &[&str] = &[
    "board_changes.rs",
    "host_log.rs",
    "order_audit.rs",
    "readback.rs",
    "unit_readback.rs",
    "verification.rs",
];

/// The source of everything that writes an order: `civvis_orders.rs` and the
/// modules beside it, so that an order moved into a module of its own is still
/// seen. Left out are the tests and the [`JUDGES`].
fn order_writers() -> String {
    let bin = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bin");
    let mut source = include_str!("../civvis_orders.rs").to_string();
    let mut folders = vec![bin.join("civvis_orders")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).expect("the bridge's modules are readable") {
            let path = entry.expect("a readable folder entry").path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if name.ends_with(".rs") && !name.ends_with("tests.rs") && !JUDGES.contains(&&*name) {
                source.push('\n');
                source.push_str(&std::fs::read_to_string(&path).expect("a readable module"));
            }
        }
    }
    source
}

/// Source text without its comments: they quote verbs, and they quote ordinary
/// shouted words too ("ZERO captures"), which a scan for literals cannot tell apart.
fn without_comments(source: &str) -> String {
    let code = |line: &'_ str| match line.find("//") {
        Some(at) if line[..at].matches('"').count().is_multiple_of(2) => line[..at].to_string(),
        _ => line.to_string(),
    };
    source.lines().map(code).collect::<Vec<_>>().join("\n")
}

/// The part of the translation table that writes units' orders: the table without
/// the calls that make an order of another kind, and the verbs of a Builder's work.
/// What a new arm says is therefore a unit's verb unless its call says otherwise.
fn unit_orders_of_the_table() -> String {
    let mut table = without_comments(include_str!("translation.rs"));
    for call in ["player(", "minor(", "dispose(", "seat(", "order("] {
        let mut from = 0;
        while let Some(start) = table[from..].find(call).map(|at| from + at) {
            from = start + call.len();
            if table[from..].trim_start().starts_with("\"unit\"") {
                continue;
            }
            let mut depth = 1;
            let closes = |ch: char| {
                depth += i32::from(ch == '(') - i32::from(ch == ')');
                depth == 0
            };
            let end = table[from..].find(closes).expect("a call that closes");
            table.replace_range(from..from + end, "");
        }
    }
    let names = include_str!("translation/names.rs");
    let improve = names.split("fn civ6_improve_verb(").nth(1);
    let improve = improve.and_then(|rest| rest.split("\n}\n").next());
    table + improve.expect("the verbs of a Builder's work")
}

fn order(
    kind: &str,
    subject: Option<i64>,
    verb: Option<&str>,
    pos: Option<(i32, i32)>,
) -> IssuedOrder {
    IssuedOrder {
        kind: kind.to_string(),
        subject,
        verb: verb.map(str::to_string),
        pos,
    }
}

fn unit(id: i64, kind: &str, x: i32, y: i32) -> StateUnit {
    StateUnit {
        id,
        kind: kind.to_string(),
        x,
        y,
        hp: 100.0,
        ..StateUnit::default()
    }
}

fn city(id: i64, x: i32, y: i32, producing: Option<&str>) -> StateCity {
    StateCity {
        id,
        name: format!("city-{id}"),
        x,
        y,
        producing: producing.map(str::to_string),
        ..StateCity::default()
    }
}

fn frame(turn: u32) -> StateSnapshot {
    StateSnapshot {
        turn,
        ..StateSnapshot::default()
    }
}

fn no_tiles() -> Snapshot {
    Snapshot::from_chunks(&[])
}

fn check(
    order: &IssuedOrder,
    before: &StateSnapshot,
    after: &StateSnapshot,
    evidence: &[serde_json::Value],
) -> Verdict {
    verify_order(order, before.turn, before, after, &no_tiles(), evidence)
}

fn failed(why: &str) -> Verdict {
    Verdict::Failed(why.to_string())
}

#[test]
fn one_alpine_promotion_cannot_verify_both_a_request_and_its_refused_repeat() {
    let verb = "PROMOTE:PROMOTION_ALPINE";
    let request = order("unit", Some(327684), Some(verb), None);
    let mut ranger = unit(327684, "UNIT_RANGER", 38, 14);
    ranger.promotions = Some(Vec::new());
    let frames = [1, 2].map(|look| PendingOrders {
        turn: 7,
        frame: look,
        before: StateSnapshot {
            turn: 7,
            frame: look,
            units: vec![ranger.clone()],
            ..Default::default()
        },
        orders: vec![request.clone()],
    });
    ranger.promotions = Some(vec!["PROMOTION_ALPINE".into()]);
    let mut after = frame(8);
    after.units.push(ranger);
    let judge = |evidence: &[serde_json::Value]| {
        let answer = HostAnswer {
            after: &after,
            tiles: &no_tiles(),
            evidence,
            states: &[],
            arrivals: &host_move_postconditions::ArrivalLog::default(),
        };
        judge_turn(&frames, &answer)
            .into_iter()
            .flatten()
            .map(|check| check.verdict)
            .collect::<Vec<_>>()
    };
    let mut refusal = serde_json::json!({
        "kind": "order_refused", "ctx": "agent", "turn": 7, "frame": 2, "unit": 327684,
        "verb": verb, "why": "cannot_promote_PROMOTION_ALPINE"
    });
    let refused = failed("promotion_refused");
    assert_eq!(
        judge(std::slice::from_ref(&refusal)),
        [Verdict::Verified, refused.clone()]
    );
    refusal["frame"] = 1.into();
    assert_eq!(
        judge(std::slice::from_ref(&refusal)),
        [refused, Verdict::Verified]
    );
    // An unrelated refusal cannot decide which duplicate took effect.
    for (key, value) in [
        ("turn", 6.into()),
        ("ctx", "other".into()),
        ("unit", 327685.into()),
        ("verb", "PROMOTE:PROMOTION_RANGER".into()),
        ("frame", 0.into()),
    ] {
        let mut other = refusal.clone();
        other[key] = value;
        assert_eq!(
            judge(&[other]),
            [Verdict::Unverifiable, Verdict::Unverifiable]
        );
    }
    assert_eq!(
        check(&request, &frames[0].before, &after, &[]),
        Verdict::Verified
    );
    assert_eq!(check(&request, &after, &after, &[]), Verdict::Unverifiable);
}

#[test]
fn a_repaired_wall_proves_the_one_turn_project_ran() {
    let repair = order(
        "produce",
        Some(65_536),
        Some("PROJECT_REPAIR_OUTER_DEFENSES"),
        None,
    );
    let mut before = frame(86);
    before.cities = vec![city(65_536, 20, 20, Some("BUILDING_LIBRARY"))];
    before.cities[0].wall_damage = 32.0;

    let mut repaired = frame(87);
    repaired.cities = vec![city(65_536, 20, 20, None)];
    assert_eq!(check(&repair, &before, &repaired, &[]), Verdict::Verified);

    let mut still_broken = frame(87);
    still_broken.cities = vec![city(65_536, 20, 20, None)];
    still_broken.cities[0].wall_damage = 32.0;
    assert_eq!(
        check(&repair, &before, &still_broken, &[]),
        failed("producing=nothing")
    );

    let mut building_on = frame(87);
    building_on.cities = vec![city(65_536, 20, 20, Some("BUILDING_LIBRARY"))];
    assert_eq!(
        check(&repair, &before, &building_on, &[]),
        failed("producing=BUILDING_LIBRARY"),
        "the old item still in the queue means the host refused"
    );
}

#[test]
fn a_project_leaving_the_queue_proves_only_what_the_frame_shows() {
    let verb = "PROJECT_ENHANCE_DISTRICT_HOLY_SITE";
    let project = order("produce", Some(65_536), Some(verb), None);

    let mut running = frame(18);
    running.cities = vec![city(65_536, 20, 20, Some(verb))];
    let mut first_order = frame(18);
    first_order.cities = vec![city(65_536, 20, 20, None)];
    let mut idle = frame(19);
    idle.cities = vec![city(65_536, 20, 20, None)];

    assert_eq!(check(&project, &running, &idle, &[]), Verdict::Verified);
    assert_eq!(
        check(&project, &first_order, &idle, &[]),
        Verdict::Unverifiable,
        "finished and refused look the same from here"
    );

    let mut replaced = frame(19);
    replaced.cities = vec![city(65_536, 20, 20, Some("UNIT_WARRIOR"))];
    assert_eq!(
        check(&project, &running, &replaced, &[]),
        failed("producing=UNIT_WARRIOR")
    );
}

#[test]
fn a_bought_unit_that_already_walked_away_is_still_bought() {
    let buy = order(
        "purchase_faith",
        Some(65_536),
        Some("UNIT_MISSIONARY"),
        None,
    );
    let mut before = frame(67);
    before.cities = vec![city(65_536, 20, 20, Some("BUILDING_LIBRARY"))];
    before.faith = 170;

    // Income beat the price, and the unit has already left the city.
    let mut walked = frame(68);
    walked.cities = vec![city(65_536, 20, 20, Some("BUILDING_LIBRARY"))];
    walked.faith = 179;
    walked.units = vec![unit(8, "UNIT_MISSIONARY", 26, 20)];
    assert_eq!(check(&buy, &before, &walked, &[]), Verdict::Verified);

    let mut nothing = frame(68);
    nothing.cities = vec![city(65_536, 20, 20, Some("BUILDING_LIBRARY"))];
    nothing.faith = 179;
    assert_eq!(check(&buy, &before, &nothing, &[]), failed("not_bought"));
}

#[test]
fn excavation_accepts_native_pending_artifact_without_builder_charges() {
    let mut before = frame(166);
    before.seat.local_player = 0;
    let mut actor = unit(6_946_833, "UNIT_ARCHAEOLOGIST", 11, 27);
    actor.build_charges = Some(0);
    before.units.push(actor);
    let mut after = before.clone();
    after.turn = 167;
    let dig = order("unit", Some(6_946_833), Some("EXCAVATE"), None);
    assert_eq!(check(&dig, &before, &after, &[]), failed("no_improvement"));
    let witness = serde_json::json!({
        "kind": "artifact_extraction_pending", "unit": 6_946_833,
        "artifact": 42, "turn": 166, "player": 0
    });
    assert_eq!(check(&dig, &before, &after, &[witness]), Verdict::Verified);
}

#[test]
fn excavation_witness_cannot_credit_other_units_turns_or_operations() {
    let mut before = frame(166);
    before.seat.local_player = 0;
    let mut actor = unit(6_946_833, "UNIT_ARCHAEOLOGIST", 11, 27);
    actor.build_charges = Some(0);
    before.units.push(actor);
    let mut after = before.clone();
    after.turn = 167;
    let dig = order("unit", Some(6_946_833), Some("EXCAVATE"), None);
    let witness = serde_json::json!({
        "kind": "artifact_extraction_pending", "unit": 6_946_833,
        "artifact": 42, "turn": 166, "player": 0
    });
    for (field, value) in [
        ("unit", serde_json::json!(92)),
        ("player", serde_json::json!(1)),
        ("player", serde_json::json!(null)),
        ("turn", serde_json::json!(165)),
        ("turn", serde_json::json!(167)),
        ("artifact", serde_json::json!(-1)),
        ("artifact", serde_json::json!(null)),
        ("artifact", serde_json::json!("42")),
        ("kind", serde_json::json!("deal_closed")),
    ] {
        let mut unrelated = witness.clone();
        unrelated[field] = value;
        assert_eq!(
            check(&dig, &before, &after, &[unrelated]),
            failed("no_improvement"),
            "must attribute the extraction: {field}"
        );
    }
    let farm = order(
        "unit",
        Some(6_946_833),
        Some("IMPROVE:IMPROVEMENT_FARM"),
        None,
    );
    assert_eq!(
        check(&farm, &before, &after, std::slice::from_ref(&witness)),
        failed("no_improvement")
    );
    before.seat.local_player = -1;
    assert_eq!(
        check(&dig, &before, &after, std::slice::from_ref(&witness)),
        failed("no_improvement")
    );
    before.seat.local_player = 0;
    before.units[0].kind = "UNIT_BUILDER".into();
    after.units[0].kind = "UNIT_BUILDER".into();
    assert_eq!(
        check(&dig, &before, &after, &[witness]),
        failed("no_improvement")
    );
}

#[test]
fn excavation_pending_witness_reaches_live_order_settlement() {
    let dir = std::env::temp_dir().join(format!("civvis-excavation-native-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let events = dir.join("events.jsonl");
    std::fs::write(
        &events,
        "{\"kind\": \"artifact_extraction_pending\", \"unit\": 6946833, \"artifact\": 42, \"turn\": 166, \"player\": 0}\n",
    )
    .unwrap();
    let mut before = frame(166);
    before.seat.local_player = 0;
    let mut actor = unit(6_946_833, "UNIT_ARCHAEOLOGIST", 11, 27);
    actor.build_charges = Some(0);
    before.units.push(actor);
    let mut after = before.clone();
    after.turn = 167;
    let mut pending = vec![PendingOrders {
        turn: 166,
        frame: 0,
        orders: vec![order("unit", Some(6_946_833), Some("EXCAVATE"), None)],
        before,
    }];
    let rows = settle_pending_orders(
        &mut pending,
        &events,
        &after,
        &no_tiles(),
        &mut HostOrderRefusals::default(),
    );
    assert!(pending.is_empty());
    assert!(rows
        .iter()
        .any(|row| row.kind == "order_verified" && row.subject == Some(6_946_833)));
    assert!(!rows.iter().any(|row| row.kind == "order_failed"));
    std::fs::remove_dir_all(dir).unwrap();
}

fn event(json: &str) -> serde_json::Value {
    serde_json::from_str(json).expect("test event is JSON")
}

#[test]
fn a_move_is_verified_by_the_unit_standing_closer_not_by_the_return_code() {
    let mut before = frame(42);
    before.units = vec![unit(7, "UNIT_SETTLER", 13, 11)];
    let walk = order("unit", Some(7), Some("MOVE_TO"), Some((17, 11)));

    let mut closer = frame(43);
    closer.units = vec![unit(7, "UNIT_SETTLER", 15, 11)];
    assert_eq!(check(&walk, &before, &closer, &[]), Verdict::Verified);

    let mut arrived = frame(43);
    arrived.units = vec![unit(7, "UNIT_SETTLER", 17, 11)];
    assert_eq!(check(&walk, &before, &arrived, &[]), Verdict::Verified);

    // The measured case: `applied = true`, no refusal, and the settler at
    // (12,9) — farther from (14,11) than it started.
    let mut away = frame(43);
    away.units = vec![unit(7, "UNIT_SETTLER", 9, 11)];
    assert_eq!(check(&walk, &before, &away, &[]), failed("moved_away"));

    let mut stood = frame(43);
    stood.units = vec![unit(7, "UNIT_SETTLER", 13, 11)];
    assert_eq!(check(&walk, &before, &stood, &[]), failed("did_not_move"));
}

#[test]
fn a_move_superseded_by_a_later_same_turn_replan_is_not_a_host_noop() {
    let mut before = frame(42);
    before.units = vec![unit(7, "UNIT_WARRIOR", 13, 11)];
    let walk = order("unit", Some(7), Some("MOVE_TO"), Some((17, 11)));
    let mut after = frame(43);
    // The later frame replanned this unit, but the next-turn snapshot
    // leaves it at the same distance from the earlier target. A position
    // diff alone cannot tell that from a host-side no-op.
    after.units = vec![unit(7, "UNIT_WARRIOR", 13, 11)];

    assert_eq!(
        verify_order_later(
            &walk,
            before.turn,
            &before,
            &after,
            &no_tiles(),
            &[],
            Later {
                moved: true,
                ..Later::default()
            },
        ),
        failed("superseded_by_move")
    );
}

#[test]
fn a_successful_replan_cannot_credit_the_path_the_host_refused() {
    use serde_json::json;

    // The Courser could not go to (8, 25). The next plan sent it
    // to (8, 24), closer to the original goal than its starting tile.
    let walk = |to| order("unit", Some(7), Some("MOVE_TO"), Some(to));
    let mut before = frame(88);
    before.frame = 1;
    before.units = vec![unit(7, "UNIT_COURSER", 8, 22)];
    let refused = json!({
        "kind":"order_refused","turn":88,"frame":2,"issued_frame":1,"unit":7,
        "verb":"MOVE_TO","why":"move_no_path","issued_want":[8,25],"at":[8,22]
    });
    let judge = |event: serde_json::Value, y, repeated| {
        let orders = [walk((8, 25)), walk((8, if repeated { 25 } else { y }))];
        let mut after = frame(89);
        after.units = vec![unit(7, "UNIT_COURSER", 8, y)];
        verify_order_later(
            &orders[0],
            88,
            &before,
            &after,
            &no_tiles(),
            &[event],
            Later {
                moved: true,
                same_turn_orders: &orders,
                ..Default::default()
            },
        )
    };
    for y in [20, 24] {
        assert_eq!(
            judge(refused.clone(), y, false),
            failed("host_refused_no_path")
        );
    }
    assert_eq!(judge(refused.clone(), 25, false), Verdict::Verified);
    assert_eq!(judge(refused.clone(), 24, true), Verdict::Verified);
    for (field, value) in [
        ("issued_frame", json!(0)),
        ("issued_want", json!([8, 24])),
        ("frame", json!(0)),
        ("after_fallback", json!(true)),
        ("unit", json!(8)),
        ("turn", json!(87)),
        ("at", json!([8, 23])),
        ("why", json!("move_no_moves_this_turn")),
    ] {
        let mut other = refused.clone();
        other[field] = value;
        assert_eq!(judge(other, 24, false), Verdict::Verified, "{field}");
    }
}

#[test]
fn a_detour_never_confirms_the_route_blocked_to_prevent_a_war() {
    // The Galley stayed still through two refusals. Its third route ended
    // closer to the first target and farther from the second.
    let id = 2818059;
    let mut before = frame(79);
    before.units = vec![unit(id, "UNIT_GALLEY", 27, 21)];
    let mut after = frame(80);
    after.units = vec![unit(id, "UNIT_GALLEY", 26, 24)];
    let blocked = |issued: u32, want: [i32; 2], y: i32| {
        serde_json::json!({
            "kind":"order_refused","turn":79,"frame":issued,"unit":id,
            "verb":"MOVE_TO","why":"would_declare_war:3","x":25,"y":y,
            "issued_frame":issued,"issued_want":want,"at":[27,21]
        })
    };
    let evidence = [blocked(0, [25, 23], 23), blocked(1, [25, 20], 19)];
    let sail = |to| order("unit", Some(id), Some("MOVE_TO"), Some(to));
    let first = sail((25, 23));
    let second = sail((25, 20));
    let safe = sail((26, 24));
    for (issued, leg) in [(0, &first), (1, &second)] {
        before.frame = issued;
        assert_eq!(
            check(leg, &before, &after, &evidence),
            failed("would_declare_war")
        );
    }
    // Deferred execution still belongs to the issuing frame.
    let mut deferred = evidence[1].clone();
    deferred["frame"] = serde_json::json!(2);
    deferred["why"] = serde_json::json!("would_declare_war:3,5");
    assert_eq!(
        check(&second, &before, &after, &[deferred]),
        failed("would_declare_war")
    );
    let mut arrival = after.clone();
    arrival.units = vec![unit(id, "UNIT_GALLEY", 25, 20)];
    assert_eq!(
        check(&second, &before, &arrival, &evidence),
        Verdict::Verified
    );
    before.frame = 2;
    assert_eq!(check(&safe, &before, &after, &evidence), Verdict::Verified);
    assert_eq!(check(&first, &before, &after, &evidence), Verdict::Verified);
    before.frame = 0;
    for (key, value) in [
        ("turn", serde_json::json!(78)),
        ("unit", serde_json::json!(42)),
        ("verb", serde_json::json!("ATTACK")),
        ("issued_want", serde_json::json!([25, 24])),
        ("issued_frame", serde_json::Value::Null),
        ("after_fallback", serde_json::json!(true)),
        ("why", serde_json::json!("would_declare_war:")),
    ] {
        let mut other = evidence[0].clone();
        other[key] = value;
        assert_eq!(check(&first, &before, &after, &[other]), Verdict::Verified);
    }
}

#[test]
fn a_native_first_waypoint_refusal_does_not_name_the_unattempted_tail() {
    // Verified Gilgamesh duel 181627Z t57. Cart 1507338 had two
    // ordered steps, once the first one was blocked the second never ran.
    let mut before = frame(57);
    before.units = vec![unit(1507338, "UNIT_SUMERIAN_WAR_CART", 25, 13)];
    let mut after = before.clone();
    after.turn = 58;
    let rejected = order("unit", Some(1507338), Some("MOVE_TO"), Some((25, 14)));
    let tail = order("unit", Some(1507338), Some("MOVE_TO"), Some((24, 15)));
    let evidence = [serde_json::json!({
        "kind":"order_refused","turn":57,"frame":0,"unit":1507338,
        "verb":"MOVE_TO","why":"move_no_path","x":25,"y":14,"at":[25,13]
    })];
    assert_eq!(
        check(&rejected, &before, &after, &evidence),
        failed("host_refused_no_path")
    );
    assert_eq!(
        check(&tail, &before, &after, &evidence),
        failed("did_not_move")
    );
    before.frame = 1;
    assert_eq!(
        check(&rejected, &before, &after, &evidence),
        failed("did_not_move")
    );
}

#[test]
fn a_queued_capped_native_noop_retains_its_issuing_frame_and_original_target() {
    let mut before = frame(57);
    before.frame = 1;
    before.units = vec![unit(7, "UNIT_SCOUT", 10, 10)];
    let mut after = before.clone();
    after.turn = 58;
    let issued = order("unit", Some(7), Some("MOVE_TO"), Some((13, 10)));
    let other = order("unit", Some(7), Some("MOVE_TO"), Some((11, 10)));
    let evidence = [serde_json::json!({
        "kind":"move_noop","turn":57,"frame":2,"unit":7,"why":"no_path",
        "from":[10,10],"want":[11,10],"issued_frame":1,"issued_want":[13,10]
    })];
    assert_eq!(
        check(&issued, &before, &after, &evidence),
        failed("host_noop_capped_no_path")
    );
    assert_eq!(
        check(&other, &before, &after, &evidence),
        failed("did_not_move")
    );
    before.frame = 2;
    assert_eq!(
        check(&issued, &before, &after, &evidence),
        failed("did_not_move")
    );
}

#[test]
fn a_settler_safety_rewrite_verifies_the_host_sent_leg() {
    let mut before = frame(50);
    before.units = vec![unit(7, "UNIT_SETTLER", 21, 21)];
    let walk = order("unit", Some(7), Some("MOVE_TO"), Some((21, 20)));

    let mut after = frame(51);
    after.units = vec![unit(7, "UNIT_SETTLER", 22, 22)];
    let evidence = vec![event(
        r#"{"kind":"settler_capture_escape","turn":50,"settler":7,"want":[21,20],"sent":[22,22]}"#,
    )];
    assert_eq!(
        check(&walk, &before, &after, &evidence),
        Verdict::Verified,
        "the bridge's safety rewrite is successful actuation even when it retreats"
    );
}

#[test]
fn a_settler_consumed_by_its_own_founding_verifies_both_orders() {
    let mut before = frame(30);
    before.units = vec![unit(7, "UNIT_SETTLER", 12, 19)];
    let mut after = frame(31);
    after.cities = vec![city(65_536, 12, 19, Some("UNIT_WARRIOR"))];

    let walk = order("unit", Some(7), Some("MOVE_TO"), Some((12, 19)));
    let found = order("unit", Some(7), Some("FOUND_CITY"), None);
    assert_eq!(check(&walk, &before, &after, &[]), Verdict::Verified);
    assert_eq!(check(&found, &before, &after, &[]), Verdict::Verified);

    let mut still_no_city = frame(31);
    still_no_city.units = vec![unit(7, "UNIT_SETTLER", 12, 19)];
    assert_eq!(
        check(&found, &before, &still_no_city, &[]),
        failed("no_city")
    );
}

#[test]
fn a_city_elsewhere_does_not_prove_the_settler_founded_on_the_ordered_site() {
    // The replay asked for (16, 27) on turn 76. The host added (17, 28).
    let mut before = frame(76);
    before.units.push(unit(3997726, "UNIT_SETTLER", 17, 28));
    let mut after = frame(77);
    after.cities.push(city(65_536, 17, 28, None));
    let request = order("unit", Some(3997726), Some("FOUND_CITY"), Some((16, 27)));
    assert_eq!(check(&request, &before, &after, &[]), failed("no_city"));
    // A loss elsewhere can offset the new city in the count.
    before.cities.push(city(65_537, 20, 30, None));
    after.cities = vec![city(65_536, 16, 27, None)];
    assert_eq!(check(&request, &before, &after, &[]), Verdict::Verified);
    before.cities = after.cities.clone();
    after.cities.push(city(65_538, 21, 30, None));
    assert_eq!(check(&request, &before, &after, &[]), failed("no_city"));
}

#[test]
fn a_legacy_founding_with_no_known_site_does_not_get_credit_for_city_growth() {
    let mut before = frame(30);
    let mut after = frame(31);
    after.cities.push(city(65_536, 12, 19, None));
    let legacy = order("unit", Some(7), Some("FOUND_CITY"), None);
    assert_eq!(check(&legacy, &before, &after, &[]), Verdict::Unverifiable);
    before.units.push(unit(7, "UNIT_SETTLER", 13, 19));
    assert_eq!(check(&legacy, &before, &after, &[]), Verdict::Unverifiable);
}

#[test]
fn a_single_new_city_cannot_verify_two_pending_founding_orders() {
    let request = order("unit", Some(7), Some("FOUND_CITY"), Some((12, 19)));
    let mut frames = [0, 1].map(|look| PendingOrders {
        turn: 30,
        frame: look,
        before: StateSnapshot {
            turn: 30,
            frame: look,
            units: vec![unit(7, "UNIT_SETTLER", 12, 19)],
            ..Default::default()
        },
        orders: vec![request.clone()],
    });
    let mut after = frame(31);
    after.cities.push(city(65_536, 12, 19, None));
    let judge = |frames: &[PendingOrders]| {
        let answer = HostAnswer {
            after: &after,
            tiles: &no_tiles(),
            evidence: &[],
            states: &[],
            arrivals: &host_move_postconditions::ArrivalLog::default(),
        };
        judge_turn(frames, &answer)
            .into_iter()
            .flatten()
            .map(|check| check.verdict)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        judge(&frames),
        [Verdict::Unverifiable, Verdict::Unverifiable]
    );
    frames[1].orders[0].pos = None;
    assert_eq!(
        judge(&frames),
        [Verdict::Unverifiable, Verdict::Unverifiable]
    );
    frames[1].orders[0].pos = Some((13, 19));
    assert_eq!(judge(&frames), [Verdict::Verified, failed("no_city")]);
    frames[1].orders[0] = request;
    frames[1].before.cities = after.cities.clone();
    assert_eq!(judge(&frames), [Verdict::Verified, failed("no_city")]);
}

#[test]
fn an_attack_requires_its_own_targeted_combat_record() {
    let mut before = frame(50);
    before.units = vec![unit(7, "UNIT_ARCHER", 10, 10)];
    let mut enemy = unit(900, "UNIT_WARRIOR", 11, 10);
    enemy.player = 3;
    before.hostiles = vec![enemy.clone()];
    let strike = order("unit", Some(7), Some("RANGE_ATTACK"), Some((11, 10)));

    let mut wounded = frame(51);
    wounded.units = before.units.clone();
    let mut hurt = enemy.clone();
    hurt.hp = 70.0;
    wounded.hostiles = vec![hurt];
    assert_eq!(
        check(&strike, &before, &wounded, &[]),
        failed("attacker_unproven")
    );

    let mut killed = frame(51);
    killed.units = before.units.clone();
    assert_eq!(
        check(&strike, &before, &killed, &[]),
        failed("attacker_unproven")
    );

    let mut untouched = frame(51);
    untouched.units = before.units.clone();
    untouched.hostiles = vec![enemy.clone()];
    assert_eq!(
        check(&strike, &before, &untouched, &[]),
        failed("target_unharmed")
    );
    let combat = event(
        r#"{"kind":"combat","turn":50,"attacker":{"id":7,"player":0},"defender":{"id":900,"x":11,"y":10}}"#,
    );
    assert_eq!(
        check(&strike, &before, &untouched, &[combat]),
        Verdict::Verified
    );
}

#[test]
fn a_native_reserve_release_is_neither_a_hit_nor_a_host_refusal() {
    let mut before = frame(46);
    before.units = vec![unit(1_245_192, "UNIT_WARRIOR", 20, 17)];
    let mut enemy = unit(786_433, "UNIT_SWORDSMAN", 20, 18);
    enemy.player = 3;
    before.hostiles = vec![enemy];
    let mut after = frame(47);
    after.units = before.units.clone();
    let strike = order("unit", Some(1_245_192), Some("ATTACK"), Some((20, 18)));
    let release = event(
        r#"{"kind":"strike_reserve_released","turn":46,"frame":0,"unit":1245192,"verb":"ATTACK","x":20,"y":18,"target":786433}"#,
    );
    assert_eq!(
        check(&strike, &before, &after, std::slice::from_ref(&release)),
        Verdict::Unverifiable
    );
    let mut other_plot = release.clone();
    other_plot["x"] = 21.into();
    assert_eq!(
        check(&strike, &before, &after, &[other_plot]),
        failed("attacker_unproven")
    );
    let mut old_turn = release.clone();
    old_turn["turn"] = 45.into();
    assert_eq!(
        check(&strike, &before, &after, &[old_turn]),
        failed("attacker_unproven")
    );
    let other_verb = order(
        "unit",
        Some(1_245_192),
        Some("RANGE_ATTACK"),
        Some((20, 18)),
    );
    assert_eq!(
        check(&other_verb, &before, &after, std::slice::from_ref(&release)),
        failed("attacker_unproven")
    );
    let later_request =
        event(r#"{"kind":"strike","turn":46,"unit":1245192,"verb":"ATTACK","x":20,"y":18}"#);
    assert_eq!(
        check(&strike, &before, &after, &[release.clone(), later_request]),
        failed("attacker_unproven")
    );
    let native_refusal = event(r#"{"kind":"war_refused","turn":46,"unit":1245192,"x":20,"y":18}"#);
    assert_eq!(
        check(&strike, &before, &after, &[release.clone(), native_refusal]),
        failed("would_declare_war")
    );
    let combat = event(
        r#"{"kind":"combat","turn":46,"attacker":{"id":1245192,"player":0},"defender":{"id":786433,"x":20,"y":18}}"#,
    );
    assert_eq!(
        check(&strike, &before, &after, &[release, combat]),
        Verdict::Verified
    );
}

#[test]
fn production_and_purchases_are_read_off_the_city() {
    let mut before = frame(10);
    before.cities = vec![city(65_536, 20, 20, Some("UNIT_WARRIOR"))];
    before.gold = 200;
    let produce = order("produce", Some(65_536), Some("BUILDING_MONUMENT"), None);
    let purchase = order(
        "purchase",
        Some(65_536),
        Some("UNIT_BUILDER"),
        Some((0, -1)),
    );

    let mut queued = frame(11);
    queued.cities = vec![city(65_536, 20, 20, Some("BUILDING_MONUMENT"))];
    queued.gold = 210;
    assert_eq!(check(&produce, &before, &queued, &[]), Verdict::Verified);
    assert_eq!(
        check(&purchase, &before, &queued, &[]),
        failed("not_bought")
    );

    let mut ignored = frame(11);
    ignored.cities = vec![city(65_536, 20, 20, Some("UNIT_WARRIOR"))];
    ignored.gold = 210;
    assert_eq!(
        check(&produce, &before, &ignored, &[]),
        failed("producing=UNIT_WARRIOR")
    );

    let mut bought = frame(11);
    bought.cities = vec![city(65_536, 20, 20, Some("UNIT_WARRIOR"))];
    bought.units = vec![unit(8, "UNIT_BUILDER", 20, 20)];
    bought.gold = 210;
    assert_eq!(check(&purchase, &before, &bought, &[]), Verdict::Verified);

    // A completed item counts as much as a queued one.
    let mut finished = frame(11);
    let mut done = city(65_536, 20, 20, Some("UNIT_WARRIOR"));
    done.buildings = vec!["BUILDING_MONUMENT".to_string()];
    finished.cities = vec![done];
    assert_eq!(check(&produce, &before, &finished, &[]), Verdict::Verified);
}

#[test]
fn a_purchased_unit_cannot_verify_a_same_turn_production_order() {
    let mut before = frame(30);
    before.cities = vec![city(65_536, 20, 20, Some("UNIT_SETTLER"))];

    let mut after = frame(31);
    after.cities = before.cities.clone();
    after.units = vec![unit(8, "UNIT_WARRIOR", 20, 20)];

    let produce = order("produce", Some(65_536), Some("UNIT_WARRIOR"), None);
    let purchase = order(
        "purchase",
        Some(65_536),
        Some("UNIT_WARRIOR"),
        Some((0, -1)),
    );
    let pending = PendingOrders {
        turn: 30,
        frame: 0,
        orders: vec![produce.clone(), purchase.clone()],
        before: before.clone(),
    };

    // Without a sibling purchase, the new unit remains valid completion
    // evidence for the production postcondition.
    assert_eq!(check(&produce, &before, &after, &[]), Verdict::Verified);

    let checks = judge_alone(
        &pending,
        &after,
        &no_tiles(),
        &[],
        &pending.orders,
        &[],
        LaterFrames::default(),
    );
    assert_eq!(checks[0].order, produce);
    assert_eq!(
        checks[0].verdict,
        failed("unit_appearance_ambiguous_purchase")
    );
    assert_eq!(checks[1].order, purchase);
    assert_eq!(checks[1].verdict, Verdict::Verified);
}

#[test]
fn a_later_same_turn_fortify_frame_proves_a_transient_fortify() {
    let mut before = frame(30);
    before.units = vec![unit(7, "UNIT_WARRIOR", 20, 20)];

    // The next turn has already cleared the transient fortified state by
    // moving this unit, so the ordinary next-turn postcondition alone
    // would report `not_fortified`.
    let mut after = frame(31);
    after.units = vec![unit(7, "UNIT_WARRIOR", 21, 20)];

    // Frame 1 is emitted after frame 0's FORTIFY has reached the host.
    let mut same_turn = frame(30);
    same_turn.frame = 1;
    let mut fortified = unit(7, "UNIT_WARRIOR", 20, 20);
    fortified.fortified = true;
    fortified.fortify_turns = 1;
    same_turn.units = vec![fortified];

    let pending = PendingOrders {
        turn: 30,
        frame: 0,
        orders: vec![order("unit", Some(7), Some("FORTIFY"), None)],
        before,
    };
    let later = later_fortified_units(&[same_turn.clone()], 30, pending.frame);
    let checks = judge_alone(
        &pending,
        &after,
        &no_tiles(),
        &[],
        &pending.orders,
        &[],
        LaterFrames {
            fortified: later.clone(),
            ..Default::default()
        },
    );
    assert_eq!(checks[0].verdict, Verdict::Verified);

    // Evidence from the frame on which the order was issued is not enough
    // to prove that the host accepted it.
    assert!(later_fortified_units(&[same_turn], 30, 1).is_empty());

    // A repeat FORTIFY issued after the unit was already fortified remains
    // a failure even if that old state is visible on a later frame.
    let mut already_fortified = frame(30);
    let mut old = unit(7, "UNIT_WARRIOR", 20, 20);
    old.fortified = true;
    old.fortify_turns = 1;
    already_fortified.units = vec![old];
    let repeated = PendingOrders {
        turn: 30,
        frame: 0,
        orders: vec![order("unit", Some(7), Some("FORTIFY"), None)],
        before: already_fortified,
    };
    let checks = judge_alone(
        &repeated,
        &after,
        &no_tiles(),
        &[],
        &repeated.orders,
        &[],
        LaterFrames {
            fortified: later.clone(),
            ..Default::default()
        },
    );
    assert_eq!(checks[0].verdict, failed("not_fortified"));

    // ⚠⚠ A FORTIFY THE DECIDER ITSELF OVERRODE IS NOT A BRIDGE FAILURE.
    // `not_fortified` is the second-largest failure reason on the ledger —
    // 3124 of 5193 FORTIFY orders over the runs of 2026-08-30 — and 95% of
    // them had a MOVE_TO for the same unit in the same turn, 61% of those
    // issued AFTER the fortify. Reading that as `not_fortified` sends an
    // auditor after an actuation bug that is not there.
    let mut movable = frame(30);
    movable.units = vec![unit(7, "UNIT_WARRIOR", 20, 20)];
    let overridden = PendingOrders {
        turn: 30,
        frame: 0,
        orders: vec![order("unit", Some(7), Some("FORTIFY"), None)],
        before: movable,
    };
    let mut walked_away = std::collections::BTreeSet::new();
    walked_away.insert(7);
    let checks = judge_alone(
        &overridden,
        &after,
        &no_tiles(),
        &[],
        &overridden.orders,
        &[],
        LaterFrames {
            moved: walked_away.clone(),
            ..Default::default()
        },
    );
    assert_eq!(
        checks[0].verdict,
        failed("superseded_by_move"),
        "the decider walked this unit away after asking it to dig in"
    );
}

#[test]
fn an_exact_native_fortify_refusal_cannot_get_credit_from_the_later_board() {
    let fortify = order("unit", Some(327_683), Some("FORTIFY"), None);
    let mut before = frame(20);
    before.units = vec![unit(327_683, "UNIT_WARRIOR", 37, 16)];
    let mut after = frame(21);
    after.units = before.units.clone();
    let refusal = event(
        r#"{"ctx":"agent","kind":"order_refused","verb":"FORTIFY",
            "why":"cannot_FORTIFY","turn":20,"frame":0,"unit":327683,"moves":3,"max_moves":3}"#,
    );

    assert_eq!(
        check(&fortify, &before, &after, std::slice::from_ref(&refusal)),
        failed("host_refused_fortify")
    );
    after.units[0].fortify_turns = 2;
    assert_eq!(
        check(&fortify, &before, &after, std::slice::from_ref(&refusal)),
        failed("host_refused_fortify"),
        "a later state change does not prove that the refused request started"
    );

    for (key, wrong) in [
        ("turn", serde_json::json!(21)),
        ("frame", serde_json::json!(1)),
        ("frame", serde_json::Value::Null),
        ("unit", serde_json::json!(655_361)),
        ("kind", serde_json::json!("order_failed")),
        ("verb", serde_json::json!("ALERT")),
        ("why", serde_json::json!("queue_prior_not_arrived")),
        ("ctx", serde_json::json!("not-the-agent")),
    ] {
        let mut unrelated = refusal.clone();
        unrelated[key] = wrong;
        assert_eq!(
            check(&fortify, &before, &after, &[unrelated]),
            Verdict::Verified,
            "an event with the wrong {key} must not supersede fortification evidence"
        );
    }
    after.units[0].fortify_turns = 0;
    assert_eq!(
        check(&fortify, &before, &after, &[]),
        failed("not_fortified")
    );
}

#[test]
fn a_later_same_turn_policy_replan_is_not_a_missing_card_failure() {
    let before = frame(64);
    let mut after = frame(65);
    after.policies = vec![
        "POLICY_CHARISMATIC_LEADER".to_string(),
        "POLICY_COLONIZATION".to_string(),
        "POLICY_FEUDAL_CONTRACT".to_string(),
        "POLICY_URBAN_PLANNING".to_string(),
    ];
    let earlier = order(
        "policy_deck",
        None,
        Some("POLICY_CHARISMATIC_LEADER,POLICY_COLONIZATION,POLICY_GOD_KING,POLICY_URBAN_PLANNING"),
        None,
    );
    let later = order(
            "policy_deck",
            None,
            Some(
                "POLICY_CHARISMATIC_LEADER,POLICY_COLONIZATION,POLICY_FEUDAL_CONTRACT,POLICY_URBAN_PLANNING",
            ),
            None,
        );
    let pending = PendingOrders {
        turn: 64,
        frame: 0,
        orders: vec![earlier.clone()],
        before: before.clone(),
    };
    let later_pending = PendingOrders {
        turn: 64,
        frame: 2,
        orders: vec![later.clone()],
        before,
    };

    assert_eq!(
        check(&earlier, &pending.before, &after, &[]),
        failed("missing=POLICY_GOD_KING"),
        "without same-turn context, the final state correctly lacks the old card"
    );
    let superseded = |later: PendingOrders, after: &StateSnapshot| {
        let answer = HostAnswer {
            after,
            tiles: &no_tiles(),
            evidence: &[],
            states: &[],
            arrivals: &Default::default(),
        };
        LaterFrames::of(&pending, &[later], &answer).policy_deck
    };
    assert!(superseded(later_pending, &after));
    let checks = judge_alone(
        &pending,
        &after,
        &no_tiles(),
        &[],
        &pending.orders,
        &[],
        LaterFrames {
            policy_deck: true,
            ..Default::default()
        },
    );
    assert_eq!(checks[0].verdict, failed("superseded_by_policy_deck"));

    // A later deck that did not land must not hide a genuine missing card.
    let mut unchanged = after.clone();
    unchanged.policies = vec![
        "POLICY_CHARISMATIC_LEADER".to_string(),
        "POLICY_COLONIZATION".to_string(),
        "POLICY_URBAN_PLANNING".to_string(),
    ];
    let not_landed = PendingOrders {
        turn: 64,
        frame: 2,
        orders: vec![later],
        before: pending.before.clone(),
    };
    assert!(!superseded(not_landed, &unchanged));

    let deferred = event(
        r#"{"kind":"policy_deck_deferred","turn":64,"desired":["POLICY_CHARISMATIC_LEADER","POLICY_COLONIZATION","POLICY_GOD_KING","POLICY_URBAN_PLANNING"],"why":"same_turn_transaction_in_flight"}"#,
    );
    assert!(EVIDENCE_KINDS.contains(&"policy_deck_deferred"));
    assert_eq!(
        policy_deck_deferred_reason(std::slice::from_ref(&deferred), 64, &earlier).as_deref(),
        Some("deferred_same_turn_transaction_in_flight")
    );
    assert_eq!(
        check(
            &earlier,
            &pending.before,
            &after,
            std::slice::from_ref(&deferred)
        ),
        failed("deferred_same_turn_transaction_in_flight"),
        "the host's deferred transaction reason is more precise than a missing-card diff"
    );
}

#[test]
fn combat_policy_requires_host_acknowledgement_and_names_lethal_refusals() {
    let before = frame(7);
    let after = frame(8);
    let policy = order("combat_policy", None, Some("DOOMED_BLOW_VETO"), None);
    assert!(EVIDENCE_KINDS.contains(&"combat_policy_applied"));
    assert!(EVIDENCE_KINDS.contains(&"strike_survival_refused"));
    assert_eq!(
        check(&policy, &before, &after, &[]),
        failed("combat_policy_not_acknowledged")
    );
    let ack = event(r#"{"kind":"combat_policy_applied","turn":7,"policy":"DOOMED_BLOW_VETO"}"#);
    assert_eq!(check(&policy, &before, &after, &[ack]), Verdict::Verified);
    let stale = event(r#"{"kind":"combat_policy_applied","turn":6,"policy":"DOOMED_BLOW_VETO"}"#);
    assert_eq!(
        check(&policy, &before, &after, &[stale]),
        failed("combat_policy_not_acknowledged")
    );
    let refusal = event(r#"{"kind":"strike_survival_refused","turn":7,"unit":10,"x":31,"y":42}"#);
    assert_eq!(
        strike_refusal_reason(std::slice::from_ref(&refusal), 7, 10, Some((31, 42))).as_deref(),
        Some("lethal_host_preview")
    );
    assert_eq!(
        strike_refusal_reason(&[refusal], 7, 11, Some((31, 42))),
        None
    );
}

#[test]
fn a_bought_plot_is_verified_by_its_owner_on_the_board() {
    let mut before = frame(20);
    before.seat.local_player = 4;
    let mut after = frame(21);
    after.seat.local_player = 4;
    let buy = order("buy_plot", Some(65_536), None, Some((5, 6)));
    let tiles = |owner: i32| {
        let chunk: TilesChunk = serde_json::from_str(&format!(
            r#"{{"turn":21,"width":10,"height":10,"plots":[{{"x":5,"y":6,"o":{owner}}}]}}"#
        ))
        .expect("a tiles chunk parses");
        Snapshot::from_chunks(&[chunk])
    };
    assert_eq!(
        verify_order(&buy, 20, &before, &after, &tiles(4), &[]),
        Verdict::Verified
    );
    assert_eq!(
        verify_order(&buy, 20, &before, &after, &tiles(-1), &[]),
        failed("plot_not_owned")
    );
    assert_eq!(
        verify_order(&buy, 20, &before, &after, &no_tiles(), &[]),
        failed("plot_unseen")
    );
}

#[test]
fn an_envoy_is_verified_by_the_city_state_count() {
    let minor = |envoys: i64| StateMinor {
        player: 9,
        envoys,
        ..StateMinor::default()
    };
    let mut before = frame(60);
    before.minors = vec![minor(1)];
    let envoy = order("envoy", Some(9), Some("GIVE_INFLUENCE_TOKEN"), None);
    let mut placed = frame(61);
    placed.minors = vec![minor(2)];
    assert_eq!(check(&envoy, &before, &placed, &[]), Verdict::Verified);
    let mut held = frame(61);
    held.minors = vec![minor(1)];
    assert_eq!(
        check(&envoy, &before, &held, &[]),
        failed("envoys_unchanged")
    );
}

/// A denouncement is verified by the host's own `GetDenounceTurn` on the
/// next frame (#2590 exports it as `our_denounce_turn`), never by the
/// session having been asked.
#[test]
fn a_denouncement_is_verified_by_the_hosts_own_denounce_turn() {
    let rival = |since: Option<i64>| StateRival {
        player: 2,
        our_denounce_turn: since,
        ..StateRival::default()
    };
    let mut before = frame(80);
    before.rivals = vec![rival(Some(-1))];
    let denounce = order("denounce", Some(2), Some("DENOUNCE"), None);

    let mut after = frame(81);
    after.rivals = vec![rival(Some(80))];
    assert_eq!(check(&denounce, &before, &after, &[]), Verdict::Verified);

    after.rivals = vec![rival(Some(-1))];
    assert_eq!(
        check(&denounce, &before, &after, &[]),
        failed("not_denounced")
    );

    after.rivals = vec![rival(None)];
    assert_eq!(
        check(&denounce, &before, &after, &[]),
        Verdict::Unverifiable,
        "an older mod that does not export the turn cannot answer"
    );

    after.rivals = Vec::new();
    assert_eq!(
        check(&denounce, &before, &after, &[]),
        failed("player_unseen")
    );
}

/// The planner's alliance is proven by either step landing: ALLIED on the
/// next frame, or the declared friendship it asked first.
#[test]
fn an_alliance_is_verified_by_the_alliance_or_the_friendship_it_asked() {
    let rival = |state: &str, since: Option<i64>| StateRival {
        player: 2,
        diplomatic_state: Some(state.to_string()),
        friendship_turn: since,
        ..StateRival::default()
    };
    let mut before = frame(120);
    before.rivals = vec![rival("DIPLO_STATE_DECLARED_FRIEND", Some(100))];
    let alliance = order("alliance", Some(2), Some("ALLIANCE_RESEARCH"), None);
    let mut after = frame(121);
    after.rivals = vec![rival("DIPLO_STATE_ALLIED", Some(100))];
    assert_eq!(check(&alliance, &before, &after, &[]), Verdict::Verified);
    after.rivals = vec![rival("DIPLO_STATE_DECLARED_FRIEND", Some(120))];
    assert_eq!(
        check(&alliance, &before, &after, &[]),
        Verdict::Verified,
        "the friendship step landed"
    );
    after.rivals = vec![rival("DIPLO_STATE_DECLARED_FRIEND", Some(100))];
    assert_eq!(check(&alliance, &before, &after, &[]), failed("not_allied"));
    after.rivals = vec![rival("DIPLO_STATE_FRIENDLY", None)];
    assert_eq!(check(&alliance, &before, &after, &[]), failed("not_allied"));
    after.rivals = Vec::new();
    assert_eq!(
        check(&alliance, &before, &after, &[]),
        failed("player_unseen")
    );
}

/// Alliance orders cross only on a lane that sends its own
/// ([`AdvancedAi::lane_alliances_cross`]); the rest of the batch always does.
#[test]
fn alliance_orders_cross_only_on_a_lane_that_sends_them() {
    let batch = || {
        vec![
            Order {
                kind: "alliance",
                subject: Some(2),
                verb: Some("ALLIANCE_RESEARCH".to_string()),
                pos: None,
            },
            Order {
                kind: "sell",
                subject: Some(2),
                verb: Some("RESOURCE_DYES=1".to_string()),
                pos: Some((56, 0)),
            },
        ]
    };
    let mut kept = batch();
    assert_eq!(drop_off_lane_alliances(true, None, &mut kept), 0);
    assert_eq!(kept.len(), 2);
    let mut orders = batch();
    assert_eq!(drop_off_lane_alliances(false, None, &mut orders), 1);
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].kind, "sell");
}

/// `military-alliance-shield-2`: the shield's own `ALLIANCE_MILITARY` ask
/// crosses on every lane; a stock ask beside it, another kind to the same
/// rival, or a military ask to another rival does not.
#[test]
fn the_shields_military_alliance_crosses_on_every_lane() {
    let alliance = |subject: i64, verb: &str| Order {
        kind: "alliance",
        subject: Some(subject),
        verb: Some(verb.to_string()),
        pos: None,
    };
    let mut orders = vec![
        alliance(3, "ALLIANCE_MILITARY"),
        alliance(3, "ALLIANCE_RESEARCH"),
        alliance(4, "ALLIANCE_MILITARY"),
    ];
    assert_eq!(
        drop_off_lane_alliances(false, Some((3, "ALLIANCE_MILITARY")), &mut orders),
        2
    );
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].subject, Some(3));
    assert_eq!(orders[0].verb.as_deref(), Some("ALLIANCE_MILITARY"));
    // No shield ask this turn: every alliance order is held.
    let mut orders = vec![alliance(3, "ALLIANCE_MILITARY")];
    assert_eq!(drop_off_lane_alliances(false, None, &mut orders), 1);
    // `military-alliance-shield-2`: its Economic ask crosses, and only it.
    let mut orders = vec![
        alliance(3, "ALLIANCE_ECONOMIC"),
        alliance(3, "ALLIANCE_MILITARY"),
    ];
    assert_eq!(
        drop_off_lane_alliances(false, Some((3, "ALLIANCE_ECONOMIC")), &mut orders),
        1
    );
    assert_eq!(orders[0].verb.as_deref(), Some("ALLIANCE_ECONOMIC"));
}

/// A friendship is verified by the host's own `GetDeclaredFriendshipTurn`
/// on the next frame; a refusal reads the same as a session never opened.
#[test]
fn a_friendship_is_verified_by_the_hosts_own_friendship_turn() {
    let rival = |since: Option<i64>| StateRival {
        player: 2,
        friendship_turn: since,
        ..StateRival::default()
    };
    let mut before = frame(80);
    before.rivals = vec![rival(Some(-1))];
    let friendship = order("friendship", Some(2), Some("DECLARE_FRIEND"), None);

    let mut after = frame(81);
    after.rivals = vec![rival(Some(80))];
    assert_eq!(check(&friendship, &before, &after, &[]), Verdict::Verified);

    // Refused, or a friendship older than the ask.
    for since in [-1, 50] {
        after.rivals = vec![rival(Some(since))];
        assert_eq!(
            check(&friendship, &before, &after, &[]),
            failed("not_friends")
        );
    }

    after.rivals = vec![rival(None)];
    assert_eq!(
        check(&friendship, &before, &after, &[]),
        Verdict::Unverifiable,
        "an older mod that does not export the turn cannot answer"
    );

    after.rivals = Vec::new();
    assert_eq!(
        check(&friendship, &before, &after, &[]),
        failed("player_unseen")
    );
}

#[test]
fn renewal_needs_a_declared_friendship_even_when_the_turn_matches() {
    // civvis-20261224T012700Z: Macedon's friendship expired before the
    // t72 request. The host already reported 72 while the rival was Neutral.
    let rival = |state: &str| StateRival {
        player: 1,
        friendship_turn: Some(72),
        diplomatic_state: Some(state.into()),
        ..StateRival::default()
    };
    let mut before = frame(72);
    before.rivals = vec![rival("DIPLO_STATE_NEUTRAL")];
    let mut after = frame(73);
    let friendship = order("friendship", Some(1), Some("DECLARE_FRIEND"), None);
    let alliance = order("alliance", Some(1), Some("ALLIANCE_RESEARCH"), None);

    for state in [
        "DIPLO_STATE_UNFRIENDLY",
        "DIPLO_STATE_NEUTRAL",
        "DIPLO_STATE_FRIENDLY",
    ] {
        after.rivals = vec![rival(state)];
        assert_eq!(
            check(&friendship, &before, &after, &[]),
            failed("not_friends")
        );
        assert_eq!(check(&alliance, &before, &after, &[]), failed("not_allied"));
    }
    // A successful renewal can keep that very same date too.
    for state in ["DIPLO_STATE_DECLARED_FRIEND", "DIPLO_STATE_ALLIED"] {
        after.rivals = vec![rival(state)];
        assert_eq!(check(&friendship, &before, &after, &[]), Verdict::Verified);
        assert_eq!(check(&alliance, &before, &after, &[]), Verdict::Verified);
    }
    after.rivals[0].diplomatic_state = None;
    after.rivals[0].at_war = true;
    assert_eq!(
        check(&friendship, &before, &after, &[]),
        failed("not_friends")
    );
}

#[test]
fn a_trade_requires_the_right_session_and_the_original_request() {
    use serde_json::json;
    use std::slice::from_ref;

    let sale = order("sell", Some(2), Some("OPEN_BORDERS"), Some((26, 0)));
    let buy = order("buy", Some(2), Some("OPEN_BORDERS"), Some((26, 0)));
    let before = frame(80);
    let after = frame(81);
    let verify = |events: &[serde_json::Value]| check(&sale, &before, &after, events);
    let legacy = json!({"kind":"deal_session", "target":2, "phase":"answered", "turn":80});
    assert_eq!(verify(from_ref(&legacy)), Verdict::Unverifiable);
    let reply = json!({
        "kind":"deal_session", "target":2, "phase":"answered", "turn":81,
        "asked_turn":80, "session_kind":"sell", "asked_verb":"OPEN_BORDERS"
    });
    assert_eq!(verify(from_ref(&reply)), Verdict::Verified);
    assert_eq!(
        check(&buy, &before, &after, from_ref(&reply)),
        failed("no_deal_response")
    );
    for (key, different) in [
        ("target", json!(3)),
        ("target", json!(null)),
        ("asked_turn", json!(79)),
        ("session_kind", json!("alliance")),
        ("session_kind", json!("peace")),
        ("asked_verb", json!("RESOURCE_IRON=10")),
        ("phase", json!("opening")),
    ] {
        let mut other = reply.clone();
        other[key] = different;
        assert_eq!(verify(&[other]), failed("no_deal_response"), "{key}");
    }
    for kind in ["deal_closed", "deal_declined"] {
        let mut event = json!({"kind":kind, "turn":81, "asked_turn":80, "from":2,
            "direction":"sell", "asked_verb":"OPEN_BORDERS"});
        assert_eq!(verify(&[legacy.clone(), event.clone()]), Verdict::Verified);
        event["direction"] = json!("buy");
        assert_eq!(verify(from_ref(&event)), failed("no_deal_response"));
        assert_eq!(
            check(&buy, &before, &after, from_ref(&event)),
            Verdict::Verified
        );
        event["direction"] = json!("sell");
        event["asked_verb"] = json!("RESOURCE_IRON=10");
        assert_eq!(verify(&[event]), failed("no_deal_response"));
    }
}

#[test]
fn a_captive_reply_does_not_confirm_a_citrus_bid_on_the_same_turn() {
    use serde_json::json;

    let before = frame(138);
    let after = frame(139);
    let captive = order("buy", Some(3), Some("CAPTIVE"), Some((26, 26)));
    let citrus = order("buy", Some(3), Some("RESOURCE_CITRUS"), Some((26, 26)));
    let offer = json!({"kind":"deal_offer", "turn":138, "target":3, "direction":"buy",
        "verb":"CAPTIVE", "submitted":true});
    for kind in ["deal_declined", "deal_closed"] {
        let reply = json!({"kind":kind, "turn":138, "from":3, "direction":"buy"});
        let read =
            |order: &IssuedOrder, sent| check(order, &before, &after, &[reply.clone(), sent]);
        assert_eq!(read(&captive, offer.clone()), Verdict::Verified);
        assert_eq!(read(&citrus, offer.clone()), Verdict::Unverifiable);
        for (key, value) in [
            ("target", json!(4)),
            ("turn", json!(137)),
            ("submitted", json!(false)),
        ] {
            let mut unrelated = offer.clone();
            unrelated[key] = value;
            assert_eq!(read(&citrus, unrelated), Verdict::Verified);
        }
        // Only the legacy reply is ambiguous. The later one names its ask.
        let mut identified = reply.clone();
        identified["asked_verb"] = json!("RESOURCE_CITRUS");
        assert_eq!(
            check(
                &citrus,
                &before,
                &after,
                &[offer.clone(), reply, identified]
            ),
            Verdict::Verified
        );
    }
}

#[test]
fn diplomacy_is_verified_by_the_answer_and_the_war_flag() {
    let rival = |at_war: bool| StateRival {
        player: 2,
        at_war,
        ..StateRival::default()
    };
    let mut before = frame(80);
    before.rivals = vec![rival(true)];
    let sale = order("sell", Some(2), Some("FAVOR=10"), Some((60, 0)));
    let peace = order("peace", Some(2), Some("MAKE_PEACE"), None);
    let war = order("war", Some(2), Some("DECLARE_FORMAL_WAR"), None);

    let mut after = frame(81);
    after.rivals = vec![rival(true)];
    assert_eq!(
        check(&sale, &before, &after, &[]),
        failed("no_deal_response")
    );
    let closed = event(r#"{"kind":"deal_closed","turn":80,"from":2,"gold":60}"#);
    assert_eq!(check(&sale, &before, &after, &[closed]), Verdict::Verified);
    let declined = event(r#"{"kind":"deal_declined","turn":80,"from":2}"#);
    assert_eq!(
        check(&sale, &before, &after, &[declined]),
        Verdict::Verified
    );
    let other_party = event(r#"{"kind":"deal_closed","turn":80,"from":5}"#);
    assert_eq!(
        check(&sale, &before, &after, &[other_party]),
        failed("no_deal_response")
    );

    assert_eq!(
        check(&peace, &before, &after, &[]),
        failed("no_peace_response")
    );
    let accepted = event(r#"{"kind":"peace_response","turn":80,"target":2,"accepted":true}"#);
    assert_eq!(
        check(&peace, &before, &after, std::slice::from_ref(&accepted)),
        failed("still_at_war")
    );
    let mut at_peace = frame(81);
    at_peace.rivals = vec![rival(false)];
    assert_eq!(
        check(&peace, &before, &at_peace, &[accepted]),
        Verdict::Verified
    );
    assert_eq!(check(&peace, &before, &at_peace, &[]), Verdict::Verified);
    let refused = event(r#"{"kind":"peace_response","turn":80,"target":2,"accepted":false}"#);
    assert_eq!(
        check(&peace, &before, &after, std::slice::from_ref(&refused)),
        failed("peace_declined")
    );
    assert_eq!(
        check(&peace, &before, &at_peace, &[refused]),
        failed("peace_declined"),
        "the refused offer must not get credit for an independent peace"
    );

    let mut calm = frame(80);
    calm.rivals = vec![rival(false)];
    assert_eq!(check(&war, &calm, &after, &[]), Verdict::Verified);
    assert_eq!(check(&war, &calm, &at_peace, &[]), failed("not_at_war"));
}

#[test]
fn an_unanswered_single_player_peace_is_pending_only_while_it_is_in_the_outbox() {
    use serde_json::json;

    let peace = order("peace", Some(1), Some("MAKE_PEACE"), Some((9, 0)));
    let mut before = frame(180);
    before.rivals.push(StateRival {
        player: 1,
        at_war: true,
        ..StateRival::default()
    });
    let mut after = before.clone();
    after.turn += 1;
    let treaty = json!({"type":"AGREEMENT","name":"MAKE_PEACE","duration":0});
    let sent = json!({"kind":"deal_answer","ctx":"agent","verb":"PEACE","turn":180,
        "session":"CIVVIS_SOLO_ASK","to":1,"to_kind":"civvis","sent":true,"pending_from_us":true});
    let offer = json!({"to":1,"to_kind":"civvis","id":670015434,"proposed_turn":180,"pending_turns":1,
        "give":[treaty,{"type":"GOLD","duration":30,"amount":1}],"get":[treaty]});
    after.deals = Some(json!({"v":1,"outgoing":[offer]}));
    let read = |state: &StateSnapshot, sent| check(&peace, &before, state, &[sent]);
    assert_eq!(read(&after, sent.clone()), Verdict::Unverifiable);
    let silence = failed("no_peace_response");
    assert_eq!(check(&peace, &before, &after, &[]), silence);
    for (key, value) in [
        ("to", json!(2)),
        ("turn", json!(179)),
        ("sent", json!(false)),
        ("pending_from_us", json!(false)),
        ("verb", json!("PROPOSE")),
        ("session", json!("MAKE_DEAL")),
    ] {
        let mut other = sent.clone();
        other[key] = value;
        assert_eq!(read(&after, other), silence, "{key}");
    }
    for (key, value) in [
        ("to", json!(2)),
        ("to_kind", json!("person")),
        ("proposed_turn", json!(179)),
        ("get", json!([])),
        ("give", json!([{"type":"AGREEMENT","name":"OPEN_BORDERS"}])),
    ] {
        let mut other = after.clone();
        other.deals.as_mut().unwrap()["outgoing"][0][key] = value;
        assert_eq!(read(&other, sent.clone()), silence, "{key}");
    }
    let no = json!({"kind":"peace_response","turn":181,"target":1,"accepted":false});
    assert_eq!(
        check(&peace, &before, &after, &[sent.clone(), no]),
        failed("peace_declined")
    );
    after.rivals[0].at_war = false;
    assert_eq!(read(&after, sent), Verdict::Verified);
}

#[test]
fn peace_needs_enactment_or_a_native_war_to_peace_transition() {
    let peace = order("peace", Some(2), Some("MAKE_PEACE"), None);
    let mut before = frame(80);
    before.rivals.push(StateRival {
        player: 2,
        at_war: true,
        ..StateRival::default()
    });
    let mut still_at_war = before.clone();
    still_at_war.turn = 81;
    let unseen = frame(81);
    let evidence = |turn: u32, target: i64, enacted: bool, at_war: bool| {
        serde_json::json!({
            "kind": "peace_result", "turn": turn, "target": target,
            "accepted": true, "enacted": enacted, "at_war": at_war,
        })
    };

    assert_eq!(
        check(&peace, &before, &unseen, &[evidence(80, 2, true, false)]),
        Verdict::Verified,
        "an explicit native readback is evidence when the next board omits the rival"
    );
    for invalid in [
        evidence(79, 2, true, false),
        evidence(81, 2, true, false),
        evidence(80, 3, true, false),
        evidence(80, 2, false, false),
        evidence(80, 2, true, true),
    ] {
        assert_eq!(
            check(&peace, &before, &still_at_war, &[invalid]),
            failed("no_peace_response"),
            "cannot credit a different offer, rival, or non-enacted result"
        );
    }
    let accepted =
        event(r#"{"kind":"peace_response","turn":81,"target":2,"accepted":true,"enacted":false}"#);
    assert_eq!(
        check(&peace, &before, &unseen, std::slice::from_ref(&accepted)),
        Verdict::Unverifiable
    );
    assert_eq!(
        check(&peace, &before, &still_at_war, &[accepted]),
        failed("still_at_war"),
        "an acceptance callback may arrive on the next turn without enacting peace"
    );
    for invalid in [
        event(r#"{"kind":"peace_response","turn":79,"target":2,"accepted":false}"#),
        event(r#"{"kind":"peace_response","turn":82,"target":2,"accepted":false}"#),
        event(r#"{"kind":"peace_response","turn":80,"target":3,"accepted":false}"#),
        event(r#"{"kind":"peace_response","turn":80,"accepted":false}"#),
        event(r#"{"kind":"peace_response","turn":80,"target":2}"#),
    ] {
        assert_eq!(
            check(&peace, &before, &still_at_war, &[invalid]),
            failed("no_peace_response")
        );
    }

    let minor = |at_war| StateMinor {
        player: 2,
        at_war,
        ..StateMinor::default()
    };
    let mut before_minor = frame(80);
    before_minor.minors.push(minor(true));
    let mut after_minor = frame(81);
    after_minor.minors.push(minor(false));
    assert_eq!(
        check(&peace, &before_minor, &after_minor, &[]),
        Verdict::Verified,
        "a minor's native operation does not need a major deal callback"
    );
    before_minor.minors[0].at_war = false;
    assert_eq!(
        check(&peace, &before_minor, &after_minor, &[]),
        failed("no_peace_response"),
        "already being at peace does not prove this order made it"
    );
}

#[test]
fn peace_verdict_reaches_live_order_settlement() {
    let dir = std::env::temp_dir().join(format!("civvis-peace-native-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let events = dir.join("events.jsonl");
    std::fs::write(
        &events,
        concat!(
            "{\"kind\": \"peace_response\", \"turn\": 80, \"target\": 2, \"accepted\": false}\n",
            "{\"kind\": \"peace_response\", \"turn\": 80, \"target\": 4, \"accepted\": true}\n",
            "{\"kind\": \"peace_result\", \"turn\": 80, \"target\": 4, \"enacted\": true, \"at_war\": false}\n",
        ),
    )
    .unwrap();
    let mut before = frame(80);
    before.rivals = [2, 4]
        .into_iter()
        .map(|player| StateRival {
            player,
            at_war: true,
            ..StateRival::default()
        })
        .collect();
    let mut after = frame(81);
    after.rivals.push(before.rivals[0].clone());
    let mut pending = vec![PendingOrders {
        turn: 80,
        frame: 0,
        orders: [2, 4]
            .into_iter()
            .map(|p| order("peace", Some(p), Some("MAKE_PEACE"), None))
            .collect(),
        before,
    }];
    let rows = settle_pending_orders(
        &mut pending,
        &events,
        &after,
        &no_tiles(),
        &mut HostOrderRefusals::default(),
    );
    std::fs::remove_dir_all(dir).unwrap();
    assert!(pending.is_empty());
    assert!(rows.iter().any(|row| row.kind == "order_failed"
        && row.subject == Some(2)
        && row.verb.as_deref() == Some("peace:MAKE_PEACE peace_declined")));
    assert!(rows
        .iter()
        .any(|row| row.kind == "order_verified" && row.subject == Some(4)));
    assert!(!rows
        .iter()
        .any(|row| row.kind == "order_verified" && row.subject == Some(2)));
}

/// civvis-t12-20261220T170557Z t130: the session to a rival opened only after
/// the end turn, the mod closed it unasked, and the next ask waited five turns.
#[test]
fn a_peace_ask_that_never_went_out_goes_again_next_turn() {
    let dir = std::env::temp_dir().join(format!("civvis-peace-unasked-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let events = dir.join("events.jsonl");
    let at_war = |turn: u32| {
        let mut state = frame(turn);
        state.rivals.push(StateRival {
            player: 2,
            at_war: true,
            ..StateRival::default()
        });
        state
    };
    let peace = || Order {
        kind: "peace",
        subject: Some(2),
        verb: Some("MAKE_PEACE".to_string()),
        pos: None,
    };
    let mut retries = HostPeaceRetries::default();
    let mut refusals = HostOrderRefusals::default();
    // One more turn than strikes an order out: it was never refused.
    for turn in 80..=80 + ORDER_REFUSAL_STRIKES {
        let before = at_war(turn);
        let (sent, withheld) = withhold_refused_orders(vec![peace()], &before, &mut refusals);
        assert!(withheld.is_empty(), "turn {turn}: {withheld:?}");
        let (sent, deferred) = defer_host_peace_retries(sent, &before, &mut retries);
        assert_eq!((sent.len(), deferred.len()), (1, 0), "turn {turn}");
        // A second frame of the same turn does not ask twice.
        let (again, _) = defer_host_peace_retries(vec![peace()], &before, &mut retries);
        assert!(again.is_empty());
        std::fs::write(
            &events,
            format!(
                "{{\"kind\": \"deal_session\", \"turn\": {turn}, \"target\": 2, \"action\": \"PROPOSED\", \"phase\": \"unasked\", \"why\": \"opened_after_end_turn\"}}\n"
            ),
        )
        .unwrap();
        let mut pending = vec![PendingOrders {
            turn,
            frame: 0,
            orders: vec![order("peace", Some(2), Some("MAKE_PEACE"), None)],
            before,
        }];
        let rows = settle_pending_orders(
            &mut pending,
            &events,
            &at_war(turn + 1),
            &no_tiles(),
            &mut refusals,
        );
        assert!(rows.iter().any(|row| row.kind == "order_failed"
            && row.subject == Some(2)
            && row.verb.as_deref() == Some("peace:MAKE_PEACE peace_not_asked")));
        retries.forget_unasked(&rows);
    }
    std::fs::remove_dir_all(dir).unwrap();

    // Another rival's unasked session, or an older one, is not this ask's.
    let ask = order("peace", Some(2), Some("MAKE_PEACE"), None);
    for other in [
        r#"{"kind":"deal_session","turn":80,"target":3,"phase":"unasked"}"#,
        r#"{"kind":"deal_session","turn":79,"target":2,"phase":"unasked"}"#,
        r#"{"kind":"deal_session","turn":80,"target":2,"phase":"asked"}"#,
    ] {
        assert_eq!(
            check(&ask, &at_war(80), &at_war(81), &[event(other)]),
            failed("no_peace_response"),
            "{other}"
        );
    }
    // A refusal was this turn's ask; the next turn asks again.
    let (sent, _) = defer_host_peace_retries(vec![peace()], &at_war(90), &mut retries);
    assert_eq!(sent.len(), 1);
    retries.forget_unasked(&verdict_rows(
        90,
        &[OrderCheck {
            order: order("peace", Some(2), Some("MAKE_PEACE"), None),
            verdict: failed("peace_declined"),
        }],
    ));
    assert!(!retries.permits(2, 90));
    assert!(retries.permits(2, 91));
}

#[test]
fn governors_are_verified_by_the_seat_they_hold() {
    let governor = |city: i64| StateGovernor {
        kind: "GOVERNOR_THE_DEFENDER".to_string(),
        city,
        ..StateGovernor::default()
    };
    let mut before = frame(25);
    before.governors = Some(vec![]);
    let appoint = order(
        "governor_appoint",
        Some(65_536),
        Some("GOVERNOR_THE_DEFENDER"),
        Some((0, -1)),
    );
    let assign = order(
        "governor_assign",
        Some(65_536),
        Some("GOVERNOR_THE_DEFENDER"),
        Some((0, -1)),
    );

    let mut seated = frame(26);
    seated.governors = Some(vec![governor(65_536)]);
    assert_eq!(check(&appoint, &before, &seated, &[]), Verdict::Verified);
    assert_eq!(check(&assign, &before, &seated, &[]), Verdict::Verified);

    // The asynchronous appointment that never persisted its assignment.
    let mut unseated = frame(26);
    unseated.governors = Some(vec![governor(-1)]);
    assert_eq!(check(&appoint, &before, &unseated, &[]), Verdict::Verified);
    assert_eq!(
        check(&assign, &before, &unseated, &[]),
        failed("not_assigned")
    );

    let mut none = frame(26);
    none.governors = Some(vec![]);
    assert_eq!(
        check(&appoint, &before, &none, &[]),
        failed("not_appointed")
    );

    // Neutralized by a spy: the post cannot stick, and no strike counts.
    let mut neutralized = frame(26);
    neutralized.governors = Some(vec![StateGovernor {
        neutralized_turns: 2,
        ..governor(-1)
    }]);
    assert_eq!(
        check(&assign, &before, &neutralized, &[]),
        Verdict::Unverifiable
    );
}

#[test]
fn moving_amani_between_capitals_needs_the_right_city_owner() {
    let amani = "GOVERNOR_THE_AMBASSADOR";
    let assign = order("governor_assign", Some(65_536), Some(amani), Some((5, -1)));
    let capital = |turn, owner| StateSnapshot {
        governors: Some(vec![StateGovernor {
            kind: amani.to_string(),
            city: 65_536,
            city_player: owner,
            ..StateGovernor::default()
        }]),
        ..frame(turn)
    };
    let before = capital(189, 9);
    let verify = |owner| check(&assign, &before, &capital(190, owner), &[]);
    assert_eq!(verify(9), failed("not_assigned"));
    assert_eq!(verify(-1), Verdict::Unverifiable);
    assert_eq!(verify(5), Verdict::Verified);
}

#[test]
fn a_governor_can_arrive_and_be_replaced_before_the_next_turn() {
    let cardinal = "GOVERNOR_THE_CARDINAL";
    let assign = order(
        "governor_assign",
        Some(131_073),
        Some(cardinal),
        Some((2, -1)),
    );
    let mut before = frame(4);
    before.frame = 1;
    before.seat.local_player = 2;
    let mut seated = before.clone();
    seated.frame = 2;
    seated.governors = Some(vec![StateGovernor {
        kind: cardinal.to_string(),
        city: 131_073,
        city_player: 2,
        ..StateGovernor::default()
    }]);
    let mut after = seated.clone();
    after.turn = 5;
    after.frame = 0;
    after.governors.as_mut().unwrap()[0].kind = "GOVERNOR_THE_DEFENDER".to_string();
    let verify = |states| {
        verify_order_later(
            &assign,
            before.turn,
            &before,
            &after,
            &no_tiles(),
            &[],
            Later {
                states,
                ..Default::default()
            },
        )
    };
    let mut unrelated = vec![seated.clone(); 6];
    unrelated[0].frame = 1;
    unrelated[1].turn += 1;
    unrelated[2].governors.as_mut().unwrap()[0].city_player = 5;
    unrelated[3].governors.as_mut().unwrap()[0].city += 1;
    unrelated[4].governors.as_mut().unwrap()[0].kind = "GOVERNOR_THE_DEFENDER".to_string();
    unrelated[5].seat.local_player = 1;
    assert_eq!(verify(&unrelated), failed("not_assigned"));
    assert_eq!(verify(&[seated]), Verdict::Verified);
}

#[test]
fn recruits_consumed_before_next_turn_are_verified_from_later_frames() {
    for kind in ["gp_recruit", "gp_patronize", "gp_patronize_faith"] {
        for case in [
            "arrived",
            "old_unit",
            "old_frame",
            "other_turn",
            "wrong_class",
            "absent",
        ] {
            let mut before = frame(101);
            let after = frame(102);
            let mut observed = frame(101);
            observed.frame = 1;
            let person = StateUnit {
                id: 3080197,
                great_person: Some(StateGreatPerson {
                    class: Some("GREAT_PERSON_CLASS_SCIENTIST".to_string()),
                    ..StateGreatPerson::default()
                }),
                ..unit(3080197, "UNIT_GREAT_SCIENTIST", 44, 19)
            };
            observed.units = vec![person.clone()];
            match case {
                "old_unit" => before.units = vec![person],
                "old_frame" => observed.frame = 0,
                "other_turn" => observed.turn = 100,
                "wrong_class" => {
                    observed.units[0].great_person.as_mut().unwrap().class =
                        Some("GREAT_PERSON_CLASS_MERCHANT".to_string())
                }
                "absent" => observed.units.clear(),
                _ => {}
            }
            let pending = PendingOrders {
                turn: 101,
                frame: 0,
                before,
                orders: vec![order(
                    kind,
                    None,
                    Some("GREAT_PERSON_CLASS_SCIENTIST"),
                    None,
                )],
            };
            let checks = judge_alone(
                &pending,
                &after,
                &no_tiles(),
                &[],
                &[],
                &[observed],
                LaterFrames::default(),
            );
            assert_eq!(
                checks[0].verdict,
                if case == "arrived" {
                    Verdict::Verified
                } else {
                    failed("no_great_person")
                },
                "{kind}: {case}"
            );
        }
    }
}

#[test]
fn empire_choices_are_read_back_from_the_frame() {
    let before = frame(5);
    let mut after = frame(6);
    after.research = Some("TECH_WRITING".to_string());
    after.civics = vec!["CIVIC_CODE_OF_LAWS".to_string()];
    after.government = Some("GOVERNMENT_CHIEFDOM".to_string());
    after.pantheon = Some("BELIEF_GOD_OF_THE_SEA".to_string());
    after.dedications = Some(vec!["COMMEMORATION_SCIENTIFIC".to_string()]);
    after.policies = vec!["POLICY_DISCIPLINE".to_string(), "POLICY_SURVEY".to_string()];
    after.units = vec![StateUnit {
        id: 55,
        great_person: Some(StateGreatPerson {
            class: Some("GREAT_PERSON_CLASS_SCIENTIST".to_string()),
            ..StateGreatPerson::default()
        }),
        ..unit(55, "UNIT_GREAT_SCIENTIST", 1, 1)
    }];

    let cases = [
        (
            order("research", None, Some("TECH_WRITING"), None),
            Verdict::Verified,
        ),
        (
            order("research", None, Some("TECH_MINING"), None),
            failed("research=TECH_WRITING"),
        ),
        (
            order("civic", None, Some("CIVIC_CODE_OF_LAWS"), None),
            Verdict::Verified,
        ),
        (
            order("government", None, Some("GOVERNMENT_CHIEFDOM"), None),
            Verdict::Verified,
        ),
        (
            order("pantheon", None, Some("BELIEF_GOD_OF_THE_SEA"), None),
            Verdict::Verified,
        ),
        (
            order("dedication", None, Some("COMMEMORATION_SCIENTIFIC"), None),
            Verdict::Verified,
        ),
        (
            order(
                "dedication",
                None,
                Some("COMMEMORATION_INFRASTRUCTURE"),
                None,
            ),
            failed("not_dedicated"),
        ),
        (
            order(
                "policy_deck",
                None,
                Some("POLICY_DISCIPLINE,POLICY_SURVEY"),
                None,
            ),
            Verdict::Verified,
        ),
        (
            order(
                "policy_deck",
                None,
                Some("POLICY_DISCIPLINE,POLICY_URBAN_PLANNING"),
                None,
            ),
            failed("missing=POLICY_URBAN_PLANNING"),
        ),
        (
            order(
                "gp_recruit",
                None,
                Some("GREAT_PERSON_CLASS_SCIENTIST"),
                None,
            ),
            Verdict::Verified,
        ),
        (
            order(
                "gp_recruit",
                None,
                Some("GREAT_PERSON_CLASS_MERCHANT"),
                None,
            ),
            failed("no_great_person"),
        ),
        (
            order(
                "gp_patronize_faith",
                None,
                Some("GREAT_PERSON_CLASS_SCIENTIST"),
                None,
            ),
            Verdict::Verified,
        ),
    ];
    for (order, want) in cases {
        assert_eq!(
            check(&order, &before, &after, &[]),
            want,
            "{}",
            order.label()
        );
    }
}

#[test]
fn a_single_religious_charge_cannot_verify_a_refused_retry() {
    for (verb, kind) in [
        ("SPREAD_RELIGION", "UNIT_MISSIONARY"),
        ("REMOVE_HERESY", "UNIT_INQUISITOR"),
        ("RELIGIOUS_HEAL", "UNIT_GURU"),
    ] {
        let actor = |charges| {
            let mut actor = unit(7, kind, 65, 29);
            if kind == "UNIT_GURU" {
                actor.heal_charges = Some(charges);
            } else {
                actor.spread_charges = Some(charges);
            }
            actor
        };
        let attempt = |look, charges| PendingOrders {
            turn: 49,
            frame: look,
            before: StateSnapshot {
                turn: 49,
                frame: look,
                units: vec![actor(charges)],
                ..Default::default()
            },
            orders: vec![order("unit", Some(7), Some(verb), None)],
        };
        let frames = [attempt(0, 5), attempt(2, 5)];
        let judge = |frames: &[PendingOrders], remaining, evidence: &[serde_json::Value]| {
            let mut after = frame(50);
            after.units = vec![actor(remaining)];
            let answer = HostAnswer {
                after: &after,
                tiles: &no_tiles(),
                evidence,
                states: &[],
                arrivals: &host_move_postconditions::ArrivalLog::default(),
            };
            judge_turn(frames, &answer)
                .into_iter()
                .flatten()
                .map(|check| check.verdict)
                .collect::<Vec<_>>()
        };
        let unknown = [Verdict::Unverifiable, Verdict::Unverifiable];
        assert_eq!(judge(&frames, 4, &[]), unknown);
        let mut receipt = serde_json::json!({
            "kind": "order_refused", "ctx": "agent", "unit": 7, "turn": 49,
            "frame": 2, "issued_frame": 0, "verb": verb
        });
        let refused = failed("charge_refused");
        assert_eq!(
            judge(&frames, 4, std::slice::from_ref(&receipt)),
            [refused.clone(), Verdict::Verified]
        );
        receipt["issued_frame"] = 2.into();
        assert_eq!(
            judge(&frames, 4, std::slice::from_ref(&receipt)),
            [Verdict::Verified, refused]
        );
        for (key, value) in [
            ("issued_frame", serde_json::Value::Null),
            ("issued_frame", 1.into()),
            ("ctx", "other".into()),
            ("unit", 8.into()),
            ("turn", 48.into()),
            ("verb", "MOVE_TO".into()),
        ] {
            let mut other = receipt.clone();
            other[key] = value;
            assert_eq!(judge(&frames, 4, &[other]), unknown);
        }
        assert_eq!(
            judge(&frames, 5, &[]),
            [failed("charge_not_spent"), failed("charge_not_spent")]
        );
        assert_eq!(
            judge(&frames, 3, &[]),
            [Verdict::Verified, Verdict::Verified]
        );
        // Three requests and two charges. The last board already showed
        // the first charge spent, so only that last request is certain.
        let three = [attempt(0, 5), attempt(1, 5), attempt(2, 4)];
        assert_eq!(
            judge(&three, 3, &[]),
            [
                Verdict::Unverifiable,
                Verdict::Unverifiable,
                Verdict::Verified
            ]
        );
        // A frame number cannot separate two identical rows in one batch.
        let mut duplicate = attempt(2, 4);
        duplicate.orders.push(duplicate.orders[0].clone());
        assert_eq!(judge(&[duplicate], 3, &[receipt]), unknown);
        let frames = [attempt(0, 5), attempt(2, 4)];
        assert_eq!(
            judge(&frames, 4, &[]),
            [Verdict::Verified, failed("charge_not_spent")]
        );
        assert_eq!(
            judge(&frames, 3, &[]),
            [Verdict::Verified, Verdict::Verified]
        );
    }
}

#[test]
fn losing_a_missionary_with_spare_charges_does_not_prove_a_spread() {
    let missionary = |look, remaining| {
        let mut sheet = frame(52);
        sheet.frame = look;
        let mut actor = unit(7, "UNIT_MISSIONARY", 65, 29);
        actor.spread_charges = remaining;
        sheet.units = vec![actor];
        sheet
    };
    let spread = order("unit", Some(7), Some("SPREAD_RELIGION"), None);
    let judge = |before: &StateSnapshot, states: &[StateSnapshot]| {
        verify_order_later(
            &spread,
            52,
            before,
            &frame(53),
            &no_tiles(),
            &[],
            Later {
                states,
                ..Default::default()
            },
        )
    };
    let before = missionary(1, Some(3));
    assert_eq!(judge(&before, &[]), Verdict::Unverifiable);
    assert_eq!(judge(&frame(52), &[]), Verdict::Unverifiable);
    assert_eq!(judge(&missionary(1, None), &[]), Verdict::Unverifiable);
    assert_eq!(judge(&missionary(1, Some(0)), &[]), Verdict::Unverifiable);
    assert_eq!(judge(&missionary(1, Some(1)), &[]), Verdict::Verified);
    let mut wrong_turn = missionary(2, Some(2));
    wrong_turn.turn = 51;
    let earlier = [missionary(0, Some(2)), wrong_turn, missionary(3, Some(3))];
    assert_eq!(judge(&before, &earlier), Verdict::Unverifiable);
    assert_eq!(judge(&before, &[missionary(2, Some(2))]), Verdict::Verified);
}

#[test]
fn a_guru_heal_is_verified_by_its_own_charges() {
    let guru = |heals: i32| {
        let mut unit = unit(7, "UNIT_GURU", 3, 3);
        unit.spread_charges = Some(0);
        unit.heal_charges = Some(heals);
        unit
    };
    let heal = order("unit", Some(7), Some("RELIGIOUS_HEAL"), None);
    let mut before = frame(120);
    before.units = vec![guru(3)];
    let mut spent = frame(121);
    spent.units = vec![guru(2)];
    assert_eq!(
        verify_order(&heal, 120, &before, &spent, &no_tiles(), &[]),
        Verdict::Verified
    );
    let mut unspent = frame(121);
    unspent.units = vec![guru(3)];
    assert_eq!(
        verify_order(&heal, 120, &before, &unspent, &no_tiles(), &[]),
        Verdict::Failed("charge_not_spent".to_string())
    );
}

#[test]
fn unit_states_are_read_back_from_the_unit() {
    let mut before = frame(70);
    let mut builder = unit(3, "UNIT_BUILDER", 4, 4);
    builder.build_charges = Some(3);
    let mut trader = unit(5, "UNIT_TRADER", 6, 6);
    trader.moves = 2.0;
    before.units = vec![
        unit(1, "UNIT_WARRIOR", 2, 2),
        unit(2, "UNIT_WARRIOR", 3, 3),
        builder.clone(),
        trader,
    ];

    let mut after = frame(71);
    let mut fortified = unit(1, "UNIT_WARRIOR", 2, 2);
    fortified.fortify_turns = 1;
    let mut spent = builder.clone();
    spent.build_charges = Some(2);
    after.units = vec![
        fortified,
        unit(2, "UNIT_SWORDSMAN", 3, 3),
        spent,
        unit(5, "UNIT_TRADER", 6, 6),
    ];
    after.trade_routes = vec![StateTradeRoute {
        trader: 5,
        origin_x: 6,
        origin_y: 6,
        destination_x: 9,
        destination_y: 9,
        ..StateTradeRoute::default()
    }];

    let cases = [
        (
            order("unit", Some(1), Some("FORTIFY"), None),
            Verdict::Verified,
        ),
        (
            order("unit", Some(2), Some("FORTIFY"), None),
            failed("not_fortified"),
        ),
        (
            order("unit", Some(2), Some("UPGRADE"), None),
            Verdict::Verified,
        ),
        (
            order("unit", Some(1), Some("UPGRADE"), None),
            failed("same_unit_type"),
        ),
        (
            order("unit", Some(3), Some("IMPROVE:IMPROVEMENT_FARM"), None),
            Verdict::Verified,
        ),
        (
            order("unit", Some(5), Some("TRADE_ROUTE"), Some((9, 9))),
            Verdict::Verified,
        ),
        (
            order("unit", Some(1), Some("DELETE"), None),
            failed("still_exists"),
        ),
        (
            order("unit", Some(99), Some("DELETE"), None),
            Verdict::Verified,
        ),
        (
            order("unit", Some(2), Some("PROMOTE:PROMOTION_BATTLECRY"), None),
            failed("not_promoted"),
        ),
        (
            order("unit", Some(1), Some("SKIP_TURN"), None),
            Verdict::Unverifiable,
        ),
        (
            order("unit", Some(1), Some("SPY_TRAVEL_NEW_CITY"), Some((1, 1))),
            Verdict::Unverifiable,
        ),
    ];
    for (order, want) in cases {
        assert_eq!(
            check(&order, &before, &after, &[]),
            want,
            "{}",
            order.label()
        );
    }
}

/// The twin of `every_issued_order_kind_is_checked_or_declared_unverifiable`,
/// for the axis that had no guard.
///
/// ⚠⚠ The kind list has been discovered-not-listed since it was written;
/// the unit VERBS never were. `UnitReadback::verdict` ends in
/// `_ => Verdict::Unverifiable`, so a verb added to `translate` without a
/// matching arm leaves the actuation contract in silence — no failure, no
/// notice, and no row in any rate, because `Unverifiable` orders are
/// excluded from both floors. That is the same shape as the SWAP verb
/// falling through `translate`'s own `_ => None` and being counted
/// `unit_action_untranslated` for as long as it did.
#[test]
fn every_issued_unit_verb_is_checked_or_declared_unverifiable() {
    // Discover, never list: every unit verb this file can put on the wire.
    //
    // ⚠ A byte WINDOW around `kind: "unit"` was tried first and is wrong.
    // It swept in a neighbouring `kind: "war"` literal's DECLARE, and
    // whether it reached a verb at all depended on how many bytes of
    // comment happened to sit between — it found DESIGNATE_PARK on one
    // revision of this file and missed EXCAVATE beside it. So the unit of
    // discovery is the `Order { … }` LITERAL, taken to its balanced brace,
    // which no edit above or below can shift.
    //
    // Two shapes carry a verb: the literal `verb: Some("FORTIFY"…)` inside
    // such a block, and a `let verb = if … { "CAPTURE" } else { "MOVE_TO" }`
    // above one. Both are read. The translation table makes its orders by
    // calls instead, and is read by `unit_orders_of_the_table`.
    let code = without_comments(&order_writers());
    fn upper_literals(block: &str, into: &mut std::collections::BTreeSet<String>) {
        for (at, _) in block.match_indices('"') {
            let rest = &block[at + 1..];
            let Some(close) = rest.find('"') else {
                continue;
            };
            let verb = &rest[..close];
            let shaped = (4..=32).contains(&verb.len())
                && verb
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b == b'_' || b.is_ascii_digit())
                && verb.bytes().any(|b| b.is_ascii_uppercase());
            if shaped {
                into.insert(verb.to_string());
            }
        }
    }
    /// The text of one brace-balanced block starting at `from`, never
    /// longer than `LITERAL_CAP`.
    ///
    /// ⚠ The cap is load-bearing. Brace counting over raw source is fooled
    /// by a brace inside a string — `format!("{kind}:{verb}")` is one — and
    /// an unbalanced count runs to the end of the file, sweeping in every
    /// upper-case word of every JSON test fixture on the way. An `Order`
    /// literal is a few hundred bytes, so a block that has not closed by
    /// here did not parse and is truncated rather than trusted.
    const LITERAL_CAP: usize = 600;
    fn balanced(code: &str, from: usize) -> &str {
        let mut depth = 0usize;
        for (offset, ch) in code[from..].char_indices() {
            if offset >= LITERAL_CAP {
                break;
            }
            if ch == '{' {
                depth += 1;
            } else if ch == '}' {
                depth -= 1;
                if depth == 0 {
                    return &code[from..from + offset + 1];
                }
            }
        }
        let end = code[from..]
            .char_indices()
            .map(|(offset, ch)| offset + ch.len_utf8())
            .take_while(|offset| *offset <= LITERAL_CAP)
            .last()
            .unwrap_or(0);
        &code[from..from + end]
    }
    let mut verbs: std::collections::BTreeSet<String> = Default::default();
    upper_literals(&unit_orders_of_the_table(), &mut verbs);
    for (index, _) in code.match_indices("Order {") {
        let block = balanced(&code, index + "Order ".len());
        if !block.contains("kind: \"unit\"") {
            continue;
        }
        upper_literals(block, &mut verbs);
        // A unit order whose verb is a variable took it from the nearest
        // `let verb =` above — and only that one, so a `let verb` feeding
        // a `kind: "city"` order (KEEP, RAZE, LIBERATE) is never swept in.
        if block.contains("verb: Some(verb") {
            // Bounded, for the same reason the block is: the assignment
            // that feeds this order sits directly above it, and an
            // unbounded `rfind` would sweep every literal back to the last
            // `let verb` anywhere in the file.
            let from = index.saturating_sub(LITERAL_CAP);
            if let Some(assign) = code[from..index].rfind("let verb = ") {
                upper_literals(&code[from + assign..index], &mut verbs);
            }
        }
    }
    // Firaxis type names travel in a unit order's `pos` and `subject`
    // payloads; they are not verbs.
    const NOT_A_VERB: &[&str] = &[
        "UNIT_",
        "DISTRICT_",
        "BUILDING_",
        "IMPROVEMENT_",
        "TECH_",
        "CIVIC_",
        "LOC_",
        "COMMEMORATION_",
        "GOVERNOR_",
        "POLICY_",
        "PROJECT_",
        "RESOURCE_",
        "TERRAIN_",
        "FEATURE_",
        "GREAT_PERSON",
        "RELIGION_",
        "BELIEF_",
        "PANTHEON_",
        "LEADER_",
        "CIVILIZATION_",
        "ERA_",
        "GOVERNMENT_",
        "PROMOTION_",
        "MODIFIER_",
        "YIELD_",
        "CIVVIS",
        "UNITOPERATION_",
        "UNITCOMMAND_",
        "OPERATION_",
        "WONDER_",
        "PLAYER_",
        "DIPLOACTION_",
        "TRAIT_",
        "AGENDA_",
        "ABILITY_",
        "UNITAI_",
        "GAMESPEED_",
    ];
    let issued: Vec<String> = verbs
        .into_iter()
        .filter(|verb| !NOT_A_VERB.iter().any(|prefix| verb.starts_with(prefix)))
        .filter(|verb| !verb.starts_with("SPY_"))
        .collect();
    assert!(
        issued.len() > 30,
        "the scan found only {issued:?}; it has stopped seeing the verbs"
    );
    let after = frame(2);
    let repair_evidence = [serde_json::json!({
        "kind": "repair_result", "unit": 1, "turn": 1, "frame": 0,
        "x": 9, "y": 9, "submitted": false, "why": "cannot_REPAIR"
    })];
    for verb in issued {
        let verb = verb.as_str();
        // Probe a missing trade route with a Trader. For a spent
        // religious unit the last known charge is part of the proof.
        let kind = match verb {
            "TRADE_ROUTE" => "UNIT_TRADER",
            "RELIGIOUS_HEAL" => "UNIT_GURU",
            "SPREAD_RELIGION" => "UNIT_MISSIONARY",
            "REMOVE_HERESY" => "UNIT_INQUISITOR",
            _ => "UNIT_WARRIOR",
        };
        let mut actor = unit(1, kind, 1, 1);
        match kind {
            "UNIT_GURU" => actor.heal_charges = Some(1),
            "UNIT_MISSIONARY" | "UNIT_INQUISITOR" => actor.spread_charges = Some(1),
            _ => {}
        }
        let mut before = frame(1);
        before.units = vec![actor];
        let probe = order("unit", Some(1), Some(verb), Some((9, 9)));
        // A lost unit says nothing about a charge-free repair. Probe the
        // explicit native refusal to exercise that verifier's branch.
        let evidence: &[_] = if verb == "REPAIR" {
            &repair_evidence
        } else {
            &[]
        };
        let verdict = if matches!(
            verb,
            "BUILD_RAILROAD"
                | "BUILD_ROAD"
                | "PILLAGE_ROUTE"
                | "REPAIR_ROUTE"
                | "REMOVE_IMPROVEMENT"
        ) {
            // An unobserved tile cannot prove what an Engineer built.
            let tiles = route_observation(2, "ROUTE_MODERN_ROAD", false);
            verify_order(&probe, 1, &before, &after, &tiles, evidence)
        } else {
            check(&probe, &before, &after, evidence)
        };
        assert!(
            (verdict != Verdict::Unverifiable) != unverifiable_unit_verb(verb),
            "unit verb {verb:?} is neither checked by `verify_order_later` nor listed in \
                 UNVERIFIABLE_UNIT_VERBS with a reason (got {verdict:?})"
        );
    }
}

fn route_observation(turn: u32, route: &str, pillaged: bool) -> Snapshot {
    let chunk = serde_json::from_value(serde_json::json!({
        "turn": turn, "width": 12, "height": 12,
        "plots": [{"x": 9, "y": 9, "vis": true, "rt": route, "rp": pillaged}]
    }))
    .unwrap();
    Snapshot::from_chunks(&[chunk])
}

#[test]
fn a_railroad_needs_a_fresh_intact_rail_on_the_planned_tile() {
    let mut before = frame(1);
    before.units = vec![unit(1, "UNIT_MILITARY_ENGINEER", 9, 9)];
    let after = frame(2);
    let rail = order("unit", Some(1), Some("BUILD_RAILROAD"), Some((9, 9)));
    let verdict = |turn, route, pillaged| {
        let tiles = route_observation(turn, route, pillaged);
        verify_order(&rail, 1, &before, &after, &tiles, &[])
    };
    assert_eq!(verdict(1, "ROUTE_RAILROAD", false), Verdict::Unverifiable);
    assert_eq!(
        verdict(2, "ROUTE_MODERN_ROAD", false),
        failed("no_railroad")
    );
    assert_eq!(verdict(2, "ROUTE_RAILROAD", true), failed("no_railroad"));
    assert_eq!(verdict(2, "ROUTE_RAILROAD", false), Verdict::Verified);
}

#[test]
fn road_work_and_removal_need_later_evidence_at_the_planned_site() {
    let mut before = frame(1);
    before.units = vec![unit(1, "UNIT_MILITARY_ENGINEER", 8, 9)];
    let after = frame(2);
    let check = |verb: &str, tiles: &Snapshot| {
        let work = order("unit", Some(1), Some(verb), Some((9, 9)));
        verify_order(&work, 1, &before, &after, tiles, &[])
    };
    let road = route_observation(2, "ROUTE_MODERN_ROAD", false);
    let rail = route_observation(2, "ROUTE_RAILROAD", false);
    let broken = route_observation(2, "ROUTE_MODERN_ROAD", true);
    let stale = route_observation(1, "ROUTE_MODERN_ROAD", false);
    let remove = "REMOVE_IMPROVEMENT:IMPROVEMENT_FARM";
    for verb in ["BUILD_ROAD", "PILLAGE_ROUTE", "REPAIR_ROUTE", remove] {
        assert_eq!(check(verb, &stale), Verdict::Unverifiable);
    }
    assert_eq!(check("BUILD_ROAD", &rail), failed("no_road"));
    assert_eq!(check("BUILD_ROAD", &broken), failed("no_road"));
    assert_eq!(check("BUILD_ROAD", &road), Verdict::Verified);
    assert_eq!(check("PILLAGE_ROUTE", &road), failed("route_not_pillaged"));
    assert_eq!(check("PILLAGE_ROUTE", &broken), Verdict::Verified);
    assert_eq!(check("REPAIR_ROUTE", &broken), failed("route_not_repaired"));
    assert_eq!(check("REPAIR_ROUTE", &rail), Verdict::Verified);
    assert_eq!(
        check("REPAIR_ROUTE", &route_observation(2, "", false)),
        failed("route_not_repaired")
    );
    let observed = |improvement, visible| {
        Snapshot::from_chunks(&[serde_json::from_value(serde_json::json!({
            "turn": 2, "width": 12, "height": 12,
            "plots": [{"x": 9, "y": 9, "p": true, "im": improvement, "vis":visible}]
        }))
        .unwrap()])
    };
    let empty = observed(None, true);
    assert_eq!(check("PILLAGE_ROUTE", &empty), failed("route_not_pillaged"));
    assert_eq!(check("REPAIR_ROUTE", &empty), failed("route_not_repaired"));
    assert_eq!(check(remove, &observed(None, false)), Verdict::Unverifiable);
    assert_eq!(
        check(remove, &observed(Some("IMPROVEMENT_FARM"), true)),
        failed("not_removed")
    );
    assert_eq!(check(remove, &empty), Verdict::Verified);
}

#[test]
fn a_launch_is_proved_by_the_spent_device_of_its_own_weapon() {
    let mut before = frame(200);
    before.public_stats.nuclear_devices = Some(2);
    let mut after = frame(201);
    after.public_stats.nuclear_devices = Some(2);
    let flown = order("unit", Some(7), Some("WMD_NUCLEAR_DEVICE"), Some((11, 10)));
    let silo = order(
        "wmd_strike",
        Some(9),
        Some("3:4:WMD_NUCLEAR_DEVICE"),
        Some((11, 10)),
    );
    let other = order(
        "wmd_strike",
        Some(9),
        Some("3:4:WMD_THERMONUCLEAR_DEVICE"),
        Some((11, 10)),
    );
    assert_eq!(
        check(&flown, &before, &after, &[]),
        failed("device_not_spent")
    );
    assert_eq!(
        check(&silo, &before, &after, &[]),
        failed("device_not_spent")
    );

    after.public_stats.nuclear_devices = Some(1);
    assert_eq!(check(&flown, &before, &after, &[]), Verdict::Verified);
    assert_eq!(check(&silo, &before, &after, &[]), Verdict::Verified);
    assert_eq!(
        check(&other, &before, &after, &[]),
        failed("device_not_spent"),
        "the other stockpile did not move"
    );
}

#[test]
fn a_launch_is_proved_by_the_hurt_target_when_the_stockpile_hides_it() {
    let mut before = frame(200);
    before.hostiles = vec![unit(40, "UNIT_MUSKETMAN", 11, 10)];
    let after = frame(201);
    let flown = order("unit", Some(7), Some("WMD_NUCLEAR_DEVICE"), Some((11, 10)));
    assert_eq!(check(&flown, &before, &after, &[]), Verdict::Verified);
}

#[test]
fn a_coastal_raid_is_proved_by_the_shore_tile_it_named() {
    let board = |pillaged: bool| {
        let chunk: TilesChunk = serde_json::from_str(&format!(
            r#"{{"turn":30,"width":10,"height":10,"plots":[{{"x":5,"y":4,"p":{pillaged}}}]}}"#
        ))
        .expect("a tiles chunk parses");
        Snapshot::from_chunks(&[chunk])
    };
    let mut before = frame(30);
    before.units = vec![unit(7, "UNIT_PRIVATEER", 6, 4)];
    let after = before.clone();
    let raid = order("unit", Some(7), Some("COASTAL_RAID"), Some((5, 4)));
    assert_eq!(
        verify_order(&raid, 30, &before, &after, &board(true), &[]),
        Verdict::Verified
    );
    assert_eq!(
        verify_order(&raid, 30, &before, &after, &board(false), &[]),
        failed("not_pillaged")
    );
}

#[test]
fn military_formation_receipts_use_tier_instead_of_escort_count() {
    for (verb, tier) in [("FORM_CORPS", 1), ("FORM_ARMY", 2)] {
        let mut before = frame(153);
        before.units = vec![unit(5701651, "UNIT_CUIRASSIER", 40, 24)];
        before.units[0].formation = Some(tier - 1);
        let mut after = frame(154);
        after.units = before.units.clone();
        after.units[0].formation = Some(tier);
        after.units[0].formation_count = 1;
        let form = order("unit", Some(5701651), Some(verb), Some((0, 5832725)));
        assert_eq!(
            check(&form, &before, &after, &[]),
            Verdict::Verified,
            "{verb}"
        );
    }
}

#[test]
fn an_escort_stack_cannot_verify_a_military_formation() {
    let mut before = frame(153);
    before.units = vec![unit(7, "UNIT_CUIRASSIER", 40, 24)];
    let mut after = frame(154);
    after.units = before.units.clone();
    after.units[0].formation = Some(0);
    after.units[0].formation_count = 2;
    let form = order("unit", Some(7), Some("FORM_CORPS"), Some((0, 8)));
    assert!(matches!(
        check(&form, &before, &after, &[]),
        Verdict::Failed(_)
    ));
}

#[test]
fn military_formation_receipts_require_the_requested_known_tier() {
    let mut before = frame(153);
    before.units = vec![unit(7, "UNIT_CUIRASSIER", 40, 24)];
    let mut after = frame(154);
    after.units = before.units.clone();
    after.units[0].formation_count = 2;
    let army = order("unit", Some(7), Some("FORM_ARMY"), Some((0, 8)));
    after.units[0].formation = Some(1);
    assert_eq!(
        check(&army, &before, &after, &[]),
        failed("military_formation_tier_too_low")
    );
    for unknown in [None, Some(-1), Some(3)] {
        after.units[0].formation = unknown;
        assert_eq!(check(&army, &before, &after, &[]), Verdict::Unverifiable);
    }
    after.units.clear();
    assert_eq!(check(&army, &before, &after, &[]), failed("unit_gone"));
}

#[test]
fn escort_receipts_still_use_member_count_independently_of_military_tier() {
    let mut before = frame(153);
    before.units = vec![unit(7, "UNIT_CUIRASSIER", 40, 24)];
    let mut after = frame(154);
    after.units = before.units.clone();
    after.units[0].formation = Some(2);
    let enter = order("unit", Some(7), Some("ENTER_FORMATION"), Some((0, 8)));
    let exit = order("unit", Some(7), Some("EXIT_FORMATION"), None);
    after.units[0].formation_count = 1;
    assert_eq!(
        check(&enter, &before, &after, &[]),
        failed("not_in_formation")
    );
    assert_eq!(check(&exit, &before, &after, &[]), Verdict::Verified);
    after.units[0].formation_count = 2;
    assert_eq!(check(&enter, &before, &after, &[]), Verdict::Verified);
    assert_eq!(
        check(&exit, &before, &after, &[]),
        failed("still_in_formation")
    );
}

#[test]
fn an_escort_that_reforms_next_turn_does_not_erase_a_seen_exit() {
    // Mayan Settler 2097152, turn 63. Both units took the last step to
    // (10, 14) separately and opened turn 64 as an escort again.
    let mut before = frame(63);
    before.units = vec![unit(2097152, "UNIT_SETTLER", 11, 15)];
    before.units[0].formation_count = 2;
    let mut split = before.clone();
    split.frame = 1;
    split.units[0].x = 10;
    split.units[0].y = 14;
    split.units[0].formation_count = 1;
    let mut after = split.clone();
    after.turn = 64;
    after.frame = 0;
    after.units[0].formation_count = 2;
    let pending = PendingOrders {
        turn: 63,
        frame: 0,
        orders: vec![order("unit", Some(2097152), Some("EXIT_FORMATION"), None)],
        before,
    };
    let judge = |next: &StateSnapshot, states: &[StateSnapshot]| {
        judge_alone(
            &pending,
            next,
            &no_tiles(),
            &[],
            &pending.orders,
            states,
            LaterFrames::default(),
        )
        .remove(0)
        .verdict
    };
    assert_eq!(judge(&after, &[]), failed("still_in_formation"));
    assert_eq!(
        judge(&after, std::slice::from_ref(&split)),
        Verdict::Verified
    );
    after.units.clear();
    assert_eq!(judge(&after, &[]), failed("unit_gone"));
    assert_eq!(judge(&after, &[split]), Verdict::Verified);
}

#[test]
fn an_escort_exit_needs_the_same_unit_after_the_order_and_respects_a_refusal() {
    let exit = order("unit", Some(7), Some("EXIT_FORMATION"), None);
    let mut linked = frame(63);
    linked.frame = 1;
    linked.units = vec![unit(7, "UNIT_SETTLER", 11, 15)];
    linked.units[0].formation_count = 2;
    let mut after = linked.clone();
    after.turn = 64;
    after.frame = 0;
    let mut split = linked.clone();
    split.frame = 2;
    split.units[0].formation_count = 1;
    let verify = |before: &StateSnapshot, states: &[StateSnapshot], log: &[serde_json::Value]| {
        verify_order_later(
            &exit,
            before.turn,
            before,
            &after,
            &no_tiles(),
            log,
            Later {
                states,
                ..Default::default()
            },
        )
    };
    let mut unrelated = vec![split.clone(); 7];
    unrelated[0].turn += 1;
    unrelated[1].frame = 1;
    unrelated[2].frame = 0;
    unrelated[3].units[0].id += 1;
    unrelated[4].units[0].kind = "UNIT_WARRIOR".to_owned();
    unrelated[5].units[0].player += 1;
    unrelated[6].units[0].formation_count = 0;
    assert_eq!(
        verify(&linked, &unrelated, &[]),
        failed("still_in_formation")
    );
    let states = &[split];
    let mut alone = linked.clone();
    alone.units[0].formation_count = 1;
    assert_eq!(verify(&alone, states, &[]), failed("still_in_formation"));
    let mut event = serde_json::json!({
        "kind":"order_refused", "ctx":"agent", "verb":"EXIT_FORMATION",
        "turn":63, "frame":1, "unit":7, "why":"cannot_EXIT_FORMATION"
    });
    assert_eq!(
        verify(&linked, states, std::slice::from_ref(&event)),
        failed("host_refused_exit_formation")
    );
    event["frame"] = serde_json::json!(0);
    assert_eq!(verify(&linked, states, &[event]), Verdict::Verified);
}

fn refused(order: &IssuedOrder, why: &str) -> OrderCheck {
    OrderCheck {
        order: order.clone(),
        verdict: failed(why),
    }
}

fn wire(issued: &IssuedOrder) -> Order {
    Order {
        kind: match issued.kind.as_str() {
            "unit" => "unit",
            other => Box::leak(other.to_string().into_boxed_str()),
        },
        subject: issued.subject,
        verb: issued.verb.clone(),
        pos: issued.pos,
    }
}

#[test]
fn an_order_is_withheld_only_after_the_same_refusal_three_times() {
    let issued = order("unit", Some(1), Some("MOVE_TO"), Some((4, 4)));
    let mut refusals = HostOrderRefusals::default();
    for turn in 1..ORDER_REFUSAL_STRIKES {
        refusals.observe(&[refused(&issued, "did_not_move")], turn);
        assert_eq!(
            refusals.withheld(&wire(&issued), turn + 1),
            None,
            "two strikes is not yet a standing refusal"
        );
    }
    refusals.observe(&[refused(&issued, "did_not_move")], ORDER_REFUSAL_STRIKES);
    assert_eq!(
        refusals.withheld(&wire(&issued), ORDER_REFUSAL_STRIKES + 1),
        Some("did_not_move")
    );
}

/// Replan frames re-send an order within a turn; their refusals are one
/// strike, so only three turns of the same answer strike it out.
#[test]
fn three_replans_in_one_turn_are_one_strike() {
    let issued = order(
        "governor_assign",
        Some(196_610),
        Some("GOVERNOR_THE_DEFENDER"),
        Some((0, -1)),
    );
    let mut refusals = HostOrderRefusals::default();
    let frames = vec![refused(&issued, "not_assigned"); 3];
    refusals.observe(&frames, 1);
    assert_eq!(
        refusals.withheld(&wire(&issued), 2),
        None,
        "one turn, one strike"
    );
    refusals.observe(&frames, 2);
    assert_eq!(
        refusals.withheld(&wire(&issued), 3),
        None,
        "two turns, two strikes"
    );
    refusals.observe(&frames, 3);
    assert_eq!(refusals.withheld(&wire(&issued), 4), Some("not_assigned"));
}

/// A genuinely transient block does not answer the same way three turns
/// running, which is what makes the reason comparison a sufficient test.
#[test]
fn a_changing_reason_restarts_the_count() {
    let issued = order("unit", Some(1), Some("MOVE_TO"), Some((4, 4)));
    let mut refusals = HostOrderRefusals::default();
    refusals.observe(&[refused(&issued, "did_not_move")], 1);
    refusals.observe(&[refused(&issued, "host_refused_impassable")], 2);
    refusals.observe(&[refused(&issued, "did_not_move")], 3);
    assert_eq!(refusals.withheld(&wire(&issued), 4), None);
}

#[test]
fn a_verified_order_clears_its_record_at_once() {
    let issued = order("unit", Some(1), Some("MOVE_TO"), Some((4, 4)));
    let mut refusals = HostOrderRefusals::default();
    for turn in 1..=ORDER_REFUSAL_STRIKES {
        refusals.observe(&[refused(&issued, "did_not_move")], turn);
    }
    assert!(refusals
        .withheld(&wire(&issued), ORDER_REFUSAL_STRIKES + 1)
        .is_some());
    refusals.observe(
        &[OrderCheck {
            order: issued.clone(),
            verdict: Verdict::Verified,
        }],
        ORDER_REFUSAL_STRIKES + 1,
    );
    assert_eq!(
        refusals.withheld(&wire(&issued), ORDER_REFUSAL_STRIKES + 2),
        None
    );
}

/// Re-planning is not punished: the destination is part of the identity.
#[test]
fn a_new_destination_is_a_new_order() {
    let issued = order("unit", Some(1), Some("MOVE_TO"), Some((4, 4)));
    let elsewhere = order("unit", Some(1), Some("MOVE_TO"), Some((5, 5)));
    let mut refusals = HostOrderRefusals::default();
    for turn in 1..=ORDER_REFUSAL_STRIKES {
        refusals.observe(&[refused(&issued, "did_not_move")], turn);
    }
    assert_eq!(
        refusals.withheld(&wire(&elsewhere), ORDER_REFUSAL_STRIKES + 1),
        None
    );
}

#[test]
fn an_unverifiable_answer_neither_strikes_nor_clears() {
    let issued = order("unit", Some(1), Some("SKIP_TURN"), None);
    let mut refusals = HostOrderRefusals::default();
    for turn in 1..=ORDER_REFUSAL_STRIKES {
        refusals.observe(
            &[OrderCheck {
                order: issued.clone(),
                verdict: Verdict::Unverifiable,
            }],
            turn,
        );
    }
    assert_eq!(
        refusals.withheld(&wire(&issued), ORDER_REFUSAL_STRIKES + 1),
        None
    );
}

#[test]
fn the_cooldown_expires_and_the_record_is_swept() {
    let issued = order("unit", Some(1), Some("MOVE_TO"), Some((4, 4)));
    let mut refusals = HostOrderRefusals::default();
    for turn in 1..=ORDER_REFUSAL_STRIKES {
        refusals.observe(&[refused(&issued, "did_not_move")], turn);
    }
    let expiry = ORDER_REFUSAL_STRIKES + ORDER_REFUSAL_COOLDOWN_TURNS;
    assert!(refusals.withheld(&wire(&issued), expiry - 1).is_some());
    assert_eq!(refusals.withheld(&wire(&issued), expiry), None);
    refusals.sweep(expiry);
    assert!(
        refusals.seen.is_empty(),
        "the table tracks the live problem"
    );
}

/// The withheld order is named in the reply rather than simply absent.
#[test]
fn host_war_permission_reopening_clears_only_the_resolved_declaration_refusal() {
    let war = order("war", Some(3), Some("DECLARE_FORMAL_WAR"), None);
    let other_war = order("war", Some(5), Some("DECLARE"), None);
    let step = order("unit", Some(3), Some("MOVE_TO"), Some((4, 4)));
    let mut state = StateSnapshot {
        turn: 98,
        rivals: vec![civvis::mirror::StateRival {
            player: 3,
            can_declare: Some(false),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut refusals = HostOrderRefusals::default();
    // Record the closed window through the real export filter, even with
    // no selected orders. Each refused declaration used the same target.
    withhold_refused_orders(Vec::new(), &state, &mut refusals);
    for back in (0..ORDER_REFUSAL_STRIKES).rev() {
        refusals.observe(
            &[
                refused(&war, "not_at_war"),
                refused(&other_war, "not_at_war"),
                refused(&step, "did_not_move"),
            ],
            98 - back,
        );
    }
    assert!(refusals.withheld(&wire(&war), 99).is_some());
    state.turn = 99;
    state.rivals[0].can_declare = Some(true);
    let (allowed, withheld) = withhold_refused_orders(
        vec![wire(&war), wire(&other_war), wire(&step)],
        &state,
        &mut refusals,
    );
    assert_eq!(allowed.len(), 1);
    assert_eq!(allowed[0].kind, "war");
    assert_eq!(allowed[0].subject, Some(3));
    assert_eq!(withheld.len(), 2);
    // A new failure while the host continues to report permission is
    // still a real problem: do not bypass the ordinary retry bound.
    for back in (0..ORDER_REFUSAL_STRIKES).rev() {
        refusals.observe(&[refused(&war, "not_at_war")], 99 - back);
    }
    state.turn = 100;
    let (allowed, withheld) = withhold_refused_orders(vec![wire(&war)], &state, &mut refusals);
    assert!(allowed.is_empty());
    assert_eq!(withheld.len(), 1);
    state.rivals[0].can_declare = None;
    let (allowed, _) = withhold_refused_orders(vec![wire(&war)], &state, &mut refusals);
    assert!(
        allowed.is_empty(),
        "unknown permission is not proof of reopening"
    );
}

#[test]
fn strikes_far_apart_are_not_one_standing_refusal() {
    let repair = order(
        "produce",
        Some(65_536),
        Some("PROJECT_REPAIR_OUTER_DEFENSES"),
        None,
    );
    let quiet = ORDER_REFUSAL_COOLDOWN_TURNS;
    let mut refusals = HostOrderRefusals::default();
    for strike in 0..ORDER_REFUSAL_STRIKES {
        refusals.observe(
            &[refused(&repair, "producing=nothing")],
            20 + strike * quiet,
        );
    }
    let last = 20 + (ORDER_REFUSAL_STRIKES - 1) * quiet;
    assert_eq!(
        refusals.withheld(&wire(&repair), last + 1),
        None,
        "failures a whole cooldown apart never add up"
    );

    let mut refusals = HostOrderRefusals::default();
    for strike in 0..ORDER_REFUSAL_STRIKES {
        refusals.observe(
            &[refused(&repair, "producing=nothing")],
            20 + strike * (quiet - 1),
        );
    }
    let last = 20 + (ORDER_REFUSAL_STRIKES - 1) * (quiet - 1);
    assert_eq!(
        refusals.withheld(&wire(&repair), last + 1),
        Some("producing=nothing"),
        "inside the window a repeated refusal still strikes out"
    );
}

#[test]
fn a_withheld_order_is_reported_by_name() {
    let issued = order("unit", Some(1), Some("MOVE_TO"), Some((4, 4)));
    let mut refusals = HostOrderRefusals::default();
    for turn in 1..=ORDER_REFUSAL_STRIKES {
        refusals.observe(&[refused(&issued, "did_not_move")], turn);
    }
    let other = Order {
        kind: "research",
        subject: None,
        verb: Some("TECH_POTTERY".to_string()),
        pos: None,
    };
    let (allowed, withheld) = withhold_refused_orders(
        vec![wire(&issued), other],
        &StateSnapshot {
            turn: ORDER_REFUSAL_STRIKES + 1,
            ..Default::default()
        },
        &mut refusals,
    );
    assert_eq!(allowed.len(), 1, "the unrelated order still goes");
    assert_eq!(allowed[0].kind, "research");
    assert_eq!(withheld, vec!["unit:MOVE_TO did_not_move".to_string()]);
}

#[test]
fn native_war_type_permissions_reopen_only_the_exact_refused_type() {
    let formal = order("war", Some(3), Some("DECLARE_FORMAL_WAR"), None);
    let surprise = order("war", Some(3), Some("DECLARE"), None);
    let other = order("war", Some(5), Some("DECLARE_FORMAL_WAR"), None);
    let mut state = StateSnapshot {
        turn: 53,
        rivals: vec![civvis::mirror::StateRival {
            player: 3,
            can_declare: Some(false),
            war_declarations: Some(vec![
                civvis::mirror::StateWarDeclaration {
                    statement: "DECLARE_FORMAL_WAR".into(),
                    allowed: Some(false),
                },
                civvis::mirror::StateWarDeclaration {
                    statement: "DECLARE_SURPRISE_WAR".into(),
                    allowed: Some(false),
                },
            ]),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut refusals = HostOrderRefusals::default();
    refusals.observe_war_permissions(&state);
    for back in (0..ORDER_REFUSAL_STRIKES).rev() {
        refusals.observe(
            &[
                refused(&formal, "cannot_declare"),
                refused(&surprise, "cannot_declare"),
                refused(&other, "cannot_declare"),
            ],
            53 - back,
        );
    }
    state.rivals[0].can_declare = Some(true);
    state.rivals[0].war_declarations.as_mut().unwrap()[1].allowed = Some(true);
    refusals.observe_war_permissions(&state);
    assert!(refusals.withheld(&wire(&formal), 54).is_some());
    assert!(refusals.withheld(&wire(&other), 54).is_some());
    assert!(
        refusals.withheld(&wire(&surprise), 54).is_none(),
        "DECLARE aliases only Surprise War"
    );
    state.rivals[0].war_declarations.as_mut().unwrap()[0].allowed = None;
    refusals.observe_war_permissions(&state);
    assert!(refusals.withheld(&wire(&formal), 54).is_some());
    state.rivals[0].war_declarations.as_mut().unwrap()[0].allowed = Some(true);
    refusals.observe_war_permissions(&state);
    assert!(refusals.withheld(&wire(&formal), 54).is_none());
    assert!(refusals.withheld(&wire(&other), 54).is_some());
    for back in (0..ORDER_REFUSAL_STRIKES).rev() {
        refusals.observe(&[refused(&formal, "cannot_declare")], 54 - back);
    }
    refusals.observe_war_permissions(&state);
    assert!(
        refusals.withheld(&wire(&formal), 54).is_some(),
        "unchanged permission cannot loop retries"
    );
}

#[test]
fn every_issued_order_kind_is_checked_or_declared_unverifiable() {
    // Discover, never list: every `kind: "..."` literal the bridge can emit.
    let source = order_writers();
    let mut kinds: std::collections::BTreeSet<&str> = Default::default();
    // An `Order` literal is `kind: <expr>, subject: ...`; the expression is
    // a string literal or an `if` choosing between literals (`purchase` /
    // `purchase_faith`). Every quoted identifier in it that is not a
    // comparison operand (`== "faith"`) names a kind.
    for (index, _) in source.match_indices("kind: ") {
        let rest = &source[index + 6..];
        // Up to the next field, `subject: …` or the shorthand `subject,`.
        let Some(end) = rest.find("subject") else {
            continue;
        };
        let expr = &rest[..end];
        if !(expr.starts_with('"') || expr.starts_with("if "))
            || expr.len() > 200
            || expr.contains(';')
        {
            continue;
        }
        for (at, _) in expr.match_indices('"') {
            let literal = &expr[at + 1..];
            let Some(close) = literal.find('"') else {
                continue;
            };
            let kind = &literal[..close];
            let operand = expr[..at].trim_end().ends_with("==");
            if !kind.is_empty()
                && kind.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
                && !operand
                && !expr[..at].trim_end().ends_with(kind)
            {
                kinds.insert(kind);
            }
        }
    }
    // In the translation table a kind is the first argument of the call that makes
    // the order: `bridge.city("produce", …)`.
    let table = include_str!("translation.rs");
    for call in table.split('(').skip(1) {
        let Some((kind, rest)) = call
            .trim_start()
            .strip_prefix('"')
            .and_then(|s| s.split_once('"'))
        else {
            continue;
        };
        if rest.starts_with(',') && kind.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') {
            kinds.insert(kind);
        }
    }
    assert!(kinds.len() > 40, "the scan found only {kinds:?}");
    let mut before = frame(1);
    before.units = vec![unit(1, "UNIT_WARRIOR", 1, 1)];
    let mut after = frame(2);
    after.units = before.units.clone();
    // Some kinds are answered from a part of the board that a bare frame lacks:
    // the dedications, the hotseat deals, and a plot the host has shown again.
    after.dedications = Some(vec!["COMMEMORATION_SCIENTIFIC".to_string()]);
    after.deals = Some(serde_json::json!({ "v": 1 }));
    let shown_again: TilesChunk = serde_json::from_value(serde_json::json!({
        "turn": 2, "width": 4, "height": 4,
        "plots": [{ "x": 1, "y": 1, "vis": true, "o": 0, "oc": 1 }]
    }))
    .expect("a readable plot");
    let tiles = Snapshot::from_chunks(&[shown_again]);
    for kind in kinds {
        if VERDICT_ROW_KINDS.contains(&kind) {
            continue;
        }
        let verb = match kind {
            "unit" => "MOVE_TO",
            "dedication" => "COMMEMORATION_SCIENTIFIC",
            _ => "",
        };
        let probe = order(kind, Some(1), Some(verb), Some((1, 1)));
        let verdict = verify_order(&probe, before.turn, &before, &after, &tiles, &[]);
        assert!(
            (verdict != Verdict::Unverifiable) != unverifiable_kind(kind),
            "order kind {kind:?} is neither checked by `verify_order` nor listed in \
                 UNVERIFIABLE_ORDER_KINDS with a reason (got {verdict:?})"
        );
    }
    for (kind, why) in UNVERIFIABLE_ORDER_KINDS {
        assert!(!why.is_empty(), "{kind} needs a reason");
    }
    for (verb, why) in UNVERIFIABLE_UNIT_VERBS {
        assert!(!why.is_empty(), "{verb} needs a reason");
    }
}

/// KEEP is the city still ours with the host no longer waiting on the
/// decision; RAZE is the city gone or a citizen smaller next turn (or, on
/// a same-turn frame, the decision consumed); LIBERATE is the founder the
/// decision frame named holding the plot.
#[test]
fn a_city_disposition_is_verified_by_who_holds_the_city_next_frame() {
    let mut before = frame(30);
    before.cities = vec![StateCity {
        id: 7,
        name: "Antium".to_string(),
        x: 4,
        y: 4,
        pop: 4,
        // Taken from Firaxis player 3; founded by player 5.
        captured_from: Some(3),
        original_owner: Some(5),
        ..StateCity::default()
    }];
    let order = |verb: &str| IssuedOrder {
        kind: "city".to_string(),
        subject: Some(7),
        verb: Some(verb.to_string()),
        pos: Some((4, 4)),
    };
    let mut kept = frame(31);
    kept.cities = before.cities.clone();
    kept.cities[0].captured_from = None;
    let gone = frame(31);

    assert_eq!(
        check(&order("KEEP"), &before, &kept, &[]),
        Verdict::Verified
    );
    // Still pending: the host did not take the directive.
    assert_eq!(
        check(&order("KEEP"), &before, &before, &[]),
        failed("not_kept")
    );
    assert_eq!(
        check(&order("KEEP"), &before, &gone, &[]),
        failed("city_gone")
    );

    assert_eq!(
        check(&order("RAZE"), &before, &gone, &[]),
        Verdict::Verified
    );
    let mut burning = kept.clone();
    burning.cities[0].pop = 3;
    assert_eq!(
        check(&order("RAZE"), &before, &burning, &[]),
        Verdict::Verified
    );
    let mut same_turn = kept.clone();
    same_turn.turn = 30;
    same_turn.frame = 1;
    assert_eq!(
        check(&order("RAZE"), &before, &same_turn, &[]),
        Verdict::Verified
    );
    assert_eq!(
        check(&order("RAZE"), &before, &kept, &[]),
        failed("not_razed")
    );

    let foreign = |player: usize| {
        let mut after = frame(31);
        after.rivals.push(StateRival {
            player,
            cities: vec![StateCity {
                id: 7,
                x: 4,
                y: 4,
                ..StateCity::default()
            }],
            ..StateRival::default()
        });
        after
    };
    assert_eq!(
        check(&order("LIBERATE"), &before, &foreign(5), &[]),
        Verdict::Verified
    );
    assert_eq!(
        check(&order("LIBERATE"), &before, &foreign(3), &[]),
        failed("liberated_to_another")
    );
    assert_eq!(
        check(&order("RESTORE"), &before, &foreign(3), &[]),
        Verdict::Verified
    );
    assert_eq!(
        check(&order("LIBERATE"), &before, &kept, &[]),
        failed("not_liberated")
    );
    assert_eq!(
        check(&order("LIBERATE"), &before, &gone, &[]),
        failed("not_liberated")
    );
}

#[test]
fn the_verdict_rows_carry_the_turn_and_a_tally_the_mod_can_re_emit() {
    let checks = vec![
        OrderCheck {
            order: order("unit", Some(7), Some("MOVE_TO"), Some((3, 3))),
            verdict: Verdict::Verified,
        },
        OrderCheck {
            order: order("produce", Some(65_536), Some("BUILDING_MONUMENT"), None),
            verdict: failed("producing=UNIT_WARRIOR"),
        },
        OrderCheck {
            order: order("delegation", Some(2), Some("DIPLOMATIC_DELEGATION"), None),
            verdict: Verdict::Unverifiable,
        },
    ];
    let rows: Vec<String> = verdict_rows(42, &checks)
        .iter()
        .map(Order::to_json)
        .collect();
    assert_eq!(
        rows,
        vec![
            r#"{"kind":"order_verified","subject":7,"verb":"unit:MOVE_TO","x":42,"y":-1}"#,
            r#"{"kind":"order_failed","subject":65536,"verb":"produce:BUILDING_MONUMENT producing=UNIT_WARRIOR","x":42,"y":-1}"#,
            r#"{"kind":"turn_verified","subject":42,"verb":"issued=3 verified=1 failed=1 unverifiable=1","x":null,"y":null}"#,
        ]
    );
}

#[test]
fn the_reply_keeps_its_orders_and_note_when_verdicts_are_appended() {
    let reply = r#"{"turn":43,"orders":[{"kind":"research","subject":null,"verb":"TECH_WRITING","x":null,"y":null}],"note":"roster=1"}"#;
    let rows = verdict_rows(42, &[]);
    let joined = append_rows_to_reply(reply, &rows);
    let value: serde_json::Value = serde_json::from_str(&joined).unwrap();
    assert_eq!(value["note"], "roster=1");
    assert_eq!(value["turn"], 43);
    assert_eq!(value["orders"].as_array().unwrap().len(), 2);
    assert_eq!(value["orders"][1]["kind"], "turn_verified");
    // The verdict rows are not orders: the next turn's pending set excludes them.
    let issued = IssuedOrder::from_reply(&joined);
    assert_eq!(
        issued,
        vec![order("research", None, Some("TECH_WRITING"), None)]
    );
    assert_eq!(append_rows_to_reply(reply, &[]), reply);
}

#[test]
fn pending_orders_are_settled_by_the_next_turn_and_not_by_a_frame_of_the_same_turn() {
    let dir = std::env::temp_dir().join(format!("civvis-postcond-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let events = dir.join("events.jsonl");
    // The relay's own encoding, `": "` spacing included.
    std::fs::write(
        &events,
        "{\"kind\": \"turn\", \"turn\": 42, \"ctx\": \"agent\"}\n\
             {\"kind\": \"deal_closed\", \"turn\": 42, \"from\": 2, \"ctx\": \"agent\"}\n",
    )
    .unwrap();

    let mut before = frame(42);
    before.units = vec![unit(7, "UNIT_WARRIOR", 1, 1)];
    let mut pending = vec![PendingOrders {
        turn: 42,
        frame: 0,
        orders: vec![
            order("unit", Some(7), Some("MOVE_TO"), Some((3, 1))),
            order("sell", Some(2), Some("FAVOR=10"), Some((60, 0))),
        ],
        before,
    }];

    // A combat frame of the same turn answers nothing.
    let mut same_turn = frame(42);
    same_turn.frame = 1;
    assert!(settle_pending_orders(
        &mut pending,
        &events,
        &same_turn,
        &no_tiles(),
        &mut HostOrderRefusals::default(),
    )
    .is_empty());
    assert_eq!(pending.len(), 1);

    let mut next = frame(43);
    next.units = vec![unit(7, "UNIT_WARRIOR", 2, 1)];
    let rows: Vec<String> = settle_pending_orders(
        &mut pending,
        &events,
        &next,
        &no_tiles(),
        &mut HostOrderRefusals::default(),
    )
    .iter()
    .map(Order::to_json)
    .collect();
    assert!(pending.is_empty());
    assert_eq!(
        rows,
        vec![
            r#"{"kind":"order_verified","subject":7,"verb":"unit:MOVE_TO","x":42,"y":-1}"#,
            r#"{"kind":"order_verified","subject":2,"verb":"sell:FAVOR=10","x":42,"y":-1}"#,
            r#"{"kind":"turn_verified","subject":42,"verb":"issued=2 verified=2 failed=0 unverifiable=0","x":null,"y":null}"#,
        ]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn museum_swap_requires_both_native_inventory_slots_not_a_request() {
    let work = |kind: &str| civvis::mirror::StateGreatWork {
        kind: kind.into(),
        building: "BUILDING_MUSEUM_ART".into(),
        slot: 0,
        ..Default::default()
    };
    let mut before = frame(20);
    let mut source = city(10, 1, 1, None);
    source.great_works = Some(vec![work("ART_A")]);
    let mut destination = city(20, 2, 2, None);
    destination.great_works = Some(vec![work("ART_B")]);
    before.cities = vec![source, destination];
    let mut after = before.clone();
    after.turn = 21;
    let swap = order("museum_swap", Some(10), Some("ART_A"), Some((20, 0)));
    let request = serde_json::json!({"kind":"museum_swap_requested","requested":true,"turn":20});
    assert_eq!(
        check(&swap, &before, &after, &[request]),
        failed("museum_swap_not_observed")
    );
    after.cities[1].great_works = Some(vec![work("ART_A")]);
    assert_eq!(
        check(&swap, &before, &after, &[]),
        failed("museum_swap_not_observed")
    );
    after.cities[0].great_works = Some(vec![work("ART_B")]);
    assert_eq!(check(&swap, &before, &after, &[]), Verdict::Verified);
    after.cities[0].great_works = None;
    assert_eq!(
        check(&swap, &before, &after, &[]),
        failed("museum_inventory_unknown")
    );
    after.cities.pop();
    assert_eq!(
        check(&swap, &before, &after, &[]),
        failed("museum_not_ours")
    );
    let mut after = before.clone();
    after.cities[1].great_works = Some(vec![work("ART_A")]);
    after.cities[0].great_works = Some(vec![]);
    assert_eq!(
        check(&swap, &before, &after, &[]),
        failed("museum_swap_not_observed")
    );
    before.cities[1].great_works = Some(vec![]);
    assert_eq!(check(&swap, &before, &after, &[]), Verdict::Verified);
    // A new Great Work created into the slot the work left does not hide
    // the swap (live civvis-20261115T114552Z t143)...
    after.cities[0].great_works = Some(vec![work("ART_NEW")]);
    assert_eq!(check(&swap, &before, &after, &[]), Verdict::Verified);
    // ...but a work the source museum already held, now in that slot, is
    // not a new one, and a swap for a held work still wants that work back.
    let other_slot = civvis::mirror::StateGreatWork {
        slot: 1,
        ..work("ART_C")
    };
    before.cities[0].great_works = Some(vec![work("ART_A"), other_slot]);
    after.cities[0].great_works = Some(vec![work("ART_C")]);
    assert_eq!(
        check(&swap, &before, &after, &[]),
        failed("museum_swap_not_observed")
    );
    before.cities[1].great_works = Some(vec![work("ART_B")]);
    after.cities[0].great_works = Some(vec![work("ART_NEW")]);
    assert_eq!(
        check(&swap, &before, &after, &[]),
        failed("museum_swap_not_observed")
    );
}

#[test]
fn a_product_transfer_needs_the_original_copy_in_the_new_city() {
    let work = civvis::mirror::StateGreatWork {
        kind: "GREATWORK_PRODUCT_SILK_4".into(),
        object: "GREATWORKOBJECT_PRODUCT".into(),
        instance: Some(42),
        ..Default::default()
    };
    let transfer = order("move_product", Some(7), Some(&work.kind), Some((9, 42)));
    let mut before = frame(81);
    before.cities = vec![city(7, 1, 2, None), city(9, 4, 6, None)];
    before.cities[0].great_works = Some(vec![work.clone()]);
    before.cities[1].great_works = Some(vec![]);
    let mut after = before.clone();
    after.turn += 1;
    after.cities[1].great_works = Some(vec![work.clone()]);
    let verdict = |after: &StateSnapshot| check(&transfer, &before, after, &[]);
    assert_eq!(verdict(&after), failed("product_not_moved"));
    after.cities[0].great_works = Some(vec![]);
    assert_eq!(verdict(&after), Verdict::Verified);
    after.cities[1].great_works.as_mut().unwrap()[0].instance = Some(43);
    assert_eq!(verdict(&after), failed("product_not_moved"));
    after.cities[1].great_works = None;
    assert_eq!(verdict(&after), Verdict::Unverifiable);
}

#[test]
fn writing_evacuation_requires_source_empty_and_exact_destination_inventory() {
    let writing = civvis::mirror::StateGreatWork {
        kind: "GREATWORK_CERVANTES_1".into(),
        object: "GREATWORKOBJECT_WRITING".into(),
        building: "BUILDING_AMPHITHEATER".into(),
        slot: 0,
        ..Default::default()
    };
    let mut before = frame(20);
    let mut source = city(10, 1, 1, None);
    source.great_works = Some(vec![writing.clone()]);
    let mut destination = city(20, 2, 2, None);
    destination.great_works = Some(vec![]);
    before.cities = vec![source, destination];
    let evacuation = order(
        "writing_evacuation",
        Some(10),
        Some("GREATWORK_CERVANTES_1"),
        Some((20, 0)),
    );
    let mut after = before.clone();
    after.turn = 21;
    let request =
        serde_json::json!({"kind":"writing_evacuation_requested","requested":true,"turn":20});
    assert_eq!(
        check(&evacuation, &before, &after, &[request]),
        failed("museum_swap_not_observed")
    );
    after.cities[1].great_works = Some(vec![writing]);
    assert_eq!(
        check(&evacuation, &before, &after, &[]),
        failed("museum_swap_not_observed")
    );
    after.cities[0].great_works = Some(vec![]);
    assert_eq!(check(&evacuation, &before, &after, &[]), Verdict::Verified);
    after.cities[0].great_works = None;
    assert_eq!(
        check(&evacuation, &before, &after, &[]),
        failed("museum_inventory_unknown")
    );
}

#[test]
fn writing_evacuation_survives_capture_only_with_the_work_in_the_requested_slot() {
    let work = civvis::mirror::StateGreatWork {
        kind: "GREATWORK_SHELLEY_1".into(),
        object: "GREATWORKOBJECT_WRITING".into(),
        building: "BUILDING_AMPHITHEATER".into(),
        slot: 0,
        ..Default::default()
    };
    let mut before = frame(191);
    let mut source = city(10, 12, 15, None);
    source.great_works = Some(vec![work.clone()]);
    let mut dest = city(20, 9, 14, None);
    dest.great_works = Some(vec![]);
    before.cities = vec![source, dest.clone()];
    let rescue = order(
        "writing_evacuation",
        Some(10),
        Some(&work.kind),
        Some((20, 1)),
    );
    let mut after = frame(192);
    let mut arrived = work;
    arrived.slot = 1;
    dest.great_works = Some(vec![arrived]);
    after.cities.push(dest);
    // A city absent from the new frame alone does not prove capture.
    assert_eq!(
        check(&rescue, &before, &after, &[]),
        failed("museum_not_ours")
    );
    after.rivals.push(StateRival {
        cities: vec![city(300, 12, 15, None)],
        ..Default::default()
    });
    assert_eq!(check(&rescue, &before, &after, &[]), Verdict::Verified);
    let rejected = |snapshot: &StateSnapshot| {
        assert_ne!(check(&rescue, &before, snapshot, &[]), Verdict::Verified);
    };
    let mut other = after.clone();
    other.rivals[0].cities[0].x += 1;
    rejected(&other);
    let mut stale = after.clone();
    stale.turn += 1;
    rejected(&stale);
    let mut ours = after.clone();
    ours.cities.push(city(11, 12, 15, None));
    rejected(&ours);
    let mut wrong = after.clone();
    wrong.cities[0].great_works.as_mut().unwrap()[0].slot = 0;
    rejected(&wrong);
    let mut wrong = after.clone();
    wrong.cities[0].great_works.as_mut().unwrap()[0].kind = "GREATWORK_SHELLEY_2".into();
    rejected(&wrong);
    let mut wrong = after.clone();
    wrong.cities[0].great_works.as_mut().unwrap()[0].object = "GREATWORKOBJECT_MUSIC".into();
    rejected(&wrong);
    after.cities[0].great_works = None;
    rejected(&after);
}

#[test]
fn palace_rehang_is_verified_when_the_work_left_the_palace_for_its_slot() {
    let work = |building: &str, slot: i32| civvis::mirror::StateGreatWork {
        kind: "GREATWORK_BABYLON_RUMI_1".into(),
        object: "GREATWORKOBJECT_WRITING".into(),
        building: building.into(),
        slot,
        ..Default::default()
    };
    let mut before = frame(20);
    let mut palace = city(10, 1, 1, None);
    palace.great_works = Some(vec![work("BUILDING_PALACE", 0)]);
    let mut destination = city(20, 2, 2, None);
    destination.great_works = Some(vec![]);
    before.cities = vec![palace, destination];
    let rehang = order(
        "palace_rehang",
        Some(10),
        Some("GREATWORK_BABYLON_RUMI_1"),
        Some((20, 1)),
    );
    let mut after = before.clone();
    after.turn = 21;
    assert_eq!(
        check(&rehang, &before, &after, &[]),
        failed("palace_rehang_not_moved:left=false,arrived=false")
    );
    after.cities[0].great_works = Some(vec![]);
    after.cities[1].great_works = Some(vec![work("BUILDING_AMPHITHEATER", 1)]);
    assert_eq!(check(&rehang, &before, &after, &[]), Verdict::Verified);
    after.cities[1].great_works = None;
    assert_eq!(
        check(&rehang, &before, &after, &[]),
        failed("palace_rehang_inventory_unknown")
    );
}

#[test]
fn favor_market_keeps_the_preferred_target_and_skips_wars_and_vote_leaders() {
    let state = StateSnapshot {
        rivals: vec![
            StateRival {
                player: 4,
                dvp: Some(FAVOR_BUYER_DVP_MAX),
                ..Default::default()
            },
            StateRival {
                player: 3,
                at_war: true,
                ..Default::default()
            },
            StateRival {
                player: 2,
                ..Default::default()
            },
            StateRival {
                player: 7,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let favor = |kind| Order {
        kind,
        subject: Some(7),
        verb: Some("FAVOR=20".into()),
        pos: Some((45, 0)),
    };
    let mut sale = [favor("sell")];
    assert!(prepare_favor_market(&state, &mut sale));
    assert_eq!(sale[0].kind, "favor_market");
    assert_eq!(sale[0].subject, Some(7));
    assert_eq!(sale[0].verb.as_deref(), Some("sell:FAVOR=20;2"));
    assert_eq!(sale[0].pos, Some((45, 0)));

    let mut buy = [favor("buy")];
    assert!(prepare_favor_market(&state, &mut buy));
    assert_eq!(buy[0].verb.as_deref(), Some("buy:FAVOR=20;2,4"));
    let mut contested = [
        favor("sell"),
        Order {
            kind: "peace",
            subject: Some(3),
            verb: None,
            pos: None,
        },
    ];
    assert!(!prepare_favor_market(&state, &mut contested));
    assert_eq!(contested[0].kind, "sell");
}

#[test]
fn aerodrome_encampment_and_capital_spy_spawns_verify_production() {
    use civvis::mirror::StateDistrict;

    let mut before = frame(169);
    let mut edinburgh = city(65_536, 15, 25, Some("UNIT_BOMBER"));
    edinburgh.capital = true;
    edinburgh.districts = vec![
        StateDistrict {
            kind: "DISTRICT_AERODROME".to_string(),
            x: 13,
            y: 25,
            complete: true,
            ..StateDistrict::default()
        },
        StateDistrict {
            kind: "DISTRICT_ENCAMPMENT".to_string(),
            x: 17,
            y: 25,
            complete: true,
            ..StateDistrict::default()
        },
        StateDistrict {
            kind: "DISTRICT_CAMPUS".to_string(),
            x: 15,
            y: 28,
            complete: true,
            ..StateDistrict::default()
        },
    ];
    let mut outlier = city(131_072, 30, 25, Some("UNIT_SPY"));
    outlier.capital = false;
    before.cities = vec![edinburgh.clone(), outlier.clone()];

    // Bomber finishes and spawns on the city's Aerodrome 2 tiles away.
    let mut after_bomber = frame(170);
    let mut edinburgh_idle = edinburgh.clone();
    edinburgh_idle.producing = None;
    after_bomber.cities = vec![edinburgh_idle.clone(), outlier.clone()];
    after_bomber.units = vec![unit(6_553_629, "UNIT_BOMBER", 13, 25)];
    let build_bomber = order("produce", Some(65_536), Some("UNIT_BOMBER"), None);
    assert_eq!(
        check(&build_bomber, &before, &after_bomber, &[]),
        Verdict::Verified,
        "a Bomber spawned on the city's completed Aerodrome must verify production"
    );

    // An incomplete Aerodrome or a non-military Campus must not verify a distant spawn.
    let mut after_campus_spawn = after_bomber.clone();
    after_campus_spawn.units = vec![unit(6_553_630, "UNIT_BOMBER", 15, 28)];
    assert_eq!(
        check(&build_bomber, &before, &after_campus_spawn, &[]),
        failed("producing=nothing")
    );
    let mut after_incomplete_aero = after_bomber.clone();
    after_incomplete_aero.cities[0].districts[0].complete = false;
    assert_eq!(
        check(&build_bomber, &before, &after_incomplete_aero, &[]),
        failed("producing=nothing")
    );

    // A land combat unit spawned on the city's Encampment 2 tiles away verifies.
    let mut after_encampment = frame(170);
    after_encampment.cities = vec![edinburgh_idle.clone(), outlier.clone()];
    after_encampment.units = vec![unit(7_000_001, "UNIT_CUIRASSIER", 17, 25)];
    let build_cuirassier = order("produce", Some(65_536), Some("UNIT_CUIRASSIER"), None);
    assert_eq!(
        check(&build_cuirassier, &before, &after_encampment, &[]),
        Verdict::Verified
    );

    // A Spy trained in an outlying city spawns in the player's capital.
    let mut after_spy = frame(170);
    let mut outlier_idle = outlier.clone();
    outlier_idle.producing = None;
    after_spy.cities = vec![edinburgh_idle.clone(), outlier_idle.clone()];
    after_spy.units = vec![unit(8_000_001, "UNIT_SPY", 15, 25)];
    let build_spy = order("produce", Some(131_072), Some("UNIT_SPY"), None);
    assert_eq!(
        check(&build_spy, &before, &after_spy, &[]),
        Verdict::Verified,
        "a Spy built in a secondary city spawns in the capital"
    );

    // Non-spy units spawning in the capital do not verify another city's build.
    let mut after_capital_warrior = after_spy.clone();
    after_capital_warrior.units = vec![unit(8_000_002, "UNIT_WARRIOR", 15, 25)];
    let build_warrior = order("produce", Some(131_072), Some("UNIT_WARRIOR"), None);
    assert_eq!(
        check(&build_warrior, &before, &after_capital_warrior, &[]),
        failed("producing=nothing")
    );
}

#[test]
fn later_same_turn_queue_and_interturn_wall_damage_verify_bombarded_repairs() {
    let repair = order(
        "produce",
        Some(65_536),
        Some("PROJECT_REPAIR_OUTER_DEFENSES"),
        None,
    );
    let mut before = frame(136);
    before.cities = vec![city(65_536, 20, 20, Some("UNIT_SPY"))];
    before.cities[0].wall_damage = 100.0;

    // Frame 1 confirms the host accepted the repair, even if interturn
    // bombardment cancels it before turn 137 with walls still at 100/100.
    let mut same_turn = frame(136);
    same_turn.frame = 1;
    same_turn.cities = vec![city(65_536, 20, 20, Some("PROJECT_REPAIR_OUTER_DEFENSES"))];
    same_turn.cities[0].wall_damage = 100.0;

    let mut after_same_dmg = frame(137);
    after_same_dmg.cities = vec![city(65_536, 20, 20, None)];
    after_same_dmg.cities[0].wall_damage = 100.0;

    let pending = PendingOrders {
        turn: 136,
        frame: 0,
        orders: vec![repair.clone()],
        before: before.clone(),
    };
    let checks = judge_alone(
        &pending,
        &after_same_dmg,
        &no_tiles(),
        &[],
        &pending.orders,
        &[same_turn],
        LaterFrames::default(),
    );
    assert_eq!(
        checks[0].verdict,
        Verdict::Verified,
        "a later same-turn frame showing the project queued proves host acceptance"
    );

    // An order issued when the repair was already queued on `before` also
    // verifies if interturn bombardment cleared it.
    let mut already_repairing = frame(136);
    already_repairing.cities = vec![city(65_536, 20, 20, Some("PROJECT_REPAIR_OUTER_DEFENSES"))];
    already_repairing.cities[0].wall_damage = 100.0;
    assert_eq!(
        check(&repair, &already_repairing, &after_same_dmg, &[]),
        Verdict::Verified
    );

    // Without a later same-turn frame, rising wall damage (68 -> 400) shows
    // interturn bombardment cancelled the repair rather than a host refusal.
    let mut before_hit = frame(240);
    before_hit.cities = vec![city(65_536, 20, 20, Some("UNIT_HELICOPTER"))];
    before_hit.cities[0].wall_damage = 68.0;
    let mut after_hit = frame(241);
    after_hit.cities = vec![city(65_536, 20, 20, None)];
    after_hit.cities[0].wall_damage = 400.0;
    assert_eq!(
        check(&repair, &before_hit, &after_hit, &[]),
        Verdict::Unverifiable
    );
}

#[test]
fn consumed_prophet_entering_belief_confirmation_verifies_religion_order() {
    let found = order(
        "religion",
        None,
        Some("BELIEF_WORK_ETHIC,BELIEF_TITHE"),
        None,
    );

    let mut before = frame(62);
    before.prophet_pending = true;
    before.units = vec![unit(1_638_407, "UNIT_GREAT_PROPHET", 11, 13)];

    // Prophet activated on frame 1 of turn 62: consumed before turn 63 frame 0,
    // while `prophet_pending` stays true for belief confirmation.
    let mut after_activated = frame(63);
    after_activated.prophet_pending = true;
    assert_eq!(
        check(&found, &before, &after_activated, &[]),
        Verdict::Verified,
        "consuming the Great Prophet into the confirmation window verifies step 1"
    );

    // If the Prophet is still standing on the map, the order did not activate it.
    let mut after_still_there = frame(63);
    after_still_there.prophet_pending = true;
    after_still_there.units = before.units.clone();
    assert_eq!(
        check(&found, &before, &after_still_there, &[]),
        failed("not_founded")
    );

    // In step 2 (no Prophet on `before`), staying un-founded is still a failure.
    let mut before_confirm = frame(63);
    before_confirm.prophet_pending = true;
    assert_eq!(
        check(&found, &before_confirm, &after_activated, &[]),
        failed("not_founded")
    );
}

#[test]
fn retreating_rock_band_capture_verifies_via_same_turn_displacement_and_arrival() {
    // Mirrors native civvis-t12-20261222T154244Z t123/t125: our Galley steps
    // onto an enemy UNIT_ROCK_BAND (CanRetreatWhenCaptured="True"), pushing it
    // back to its owner's city at full HP while our Galley keeps moving.
    let seat = civvis::mirror::Seat {
        local_player: 0,
        players: 6,
        civ: "CIVILIZATION_OTTOMAN".into(),
        leader: "LEADER_SULEIMAN".into(),
        ..civvis::mirror::Seat::default()
    };
    let make_band = |x, y| {
        let mut u = unit(17_235_975, "UNIT_ROCK_BAND", x, y);
        u.player = 4;
        u.hp = 100.0;
        u
    };
    let mut before = frame(123);
    before.seat = seat.clone();
    before.units = vec![unit(4_259_880, "UNIT_GALLEY", 18, 8)];
    before.hostiles = vec![make_band(18, 7)];

    let mut same_turn_after = frame(123);
    same_turn_after.frame = 1;
    same_turn_after.seat = seat.clone();
    same_turn_after.units = vec![unit(4_259_880, "UNIT_GALLEY", 16, 5)];
    same_turn_after.hostiles = vec![make_band(19, 4)];

    let mut next_turn = frame(124);
    next_turn.seat = seat.clone();
    next_turn.units = vec![unit(4_259_880, "UNIT_GALLEY", 16, 5)];
    next_turn.hostiles = vec![make_band(19, 4)];

    let capture = order("unit", Some(4_259_880), Some("CAPTURE"), Some((18, 7)));
    let pending = PendingOrders {
        turn: 123,
        frame: 0,
        orders: vec![
            capture.clone(),
            order("unit", Some(4_259_880), Some("MOVE_TO"), Some((16, 5))),
        ],
        before: before.clone(),
    };

    // 1. Same-turn displacement of the retreating Rock Band verifies CAPTURE
    // even when the Rock Band remains visible at full HP in its home city.
    let via_displacement = judge_alone(
        &pending,
        &next_turn,
        &Snapshot::from_chunks(&[]),
        &[],
        &pending.orders,
        std::slice::from_ref(&same_turn_after),
        LaterFrames::default(),
    );
    assert_eq!(via_displacement[0].verdict, Verdict::Verified);

    // 2. Native host_move arrival at (18, 7) also verifies CAPTURE even when
    // the Galley kept sailing and no intermediate frame saw it at (18, 7).
    let mut arrivals = host_move_postconditions::ArrivalLog::default();
    let seat_ev = serde_json::json!({"ctx":"agent","run":"rb-test","kind":"seat"});
    let wake_ev = serde_json::json!({"ctx":"agent","run":"rb-test","kind":"orders_peek_wake","turn":123,"frame":0});
    let move_ev = serde_json::json!({
        "ctx":"agent","run":"rb-test","kind":"host_move","turn":123,
        "unit":4_259_880,"unit_kind":"UNIT_GALLEY","locally_visible":true,
        "from_x":18,"from_y":8,"x":18,"y":7
    });
    arrivals.note_seat(&seat_ev);
    arrivals.note(&wake_ev, "orders_peek_wake", Some(&seat));
    arrivals.note(&move_ev, "host_move", Some(&seat));
    assert!(arrivals.reached(&pending, &capture, &pending.orders));

    // 3. Without same-turn displacement or arrival evidence, a Rock Band that
    // merely walked away on the rival's own turn between t123 and t124 does not
    // falsely verify a failed CAPTURE.
    let unverified = judge_alone(
        &pending,
        &next_turn,
        &Snapshot::from_chunks(&[]),
        &[],
        &[],
        &[],
        LaterFrames::default(),
    );
    assert_eq!(unverified[0].verdict, failed("not_captured"));
}

#[test]
fn improve_verifies_on_improvement_replacement_started() {
    // Live Khmer t160/t168 & England t134: removing a non-connecting
    // improvement (`UNITOPERATION_REMOVE_IMPROVEMENT`) before building a Mine
    // next turn emits `improvement_replacement_started` without spending a
    // Builder charge on the clear turn.
    let mut before = frame(160);
    let mut builder = unit(500, "UNIT_BUILDER", 20, 15);
    builder.build_charges = Some(3);
    before.units = vec![builder.clone()];
    let mut after = frame(161);
    after.units = vec![builder];
    let improve = order(
        "unit",
        Some(500),
        Some("IMPROVE:IMPROVEMENT_MINE"),
        Some((20, 15)),
    );
    let cleared_chunk: civvis::mirror::TilesChunk = serde_json::from_value(serde_json::json!({
        "kind": "tiles",
        "turn": 161,
        "width": 40,
        "height": 30,
        "plots": [{"x": 20, "y": 15, "t": "TERRAIN_GRASS_HILLS", "o": 0, "vis": true}]
    }))
    .unwrap();
    let cleared_tiles = Snapshot::from_chunks(&[cleared_chunk]);
    let started = event(
        r#"{"kind":"improvement_replacement_started","turn":160,"unit":500,"x":20,"y":15,"resource":"RESOURCE_ALUMINUM","previous":"IMPROVEMENT_LUMBER_MILL","want":"IMPROVEMENT_MINE"}"#,
    );
    assert_eq!(
        verify_order(
            &improve,
            160,
            &before,
            &after,
            &cleared_tiles,
            std::slice::from_ref(&started),
        ),
        Verdict::Verified
    );
    // If the old improvement is still sitting on the plot, replacement did not clear it.
    let unchanged_chunk: civvis::mirror::TilesChunk = serde_json::from_value(serde_json::json!({
        "kind": "tiles",
        "turn": 161,
        "width": 40,
        "height": 30,
        "plots": [{"x": 20, "y": 15, "t": "TERRAIN_GRASS_HILLS", "im": "IMPROVEMENT_LUMBER_MILL", "o": 0, "vis": true}]
    }))
    .unwrap();
    let unchanged_tiles = Snapshot::from_chunks(&[unchanged_chunk]);
    assert_eq!(
        verify_order(&improve, 160, &before, &after, &unchanged_tiles, &[started]),
        failed("no_improvement")
    );
}

#[test]
fn sibling_kill_marks_superseded_followup_strike_unverifiable() {
    // Same-frame multi-attacker overkill: sibling unit 200 killed the enemy on
    // (13, 11), so unit 100's follow-up ATTACK / RANGE_ATTACK has no enemy left
    // and must grade Unverifiable rather than poisoning refusal strikes.
    let mut before = frame(23);
    before.seat.local_player = 0;
    before.units = vec![
        unit(100, "UNIT_WARRIOR", 12, 11),
        unit(200, "UNIT_ARCHER", 11, 11),
    ];
    let mut enemy = unit(900, "UNIT_WARRIOR", 13, 11);
    enemy.player = 63;
    before.hostiles = vec![enemy];

    let mut after = frame(24);
    after.seat.local_player = 0;
    after.units = before.units.clone();

    let melee = order("unit", Some(100), Some("ATTACK"), Some((13, 11)));
    let ranged = order("unit", Some(100), Some("RANGE_ATTACK"), Some((13, 11)));
    let sibling_kill = event(
        r#"{"kind":"combat","turn":23,"attacker":{"id":200,"player":0},"defender":{"id":900,"x":13,"y":11},"defender_killed":true}"#,
    );
    assert_eq!(
        check(&melee, &before, &after, std::slice::from_ref(&sibling_kill)),
        Verdict::Unverifiable
    );
    assert_eq!(
        check(
            &ranged,
            &before,
            &after,
            std::slice::from_ref(&sibling_kill)
        ),
        Verdict::Unverifiable
    );
    // A targetless `range_attack_refused` after the sibling kill is also overkill.
    let refused_after_kill = event(
        r#"{"kind":"range_attack_refused","turn":23,"unit":100,"x":13,"y":11,"why":"can_start=false,no_reasons [p4r]"}"#,
    );
    assert_eq!(
        check(
            &ranged,
            &before,
            &after,
            &[sibling_kill.clone(), refused_after_kill]
        ),
        Verdict::Unverifiable
    );
    // Explicit war refusal still fails even if a sibling fought there.
    let war_refused = event(r#"{"kind":"war_refused","turn":23,"unit":100,"x":13,"y":11}"#);
    assert_eq!(
        check(
            &ranged,
            &before,
            &after,
            &[sibling_kill.clone(), war_refused]
        ),
        failed("would_declare_war")
    );
    // A foreign kill (player != local_player) does NOT excuse an unproven strike.
    let foreign_kill = event(
        r#"{"kind":"combat","turn":23,"attacker":{"id":777,"player":2},"defender":{"id":900,"x":13,"y":11},"defender_killed":true}"#,
    );
    assert_eq!(
        check(&melee, &before, &after, &[foreign_kill]),
        failed("attacker_unproven")
    );
}

#[test]
fn consumed_builder_move_to_verifies_when_improved_on_destination() {
    let mut before = frame(80);
    let mut builder = unit(888, "UNIT_BUILDER", 10, 10);
    builder.build_charges = Some(1);
    before.units = vec![builder];
    let after = frame(81);
    let move_to = order("unit", Some(888), Some("MOVE_TO"), Some((11, 10)));
    let improve = order(
        "unit",
        Some(888),
        Some("IMPROVE:IMPROVEMENT_MINE"),
        Some((11, 10)),
    );
    let pending = PendingOrders {
        turn: 80,
        frame: 0,
        orders: vec![move_to.clone(), improve.clone()],
        before,
    };
    let improved = event(r#"{"kind":"improved","turn":80,"x":11,"y":10,"im":"IMPROVEMENT_MINE"}"#);
    let checks = judge_alone(
        &pending,
        &after,
        &Snapshot::from_chunks(&[]),
        &[improved],
        &pending.orders,
        &[],
        LaterFrames::default(),
    );
    assert_eq!(checks[0].verdict, Verdict::Verified);
    assert_eq!(checks[1].verdict, Verdict::Verified);
}

#[test]
fn sibling_kill_still_unverifiable_when_a_different_hostile_walks_onto_the_tile_interturn() {
    let mut before = frame(68);
    before.seat.local_player = 0;
    before.units = vec![
        unit(393220, "UNIT_ARCHER", 42, 33),
        unit(1441792, "UNIT_ARCHER", 42, 34),
    ];
    let mut killed_galley = unit(786439, "UNIT_GALLEY", 41, 33);
    killed_galley.player = 4;
    before.hostiles = vec![killed_galley];

    // Another hostile ship (different id) enters (41, 33) during the interturn.
    let mut after = frame(69);
    after.seat.local_player = 0;
    after.units = before.units.clone();
    let mut replacement = unit(999999, "UNIT_GALLEY", 41, 33);
    replacement.player = 4;
    after.hostiles = vec![replacement];

    let ranged = order("unit", Some(393220), Some("RANGE_ATTACK"), Some((41, 33)));
    let sibling_kill = event(
        r#"{"kind":"combat","turn":68,"attacker":{"id":1441792,"player":0},"defender":{"id":786439,"player":4,"x":41,"y":33},"defender_killed":true}"#,
    );
    assert_eq!(
        check(
            &ranged,
            &before,
            &after,
            std::slice::from_ref(&sibling_kill)
        ),
        Verdict::Unverifiable
    );

    // If the exact same defender id is still alive on `after`, do not excuse it.
    let mut still_alive = unit(786439, "UNIT_GALLEY", 41, 33);
    still_alive.player = 4;
    still_alive.hp = 50.0;
    after.hostiles = vec![still_alive];
    assert_eq!(
        check(&ranged, &before, &after, &[sibling_kill]),
        failed("attacker_unproven")
    );
}

fn grass_snapshot(turn: u32, w: i32, h: i32) -> Snapshot {
    Snapshot::from_chunks(&[TilesChunk {
        turn,
        width: w,
        height: h,
        chunk: 1,
        plots: (0..h)
            .flat_map(|y| {
                (0..w).map(move |x| {
                    serde_json::from_value(serde_json::json!({
                        "x": x, "y": y, "t": "TERRAIN_GRASS"
                    }))
                    .unwrap()
                })
            })
            .collect(),
    }])
}

#[test]
fn filter_live_fortify_drops_fortify_after_attack_range_attack_or_pillage() {
    let snapshot = grass_snapshot(147, 12, 12);
    let mut state = frame(147);
    let mut treb = unit(10, "UNIT_TREBUCHET", 5, 5);
    treb.moves = 2.0;
    treb.max_moves = Some(2.0);
    let mut cav = unit(11, "UNIT_HORSEMAN", 6, 5);
    cav.moves = 4.0;
    cav.max_moves = Some(4.0);
    let mut idle = unit(12, "UNIT_WARRIOR", 7, 5);
    idle.moves = 2.0;
    idle.max_moves = Some(2.0);
    state.units = vec![treb, cav, idle];
    let mirror = civvis::mirror::LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let planned = mirror.game.clone();

    let mut orders = vec![
        Order {
            kind: "unit",
            subject: Some(10),
            verb: Some("RANGE_ATTACK".into()),
            pos: Some((5, 7)),
        },
        Order {
            kind: "unit",
            subject: Some(10),
            verb: Some("FORTIFY".into()),
            pos: None,
        },
        Order {
            kind: "unit",
            subject: Some(11),
            verb: Some("PILLAGE".into()),
            pos: None,
        },
        Order {
            kind: "unit",
            subject: Some(11),
            verb: Some("FORTIFY".into()),
            pos: None,
        },
        Order {
            kind: "unit",
            subject: Some(12),
            verb: Some("FORTIFY".into()),
            pos: None,
        },
    ];
    let dropped = filter_live_fortify_orders(&mut orders, &mirror, &planned, 0, &state);
    assert_eq!(dropped, 2);
    assert_eq!(orders.len(), 3);
    assert!(orders
        .iter()
        .any(|o| o.subject == Some(12) && o.verb.as_deref() == Some("FORTIFY")));
    assert!(!orders
        .iter()
        .any(|o| o.subject == Some(10) && o.verb.as_deref() == Some("FORTIFY")));
    assert!(!orders
        .iter()
        .any(|o| o.subject == Some(11) && o.verb.as_deref() == Some("FORTIFY")));
}

#[test]
fn cross_frame_fortify_after_earlier_frame_move_is_dropped_even_with_full_moves() {
    let mut ai = civvis::ai::AdvancedAi::new();
    ai.enable_fortify_waits_a_turn();
    let mut refusals = HostMoveRefusals::default();
    let mut state0 = frame(28);
    state0.frame = 0;
    state0.seat.moves_at_turn_start = true;
    let mut u0 = unit(131073, "UNIT_WARRIOR", 54, 42);
    u0.moves = 2.0;
    u0.max_moves = Some(2.0);
    state0.units = vec![u0];
    let f0_orders = vec![Order {
        kind: "unit",
        subject: Some(131073),
        verb: Some("MOVE_TO".into()),
        pos: Some((54, 43)),
    }];
    refusals.record(&f0_orders, &state0, &Default::default());

    // Frame 1 still exports stale full moves (`2/2`) while `activity == "operation"`.
    let mut state1 = frame(28);
    state1.frame = 1;
    state1.seat.moves_at_turn_start = true;
    let mut u1 = unit(131073, "UNIT_WARRIOR", 54, 43);
    u1.moves = 2.0;
    u1.max_moves = Some(2.0);
    u1.activity = Some("operation".into());
    state1.units = vec![u1];
    let mut f1_orders = vec![Order {
        kind: "unit",
        subject: Some(131073),
        verb: Some("FORTIFY".into()),
        pos: None,
    }];
    let mut notes = Vec::new();
    repeated_orders::drop_repeated_orders(&ai, &state1, &mut refusals, &mut f1_orders, &mut notes);
    assert!(
        f1_orders.is_empty(),
        "cross-frame FORTIFY after MOVE_TO must drop"
    );
    assert!(notes
        .iter()
        .any(|n| n.contains("fortify_after_move_dropped=1")));
}

#[test]
fn translate_running_pos_and_noop_drop_collapse_round_trip_while_keeping_act_and_retreat() {
    let snapshot = grass_snapshot(63, 12, 12);
    let a_off = (5, 5);
    let b_off = (6, 5);
    let c_off = (5, 6);
    let a = civvis::hex::offset_to_axial(a_off.0, a_off.1);
    let b = civvis::hex::offset_to_axial(b_off.0, b_off.1);
    let mut state = frame(63);
    let mut u1_s = unit(1001, "UNIT_ARCHER", a_off.0, a_off.1);
    u1_s.moves = 2.0;
    let mut u2_s = unit(1002, "UNIT_HORSEMAN", c_off.0, c_off.1);
    u2_s.moves = 4.0;
    state.units = vec![u1_s, u2_s];
    let mirror = civvis::mirror::LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);
    let u1 = mirror.uid_of[&1001];
    let u2 = mirror.uid_of[&1002];

    // Pure round-trip A -> B -> A for u1, followed by u2 moving onto B:
    // running_pos keeps the return leg B -> A, coalescing folds u1 to MOVE_TO A,
    // and drop_noop_opening_moves removes u1's bounce so u2 cleanly takes B.
    let mut running = std::collections::BTreeMap::new();
    let raw: Vec<Order> = [
        civvis::game::Action::Move { unit: u1, to: b },
        civvis::game::Action::Move { unit: u1, to: a },
        civvis::game::Action::Move { unit: u2, to: b },
    ]
    .iter()
    .filter_map(|act| translate_with_pos(act, &mirror, &state, &mut running))
    .collect();
    assert_eq!(
        raw.len(),
        3,
        "return step B -> A must not be dropped as self_tile_move"
    );
    let (mut orders, _, _) =
        coalesce_unit_paths_except(raw, true, &Default::default(), &Default::default());
    let dropped = drop_noop_opening_moves(&mut orders, &state);
    assert_eq!(dropped, 1);
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].subject, Some(1002));
    assert_eq!(orders[0].pos, Some(b_off));

    // Act-and-retreat: A -> B, PILLAGE, B -> A must keep all three orders.
    let mut running2 = std::collections::BTreeMap::new();
    let retreat: Vec<Order> = [
        civvis::game::Action::Move { unit: u1, to: b },
        civvis::game::Action::Pillage { unit: u1 },
        civvis::game::Action::Move { unit: u1, to: a },
    ]
    .iter()
    .filter_map(|act| translate_with_pos(act, &mirror, &state, &mut running2))
    .collect();
    let (mut retreat_orders, _, _) =
        coalesce_unit_paths_except(retreat, true, &Default::default(), &Default::default());
    assert_eq!(drop_noop_opening_moves(&mut retreat_orders, &state), 0);
    assert_eq!(retreat_orders.len(), 3);
    assert_eq!(retreat_orders[2].pos, Some(a_off));
}

#[test]
fn same_frame_duplicate_move_collision_and_stacked_ranged_deferral() {
    let snapshot = grass_snapshot(50, 12, 12);
    let p_archer = (4, 4);
    let p_horse = (6, 4);
    let p_settler = (6, 5);
    let shared_dest = (5, 4);
    let mid_step = (5, 5);
    let mut state = frame(50);
    let mk = |id, kind: &str, (x, y), moves| {
        let mut u = unit(id, kind, x, y);
        u.moves = moves;
        u.max_moves = Some(moves);
        u
    };
    state.units = vec![
        mk(101, "UNIT_ARCHER", p_archer, 2.0),
        mk(102, "UNIT_WARRIOR", p_archer, 2.0),
        mk(103, "UNIT_HORSEMAN", p_horse, 4.0),
        mk(104, "UNIT_SETTLER", p_settler, 2.0),
    ];
    let mirror = civvis::mirror::LiveMirror::new(&snapshot, &state, 2, 1, 250, 0);

    // Stationary RANGE_ATTACK while stacked with Warrior on exported board is deferred,
    // even if Warrior moves off in the same frame.
    let mut ranged_orders = vec![
        Order {
            kind: "unit",
            subject: Some(102),
            verb: Some("MOVE_TO".into()),
            pos: Some(shared_dest),
        },
        Order {
            kind: "unit",
            subject: Some(101),
            verb: Some("RANGE_ATTACK".into()),
            pos: Some((8, 4)),
        },
    ];
    assert_eq!(
        defer_same_frame_stacked_ranged_attacks(&mut ranged_orders, &mirror),
        1
    );
    assert_eq!(ranged_orders.len(), 1);

    // If the shooter itself steps off first, keep its queued RANGE_ATTACK.
    let mut step_then_shoot = vec![
        Order {
            kind: "unit",
            subject: Some(101),
            verb: Some("MOVE_TO".into()),
            pos: Some(mid_step),
        },
        Order {
            kind: "unit",
            subject: Some(101),
            verb: Some("RANGE_ATTACK".into()),
            pos: Some((8, 4)),
        },
    ];
    assert_eq!(
        defer_same_frame_stacked_ranged_attacks(&mut step_then_shoot, &mirror),
        0
    );
    assert_eq!(step_then_shoot.len(), 2);

    // Two same-layer military units (Warrior 102 + Horseman 103) landing on `shared_dest`:
    // Horseman trims back to its free intermediate step `mid_step`, while civilian Settler 104
    // (different layer) is allowed to share `shared_dest`.
    let mut walk_steps = std::collections::BTreeMap::new();
    walk_steps.insert(103i64, vec![mid_step, shared_dest]);
    let mut move_orders = vec![
        Order {
            kind: "unit",
            subject: Some(102),
            verb: Some("MOVE_TO".into()),
            pos: Some(shared_dest),
        },
        Order {
            kind: "unit",
            subject: Some(103),
            verb: Some("MOVE_TO".into()),
            pos: Some(shared_dest),
        },
        Order {
            kind: "unit",
            subject: Some(104),
            verb: Some("MOVE_TO".into()),
            pos: Some(shared_dest),
        },
    ];
    assert_eq!(
        resolve_same_frame_move_collisions(&mut move_orders, &walk_steps, &mirror, &state),
        1
    );
    assert_eq!(move_orders.len(), 3);
    assert_eq!(move_orders[0].pos, Some(shared_dest));
    assert_eq!(move_orders[1].pos, Some(mid_step));
    assert_eq!(move_orders[2].pos, Some(shared_dest));
}

#[test]
fn default_bridge_drops_post_move_fortify_same_and_cross_frame_while_keeping_stationary() {
    // Even with `fortify-waits-a-turn` OFF (default live bridge), post-move
    // FORTIFY cannot stick in Civ VI (`not_fortified` 96.8% across 30 live
    // control runs), while stationary FORTIFY on frame 0 and frame > 0 stays.
    let ai = civvis::ai::AdvancedAi::new();
    assert!(!ai.fortify_waits_a_turn_enabled());
    let mut refusals = HostMoveRefusals::default();

    let mut state0 = frame(14);
    state0.frame = 0;
    state0.seat.moves_at_turn_start = true;
    let mut u_moved = unit(10, "UNIT_WARRIOR", 5, 5);
    u_moved.moves = 2.0;
    u_moved.max_moves = Some(2.0);
    let mut u_cross = unit(11, "UNIT_SLINGER", 6, 5);
    u_cross.moves = 2.0;
    u_cross.max_moves = Some(2.0);
    let mut u_still = unit(12, "UNIT_WARRIOR", 7, 5);
    u_still.moves = 2.0;
    u_still.max_moves = Some(2.0);
    state0.units = vec![u_moved, u_cross, u_still];

    let mut f0_orders = vec![
        Order {
            kind: "unit",
            subject: Some(10),
            verb: Some("MOVE_TO".into()),
            pos: Some((5, 6)),
        },
        Order {
            kind: "unit",
            subject: Some(10),
            verb: Some("FORTIFY".into()),
            pos: None,
        },
        Order {
            kind: "unit",
            subject: Some(11),
            verb: Some("MOVE_TO".into()),
            pos: Some((6, 6)),
        },
        Order {
            kind: "unit",
            subject: Some(12),
            verb: Some("FORTIFY".into()),
            pos: None,
        },
    ];
    refusals.record(&f0_orders, &state0, &Default::default());
    let mut notes0 = Vec::new();
    repeated_orders::drop_repeated_orders(&ai, &state0, &mut refusals, &mut f0_orders, &mut notes0);
    let f0_fortifies: Vec<i64> = f0_orders
        .iter()
        .filter(|o| o.verb.as_deref() == Some("FORTIFY"))
        .filter_map(|o| o.subject)
        .collect();
    assert_eq!(
        f0_fortifies,
        vec![12],
        "only stationary unit 12 keeps FORTIFY on f0"
    );

    // Frame 1: u_cross (11) moved on f0 and still reads stale full 2/2 moves;
    // u_short (13) spent moves on host before replan; u_still_f1 (14) is stationary.
    let mut state1 = frame(14);
    state1.frame = 1;
    let mut u11 = unit(11, "UNIT_SLINGER", 6, 6);
    u11.moves = 2.0;
    u11.max_moves = Some(2.0);
    u11.activity = Some("operation".into());
    let mut u13 = unit(13, "UNIT_ARCHER", 8, 5);
    u13.moves = 1.0;
    u13.max_moves = Some(2.0);
    let mut u14 = unit(14, "UNIT_WARRIOR", 9, 5);
    u14.moves = 2.0;
    u14.max_moves = Some(2.0);
    state1.units = vec![u11, u13, u14];

    let mut f1_orders = vec![
        Order {
            kind: "unit",
            subject: Some(11),
            verb: Some("FORTIFY".into()),
            pos: None,
        },
        Order {
            kind: "unit",
            subject: Some(13),
            verb: Some("FORTIFY".into()),
            pos: None,
        },
        Order {
            kind: "unit",
            subject: Some(14),
            verb: Some("FORTIFY".into()),
            pos: None,
        },
    ];
    let mut notes1 = Vec::new();
    repeated_orders::drop_repeated_orders(&ai, &state1, &mut refusals, &mut f1_orders, &mut notes1);
    let f1_fortifies: Vec<i64> = f1_orders
        .iter()
        .filter(|o| o.verb.as_deref() == Some("FORTIFY"))
        .filter_map(|o| o.subject)
        .collect();
    assert_eq!(
        f1_fortifies,
        vec![14],
        "cross-frame moved (11) and short-move replan (13) drop; stationary (14) keeps"
    );
}

#[test]
fn ranged_attack_is_gated_for_unfortified_mid_walk_operation_on_replan_frames() {
    // Reproduces solo-20261224T062024Z t=12 f=1 (Slinger walking 2 hexes shows
    // stale moves=1, activity="operation", fortified=false) and
    // parity-wcbase-20261225T161006Z t=83 f=2 (Field Cannon activity="operation"),
    // while keeping fortified Archers waking on frame > 0 (solo-20261224T083032Z
    // t=37 f=1) and frame 0 units intact.
    let snapshot = grass_snapshot(12, 12, 12);
    let mut s_unfort = unit(196608, "UNIT_SLINGER", 5, 5);
    s_unfort.moves = 1.0;
    s_unfort.max_moves = Some(2.0);
    s_unfort.activity = Some("operation".into());
    s_unfort.fortified = false;
    s_unfort.fortify_turns = 0;

    let mut s_fort = unit(458756, "UNIT_ARCHER", 6, 5);
    s_fort.moves = 2.0;
    s_fort.max_moves = Some(2.0);
    s_fort.activity = Some("operation".into());
    s_fort.fortified = true;
    s_fort.fortify_turns = 1;

    let mut s_awake = unit(500001, "UNIT_ARCHER", 7, 5);
    s_awake.moves = 1.0;
    s_awake.max_moves = Some(2.0);
    s_awake.activity = Some("awake".into());

    let mut state1 = frame(12);
    state1.frame = 1;
    state1.units = vec![s_unfort, s_fort, s_awake];
    let mirror1 = civvis::mirror::LiveMirror::new(&snapshot, &state1, 2, 1, 250, 0);
    let target = civvis::hex::offset_to_axial(5, 6);

    assert!(
        translate(
            &civvis::game::Action::Ranged {
                unit: mirror1.uid_of[&196608],
                target,
            },
            &mirror1,
            &state1,
        )
        .is_none(),
        "unfortified unit mid-operation on frame > 0 must wait for its walk to settle"
    );
    assert!(
        translate(
            &civvis::game::Action::Ranged {
                unit: mirror1.uid_of[&458756],
                target,
            },
            &mirror1,
            &state1,
        )
        .is_some(),
        "fortified unit with activity=='operation' on frame > 0 must still fire"
    );
    assert!(
        translate(
            &civvis::game::Action::Ranged {
                unit: mirror1.uid_of[&500001],
                target,
            },
            &mirror1,
            &state1,
        )
        .is_some(),
        "awake unit on frame > 0 must still fire"
    );

    // On frame 0, activity=="operation" (e.g. carried-over path) still translates.
    let mut state0 = state1.clone();
    state0.frame = 0;
    let mirror0 = civvis::mirror::LiveMirror::new(&snapshot, &state0, 2, 1, 250, 0);
    assert!(
        translate(
            &civvis::game::Action::Ranged {
                unit: mirror0.uid_of[&196608],
                target,
            },
            &mirror0,
            &state0,
        )
        .is_some(),
        "frame 0 RANGE_ATTACK must not be gated by busy_walk"
    );
}
