use super::*;
use civvis::mirror::{Plot, Snapshot, StateCity, StateDistrict, TilesChunk};

fn builder_repair_order() -> IssuedOrder {
    IssuedOrder {
        kind: "unit".into(),
        subject: Some(7995414),
        verb: Some("REPAIR".into()),
        pos: None,
    }
}

fn repair_plot(improvement: &str, visible: bool, pillaged: bool) -> Snapshot {
    repair_plot_on_turn(145, improvement, visible, pillaged)
}

fn repair_plot_on_turn(turn: u32, improvement: &str, visible: bool, pillaged: bool) -> Snapshot {
    Snapshot::from_chunks(&[TilesChunk {
        turn,
        width: 44,
        height: 32,
        chunk: 1,
        plots: vec![serde_json::from_value::<Plot>(serde_json::json!({
            "x": 14, "y": 9, "t": "TERRAIN_PLAINS", "im": improvement,
            "vis": visible, "p": pillaged,
        }))
        .unwrap()],
    }])
}

fn repair_attempt(tiles: &Snapshot, evidence: &[serde_json::Value]) -> Verdict {
    let (_, mut before) = tests::local_barbarian_defense_board();
    before.turn = 144;
    before.frame = 1;
    before.units[0].id = 7995414;
    before.units[0].kind = "UNIT_BUILDER".into();
    before.units[0].x = 15;
    before.units[0].y = 9;
    let mut after = before.clone();
    after.turn += 1;
    after.frame = 0;
    // A missing unit must not supply any evidence. A successful landfall
    // repair before a Builder was captured is still a repair.
    after.units.clear();
    verify_order(
        &builder_repair_order(),
        144,
        &before,
        &after,
        tiles,
        evidence,
    )
}

#[test]
fn builder_repair_refusal_belongs_to_its_actual_frame() {
    let tiles = repair_plot("IMPROVEMENT_MINE", true, true);
    // Host data for the repeated refusal on the flooded Niter mine in Shaka's
    // Deity duel, civvis-t9-20261202T235536Z, t144/f1 in Ulundi.
    let refusal = serde_json::json!({
        "kind":"order_refused", "turn":144, "frame":1, "unit":7995414,
        "verb":"REPAIR", "why":"cannot_REPAIR", "at":[14,9], "moves":2
    });
    assert_eq!(repair_attempt(&tiles, &[]), Verdict::Unverifiable);
    assert_eq!(
        repair_attempt(&tiles, std::slice::from_ref(&refusal)),
        Verdict::Failed("cannot_REPAIR".into())
    );
    for (field, wrong) in [("frame", 0), ("unit", 7995415), ("turn", 145)] {
        let mut unrelated = refusal.clone();
        unrelated[field] = serde_json::json!(wrong);
        assert_eq!(repair_attempt(&tiles, &[unrelated]), Verdict::Unverifiable);
    }
}

#[test]
fn builder_repair_requires_the_submitted_improvement_to_clear() {
    let submitted = serde_json::json!({
        "kind":"repair_result", "turn":144, "frame":1, "unit":7995414,
        "x":14, "y":9, "improvement":"IMPROVEMENT_MINE", "pillaged_before":true,
        "submitted":true, "repaired":false, "why":"REPAIR"
    });
    let with_board = |improvement, visible, pillaged| {
        repair_attempt(
            &repair_plot(improvement, visible, pillaged),
            std::slice::from_ref(&submitted),
        )
    };
    assert_eq!(
        with_board("IMPROVEMENT_MINE", true, false),
        Verdict::Verified
    );
    assert_eq!(
        with_board("IMPROVEMENT_MINE", false, false),
        Verdict::Unverifiable
    );
    assert_eq!(
        with_board("IMPROVEMENT_FARM", true, false),
        Verdict::Unverifiable
    );
    let stale = repair_plot_on_turn(144, "IMPROVEMENT_MINE", true, false);
    assert_eq!(
        repair_attempt(&stale, std::slice::from_ref(&submitted)),
        Verdict::Unverifiable
    );
    assert_eq!(
        with_board("IMPROVEMENT_MINE", true, true),
        Verdict::Failed("not_repaired".into())
    );

    // If Civ VI clears the damage during the request, subsequent pillage
    // does not undo that witness. An unpillaged starting tile proves nothing.
    let mut immediate = submitted;
    immediate["repaired"] = serde_json::json!(true);
    let pillaged = repair_plot("IMPROVEMENT_MINE", true, true);
    assert_eq!(
        repair_attempt(&pillaged, std::slice::from_ref(&immediate)),
        Verdict::Verified
    );
    immediate["pillaged_before"] = serde_json::json!(false);
    assert_eq!(
        repair_attempt(&pillaged, &[immediate]),
        Verdict::Unverifiable
    );
}

