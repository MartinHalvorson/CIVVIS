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