#[test]
fn a_replay_asking_for_another_farm_cannot_inherit_the_native_repair() {
    // T11 002226Z, turn 144. The replay chose (22,32) for the same
    // Builder whose original operation targeted (21,32).
    let tiles = Snapshot::default();
    let check = |x, submitted| {
        let receipt = serde_json::json!({
            "kind":"repair_result", "turn":144, "frame":0, "unit":4915221,
            "x":21, "y":32, "improvement":"IMPROVEMENT_FARM", "pillaged_before":true,
            "submitted":submitted, "repaired":submitted, "why":"cannot_REPAIR"
        });
        verify_builder_repair(144, 0, 4915221, Some((x, 32)), &tiles, &[receipt])
    };
    assert_eq!(check(21, true), Verdict::Verified);
    assert_eq!(check(21, false), Verdict::Failed("cannot_REPAIR".into()));
    assert_eq!(check(22, true), Verdict::Unverifiable);
    assert_eq!(check(22, false), Verdict::Unverifiable);
    // A site-bound probe also needs a location on the receipt itself.
    let missing_site = serde_json::json!({
        "kind":"repair_result", "turn":144, "frame":0, "unit":4915221,
        "submitted":false, "why":"cannot_REPAIR"
    });
    assert_eq!(
        verify_builder_repair(144, 0, 4915221, Some((21, 32)), &tiles, &[missing_site]),
        Verdict::Unverifiable
    );
}

#[test]
fn a_later_plot_delta_can_verify_only_one_submitted_repair() {
    let path =
        std::env::temp_dir().join(format!("civvis-repair-delta-{}.jsonl", std::process::id()));
    let result = serde_json::json!({
        "kind":"repair_result", "turn":144, "frame":1, "unit":7995414,
        "x":14, "y":9, "improvement":"IMPROVEMENT_MINE", "pillaged_before":true,
        "submitted":true, "repaired":false
    });
    let later = serde_json::json!({
        "kind":"repair_result", "turn":144, "frame":2, "unit":7995414,
        "x":14, "y":9, "improvement":"IMPROVEMENT_MINE", "pillaged_before":false,
        "submitted":false, "why":"cannot_REPAIR"
    });
    let read = |frame: serde_json::Value, pillaged: bool, visible: bool, improvement: &str| {
        let chunk = serde_json::json!({
            "kind":"tiles", "turn":144, "frame":frame, "width":44, "height":32,
            "delta":true, "chunk":1, "plots":[{"x":14,"y":9,"t":"TERRAIN_PLAINS",
            "im":improvement,"vis":visible,"p":pillaged}]
        });
        let state = serde_json::json!({"kind":"state","turn":145,"frame":0});
        std::fs::write(&path, format!("{result}\n{later}\n{chunk}\n{state}\n")).unwrap();
        let tiles = civvis::mirror::snapshot_from_events(&path).unwrap();
        assert_eq!(tiles.turn, 0, "the delta must not advance the sweep");
        tiles
    };
    let verdict = |tiles: &Snapshot| repair_attempt(tiles, std::slice::from_ref(&result));
    let mine = "IMPROVEMENT_MINE";
    let mut tiles = read(3.into(), false, true, mine);
    assert_eq!(verdict(&tiles), Verdict::Verified);
    let check = |site| {
        verify_builder_repair(
            144,
            1,
            7995414,
            Some(site),
            &tiles,
            std::slice::from_ref(&result),
        )
    };
    assert_eq!(check((14, 9)), Verdict::Verified);
    assert_eq!(check((14, 8)), Verdict::Unverifiable);
    let mut receipts = vec![result.clone(), later.clone()];
    assert_eq!(repair_attempt(&tiles, &receipts), Verdict::Verified);
    receipts[1]["submitted"] = true.into();
    receipts[1]["pillaged_before"] = true.into();
    assert_eq!(repair_attempt(&tiles, &receipts), Verdict::Unverifiable);
    receipts[1]["unit"] = 7995415.into();
    assert_eq!(repair_attempt(&tiles, &receipts), Verdict::Unverifiable);
    receipts[1]["x"] = 15.into();
    assert_eq!(repair_attempt(&tiles, &receipts), Verdict::Verified);
    for frame in [0.into(), 1.into(), "unknown".into()] {
        assert_eq!(
            verdict(&read(frame, false, true, mine)),
            Verdict::Unverifiable
        );
    }
    assert_eq!(
        verdict(&read(2.into(), true, true, mine)),
        Verdict::Unverifiable
    );
    assert_eq!(
        verdict(&read(2.into(), false, false, mine)),
        Verdict::Unverifiable
    );
    assert_eq!(
        verdict(&read(2.into(), false, true, "IMPROVEMENT_FARM")),
        Verdict::Unverifiable
    );
    tiles.set_improvement((14, 9), "IMPROVEMENT_FARM");
    tiles.set_improvement((14, 9), mine);
    assert_eq!(verdict(&tiles), Verdict::Unverifiable);
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_refused_builder_tile_does_not_put_other_repairs_on_cooldown() {
    let order = builder_repair_order();
    let next_repair = Order {
        kind: "unit",
        subject: order.subject,
        verb: order.verb.clone(),
        pos: None,
    };
    let mut memory = HostOrderRefusals::default();
    let refused = OrderCheck {
        order,
        verdict: Verdict::Failed("cannot_REPAIR".into()),
    };
    for turn in 144..=147 {
        memory.observe(std::slice::from_ref(&refused), turn);
    }
    assert_eq!(memory.withheld(&next_repair, 148), None);
}

#[test]
fn the_live_ledger_only_loads_extra_receipts_when_needed() {
    let tmp = std::env::temp_dir().join(format!(
        "civvis-repair-receipt-{}.jsonl",
        std::process::id()
    ));
    let event = serde_json::json!({
        "kind":"repair_result", "turn":144, "frame":1, "unit":7995414,
        "x":14, "y":9, "improvement":"IMPROVEMENT_MINE", "pillaged_before":true,
        "submitted":true, "repaired":true, "why":"REPAIR"
    });
    let levy = serde_json::json!({"kind":"levy","turn":144,"frame":1,"target":2,"source":"civvis"});
    let cap = serde_json::json!({"kind":"move_capped","turn":144,"unit":8});
    let guard = serde_json::json!({"kind":"escort_cap_synced","turn":144,"guard":4,"settler":8});
    std::fs::write(&tmp, format!("{event}\n{levy}\n{cap}\n{guard}\n")).unwrap();
    let read = |needs| ledger_evidence_and_states(&tmp, &[144, 145], needs).0;
    let idle = read(ReceiptNeeds::default());
    let active = read(ReceiptNeeds {
        repairs: true,
        ..Default::default()
    });
    let leases = read(ReceiptNeeds {
        levies: true,
        ..Default::default()
    });
    let route = read(ReceiptNeeds {
        detours: true,
        ..Default::default()
    });
    assert_eq!(route, vec![cap, guard]);
    std::fs::remove_file(&tmp).unwrap();
    assert!(idle.is_empty());
    assert_eq!(active, vec![event]);
    assert_eq!(leases, vec![levy]);
    assert_eq!(
        repair_attempt(&repair_plot("IMPROVEMENT_MINE", true, true), &active),
        Verdict::Verified
    );
}

fn check(city: StateCity, before: StateCity, kind: &str, verb: &str) -> Verdict {
    let (tiles, mut initial) = tests::local_barbarian_defense_board();
    initial.turn = 160;
    initial.units.clear();
    initial.cities = vec![before];
    let mut after = initial.clone();
    after.turn += 1;
    let subject = city.id;
    after.cities = vec![city];
    verify_order(
        &IssuedOrder {
            kind: kind.into(),
            subject: Some(subject),
            verb: Some(verb.into()),
            pos: None,
        },
        initial.turn,
        &initial,
        &after,
        &tiles,
        &[],
    )
}

fn pillaged_city() -> StateCity {
    StateCity {
        id: 7,
        name: "Repair fixture".into(),
        x: 4,
        y: 4,
        producing: Some("UNIT_WARRIOR".into()),
        buildings: vec!["BUILDING_WORKSHOP".into()],
        pillaged_buildings: Some(vec!["BUILDING_WORKSHOP".into()]),
        districts: vec![serde_json::from_value::<StateDistrict>(serde_json::json!({
            "type": "DISTRICT_INDUSTRIAL_ZONE",
            "x": 4, "y": 5, "complete": true, "pillaged": true
        }))
        .unwrap()],
        ..StateCity::default()
    }
}

#[test]
fn native_pillaged_predecessors_do_not_verify_a_repair() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tools/fixtures/native_repair_postconditions.json"
    ))
    .unwrap();
    for case in fixture["cases"].as_array().unwrap() {
        let before: StateCity = serde_json::from_value(case["before"].clone()).unwrap();
        let after: StateCity = serde_json::from_value(case["after"].clone()).unwrap();
        let result = check(after, before, "produce", case["verb"].as_str().unwrap());
        if case["expected_postcondition"] == "verified" {
            assert_eq!(result, Verdict::Verified, "native repaired control: {case}");
        } else {
            assert!(
                matches!(result, Verdict::Failed(_)),
                "still pillaged with another item queued: {} t{} {}",
                case["run"],
                case["turn"],
                case["verb"]
            );
        }
    }
}

#[test]
fn a_still_pillaged_building_with_another_queue_is_not_verified() {
    let city = pillaged_city();
    assert!(matches!(
        check(city.clone(), city, "produce", "BUILDING_WORKSHOP"),
        Verdict::Failed(_)
    ));
}

#[test]
fn a_queued_district_repair_is_verified_before_it_finishes() {
    let before = pillaged_city();
    let mut after = before.clone();
    after.producing = Some("DISTRICT_INDUSTRIAL_ZONE".into());
    assert_eq!(
        check(after, before, "produce", "DISTRICT_INDUSTRIAL_ZONE"),
        Verdict::Verified
    );
}

#[test]
fn a_queued_building_repair_is_verified_before_it_finishes() {
    let before = pillaged_city();
    let mut after = before.clone();
    after.producing = Some("BUILDING_WORKSHOP".into());
    assert_eq!(
        check(after, before, "produce", "BUILDING_WORKSHOP"),
        Verdict::Verified
    );
}

#[test]
fn an_observed_repaired_building_is_verified_after_its_queue_clears() {
    let before = pillaged_city();
    let mut after = before.clone();
    after.pillaged_buildings = Some(vec![]);
    assert_eq!(
        check(after, before, "produce", "BUILDING_WORKSHOP"),
        Verdict::Verified
    );
}

#[test]
fn an_intact_new_district_foundation_still_proves_placement() {
    let mut before = pillaged_city();
    before.districts.clear();
    let mut after = before.clone();
    after.districts.push(
        serde_json::from_value::<StateDistrict>(serde_json::json!({
            "type": "DISTRICT_CAMPUS", "x": 4, "y": 5,
            "complete": false, "pillaged": false
        }))
        .unwrap(),
    );
    assert_eq!(
        check(after, before, "produce", "DISTRICT_CAMPUS"),
        Verdict::Verified
    );
}

#[test]
fn a_pillaged_existing_building_does_not_prove_a_purchase() {
    let city = pillaged_city();
    assert!(matches!(
        check(city.clone(), city, "purchase", "BUILDING_WORKSHOP"),
        Verdict::Failed(_)
    ));
}

#[test]
fn missing_status_cannot_prove_a_known_building_repair_completed() {
    let before = pillaged_city();
    let mut after = before.clone();
    after.pillaged_buildings = None;
    assert_eq!(
        check(after, before, "produce", "BUILDING_WORKSHOP"),
        Verdict::Unverifiable
    );
}

#[test]
fn missing_status_cannot_prove_a_known_pillaged_building_was_purchased() {
    let before = pillaged_city();
    let mut after = before.clone();
    after.pillaged_buildings = None;
    assert_eq!(
        check(after, before, "purchase", "BUILDING_WORKSHOP"),
        Verdict::Unverifiable
    );
}

#[test]
fn ordinary_new_buildings_keep_legacy_presence_evidence_without_pillage_status() {
    let mut before = pillaged_city();
    before.buildings.clear();
    before.pillaged_buildings = None;
    let mut after = before.clone();
    after.buildings.push("BUILDING_WORKSHOP".into());
    assert_eq!(
        check(after, before, "produce", "BUILDING_WORKSHOP"),
        Verdict::Verified
    );
}
