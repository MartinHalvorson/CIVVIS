//! Headless deterministic replay and live-mirror sync -> `tools/civ6_differential.py`
//! integration tests.
//!
//! Proves the live Rust engine, `LiveMirror::sync`, and the Python differential
//! comparator stay locked on one transition contract:
//! 1. Two independent headless runs from the same seed emit byte-equivalent
//!    canonical multi-turn transition traces (`state`, `orders`, `turn`) across
//!    different transport envelopes and reversed set-field orderings.
//! 2. Injecting a real rule perturbation into a candidate run (France gaining
//!    Castles and thus `+1` Spy capacity via `unique_leader_add_spy_capacity`,
//!    or toggling Portugal's `porta_do_cerco_extra_sight`) is caught by
//!    `tools/civ6_differential.py` with exit code 1 at the exact turn, phase,
//!    and RFC 6901 JSON pointer.
//! 3. Feeding a sanitized multi-turn Civ VI bridge `events.jsonl` stream
//!    (`tests/fixtures/differential/live_mirror_events.jsonl`, turns 1–5)
//!    through `LiveMirror::new` + `LiveMirror::sync` matches the checked-in
//!    golden mirror trace (`live_mirror_golden.jsonl`) across all 15 frames,
//!    preserves host-to-mirror parity, and localizes deliberate mirror-sync
//!    drift faults (`/gold`, `/units/0/x`, `/cities/0/pop`) to their exact
//!    turn, phase, and RFC 6901 JSON pointer.

use civvis::game::{Action, Game};
use civvis::mirror::{snapshot_from_events_at, state_from_events, LiveMirror, Snapshot};
use civvis::name;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy)]
enum Fault {
    None,
    FranceCastlesAtTurn3,
    PortugalSightAtTurn2,
}

fn snapshot_state(game: &Game, pid: usize, reverse_sets: bool) -> Value {
    let player = &game.players[pid];
    let mut techs: Vec<&str> = player.techs.iter().map(|n| n.as_str()).collect();
    let mut civics: Vec<&str> = player.civics.iter().map(|n| n.as_str()).collect();
    let mut policies: Vec<&str> = player.policies.iter().map(|n| n.as_str()).collect();
    if reverse_sets {
        techs.reverse();
        civics.reverse();
        policies.reverse();
    }

    let mut city_ids: Vec<u32> = game
        .cities
        .values()
        .filter(|city| city.owner == pid)
        .map(|city| city.id)
        .collect();
    city_ids.sort_unstable();
    let cities: Vec<Value> = city_ids
        .into_iter()
        .map(|cid| {
            let city = &game.cities[&cid];
            let yields = game.city_yields(cid);
            json!({
                "id": cid,
                "pop": city.pop,
                "food_stored": (city.food * 100.0).round() as i64,
                "yields": {
                    "food": (yields.food * 100.0).round() as i64,
                    "production": (yields.production * 100.0).round() as i64,
                    "gold": (yields.gold * 100.0).round() as i64,
                    "science": (yields.science * 100.0).round() as i64,
                    "culture": (yields.culture * 100.0).round() as i64,
                    "faith": (yields.faith * 100.0).round() as i64,
                },
            })
        })
        .collect();

    let mut unit_ids = game.player_unit_ids(pid);
    unit_ids.sort_unstable();
    let units: Vec<Value> = unit_ids
        .into_iter()
        .map(|uid| {
            let unit = &game.units[&uid];
            json!({
                "id": uid,
                "kind": unit.kind.as_str(),
                "x": unit.pos.0,
                "y": unit.pos.1,
                "hp": unit.hp,
                "embarked": game.is_embarked(unit),
                "sight": game.unit_sight(uid),
            })
        })
        .collect();

    let wars: Vec<usize> = (0..game.players.len())
        .filter(|&other| other != pid && game.is_at_war(pid, other))
        .collect();

    json!({
        "civ": player.civ,
        "score": game.score(pid),
        "gold": (player.gold * 100.0).round() as i64,
        "faith": (player.faith * 100.0).round() as i64,
        "spy_capacity": game.spy_capacity(pid),
        "governor_titles": game.governor_titles(pid),
        "techs": techs,
        "civics": civics,
        "policies": policies,
        "founded_religions": Vec::<String>::new(),
        "religion_beliefs": Vec::<String>::new(),
        "taken_religion_beliefs": Vec::<String>::new(),
        "cities": cities,
        "units": units,
        "diplomacy": {
            "wars": wars,
        },
    })
}

fn record_headless_trace(run_tag: &str, reverse_sets: bool, fault: Fault) -> String {
    let mut game = Game::new_full(2, 26, 16, 42_026, 100, 0, false);
    game.players[0].civ = "France".to_string();
    game.players[1].civ = "Phoenicia".to_string();

    let mut lines = Vec::new();
    let mut revision = if reverse_sets { 1000u64 } else { 1u64 };

    for step in 0..6u32 {
        let turn = game.turn;
        if step == 2 && matches!(fault, Fault::PortugalSightAtTurn2) {
            game.players[0].civ = "Portugal".to_string();
        }
        if step == 3 && matches!(fault, Fault::FranceCastlesAtTurn3) {
            game.players[0].techs.insert(name!("castles"));
        }

        lines.push(
            json!({
                "kind": "state",
                "event": "state",
                "turn": turn,
                "phase": "setup",
                "run": run_tag,
                "ctx": if reverse_sets { "candidate" } else { "oracle" },
                "revision": revision,
                "timestamp": format!("2026-12-24T00:00:{step:02}Z"),
                "state": snapshot_state(&game, 0, reverse_sets),
            })
            .to_string(),
        );
        revision += 1;

        let mut applied_orders = Vec::new();
        for pid in 0..2 {
            // Deterministically found each player's capital on turn 0 if legal.
            let found = game
                .legal_actions(pid)
                .into_iter()
                .find(|action| matches!(action, Action::FoundCity { .. }));
            if let Some(action) = found {
                if game.apply(pid, &action).is_ok() && pid == 0 {
                    applied_orders.push(json!({"action": "found_city"}));
                }
            }
            // Pick a deterministic tech/civic when none is active.
            if game.players[pid].research.is_none() {
                let research = game
                    .legal_actions(pid)
                    .into_iter()
                    .find(|action| matches!(action, Action::Research { .. }));
                if let Some(action) = research {
                    if game.apply(pid, &action).is_ok() && pid == 0 {
                        applied_orders.push(json!({"action": "research"}));
                    }
                }
            }
            if game.players[pid].civic.is_none() {
                let civic = game
                    .legal_actions(pid)
                    .into_iter()
                    .find(|action| matches!(action, Action::Civic { .. }));
                if let Some(action) = civic {
                    if game.apply(pid, &action).is_ok() && pid == 0 {
                        applied_orders.push(json!({"action": "civic"}));
                    }
                }
            }
            game.apply(pid, &Action::EndTurn)
                .expect("EndTurn must be legal for active seat");
        }

        lines.push(
            json!({
                "kind": "orders",
                "event": "orders",
                "turn": turn,
                "phase": "orders",
                "run": run_tag,
                "ctx": if reverse_sets { "candidate" } else { "oracle" },
                "revision": revision,
                "timestamp": format!("2026-12-24T00:01:{step:02}Z"),
                "source": "civvis",
                "orders": applied_orders,
                "applied": applied_orders.len(),
            })
            .to_string(),
        );
        revision += 1;

        lines.push(
            json!({
                "kind": "turn",
                "event": "turn",
                "turn": turn,
                "phase": "end",
                "run": run_tag,
                "ctx": if reverse_sets { "candidate" } else { "oracle" },
                "revision": revision,
                "timestamp": format!("2026-12-24T00:02:{step:02}Z"),
                "score": game.score(0),
                "next_turn": game.turn,
            })
            .to_string(),
        );
        revision += 1;
    }

    lines.join("\n") + "\n"
}

fn run_differential_cli(
    oracle_trace: &str,
    candidate_trace: &str,
    tag: &str,
    extra_args: &[&str],
) -> (i32, Value) {
    let dir = std::env::temp_dir().join(format!("civvis-diff-replay-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let oracle_path = dir.join("oracle.jsonl");
    let candidate_path = dir.join("candidate.jsonl");
    std::fs::write(&oracle_path, oracle_trace).expect("write oracle trace");
    std::fs::write(&candidate_path, candidate_trace).expect("write candidate trace");

    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tools")
        .join("civ6_differential.py");
    let output = Command::new("python3")
        .arg(&script)
        .arg("--oracle")
        .arg(&oracle_path)
        .arg("--candidate")
        .arg(&candidate_path)
        .arg("--require-contiguous")
        .arg("--json")
        .args(extra_args)
        .output()
        .expect("invoke python3 tools/civ6_differential.py");

    let _ = std::fs::remove_dir_all(&dir);
    let code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let parsed: Value = serde_json::from_str(&stdout).unwrap_or_else(|err| {
        panic!(
            "invalid JSON from civ6_differential.py (rc={code}, stderr={stderr}): {err}\n{stdout}"
        )
    });
    (code, parsed)
}

#[test]
fn headless_deterministic_replay_matches_and_localizes_injected_modifier_drift() {
    let oracle = record_headless_trace("headless-oracle", false, Fault::None);
    let candidate = record_headless_trace("headless-candidate", true, Fault::None);

    let (code, report) = run_differential_cli(&oracle, &candidate, "equal", &[]);
    assert_eq!(
        code, 0,
        "identical deterministic replays must exit 0: {report}"
    );
    assert_eq!(report["equal"], Value::Bool(true));
    assert_eq!(report["matched_records"], json!(18));
    assert!(report["first_divergence"].is_null());

    // Fault 1: France unlocks Castles at step 3 (turn 4) -> score moves first
    // alphabetically, and ignoring /score + /techs pinpoints the imported
    // `unique_leader_add_spy_capacity` jump at /spy_capacity (0 -> 1).
    let france_fault =
        record_headless_trace("headless-france-fault", true, Fault::FranceCastlesAtTurn3);
    let (code, report) = run_differential_cli(&oracle, &france_fault, "france-raw", &[]);
    assert_eq!(code, 1, "injected modifier drift must exit 1: {report}");
    assert_eq!(report["equal"], Value::Bool(false));
    assert_eq!(report["first_divergence"]["frame"]["turn"], json!(4));
    assert_eq!(report["first_divergence"]["frame"]["phase"], json!("setup"));
    assert_eq!(report["first_divergence"]["path"], json!("/score"));

    let (code, report) = run_differential_cli(
        &oracle,
        &france_fault,
        "france-spy",
        &["--ignore", "/score", "--ignore", "/techs"],
    );
    assert_eq!(code, 1, "filtered modifier drift must exit 1: {report}");
    assert_eq!(report["first_divergence"]["frame"]["turn"], json!(4));
    assert_eq!(report["first_divergence"]["path"], json!("/spy_capacity"));
    assert_eq!(report["first_divergence"]["oracle_value"], json!(0));
    assert_eq!(report["first_divergence"]["candidate_value"], json!(1));

    // Fault 2: Switching seat 0 to Portugal at step 2 (turn 3) activates imported
    // `porta_do_cerco_extra_sight`; ignoring /civ pinpoints the +1 unit sight at
    // /units/0/sight (2 -> 3).
    let portugal_fault =
        record_headless_trace("headless-portugal-fault", true, Fault::PortugalSightAtTurn2);
    let (code, report) = run_differential_cli(
        &oracle,
        &portugal_fault,
        "portugal-sight",
        &["--ignore", "/civ"],
    );
    assert_eq!(code, 1, "injected sight drift must exit 1: {report}");
    assert_eq!(report["equal"], Value::Bool(false));
    assert_eq!(report["first_divergence"]["frame"]["turn"], json!(3));
    assert_eq!(report["first_divergence"]["frame"]["phase"], json!("setup"));
    assert_eq!(report["first_divergence"]["path"], json!("/units/0/sight"));
    assert_eq!(report["first_divergence"]["oracle_value"], json!(2));
    assert_eq!(report["first_divergence"]["candidate_value"], json!(3));
}

#[derive(Clone, Copy)]
enum MirrorFault {
    None,
    TreasuryDriftAtTurn3,
    UnitCoordDriftAtTurn4,
    CityPopDriftAtTurn2,
}

fn mirror_state_payload(live: &LiveMirror, snapshot: &Snapshot, reverse_sets: bool) -> Value {
    let game = &live.game;
    let player = &game.players[0];
    let mut techs: Vec<&str> = player.techs.iter().map(|n| n.as_str()).collect();
    let mut civics: Vec<&str> = player.civics.iter().map(|n| n.as_str()).collect();
    let mut policies: Vec<&str> = player.policies.iter().map(|n| n.as_str()).collect();
    if reverse_sets {
        techs.reverse();
        civics.reverse();
        policies.reverse();
    }

    let mut city_ids: Vec<u32> = game.player_city_ids(0);
    city_ids.sort_unstable();
    let cities: Vec<Value> = city_ids
        .into_iter()
        .map(|cid| {
            let city = &game.cities[&cid];
            let (ox, oy) = civvis::hex::axial_to_offset(city.pos.0, city.pos.1);
            let mut buildings: Vec<&str> = city.buildings.iter().map(|b| b.as_str()).collect();
            buildings.sort_unstable();
            let yields = game.city_yields(cid);
            json!({
                "id": cid,
                "pop": city.pop,
                "x": ox,
                "y": oy,
                "buildings": buildings,
                "yields": {
                    "food": (yields.food * 100.0).round() as i64,
                    "production": (yields.production * 100.0).round() as i64,
                    "gold": (yields.gold * 100.0).round() as i64,
                    "science": (yields.science * 100.0).round() as i64,
                    "culture": (yields.culture * 100.0).round() as i64,
                    "faith": (yields.faith * 100.0).round() as i64,
                },
            })
        })
        .collect();

    let mut unit_ids = game.player_unit_ids(0);
    unit_ids.sort_unstable();
    let units: Vec<Value> = unit_ids
        .into_iter()
        .map(|uid| {
            let unit = &game.units[&uid];
            let (ox, oy) = civvis::hex::axial_to_offset(unit.pos.0, unit.pos.1);
            json!({
                "id": uid,
                "host_id": live.civ6_of.get(&uid).copied(),
                "kind": unit.kind.as_str(),
                "x": ox,
                "y": oy,
                "hp": unit.hp,
                "moves_left": (unit.moves_left * 100.0).round() as i64,
                "embarked": game.is_embarked(unit),
                "sight": game.unit_sight(uid),
            })
        })
        .collect();

    let wars: Vec<usize> = (0..game.players.len())
        .filter(|&other| other != 0 && game.is_at_war(0, other))
        .collect();

    json!({
        "civ": player.civ,
        "turn": game.turn,
        "score": game.score(0),
        "gold": (player.gold * 100.0).round() as i64,
        "faith": (player.faith * 100.0).round() as i64,
        "spy_capacity": game.spy_capacity(0),
        "governor_titles": game.governor_titles(0),
        "revealed_plots": snapshot.revealed_count(),
        "unmapped_count": live.unmapped.len(),
        "techs": techs,
        "civics": civics,
        "policies": policies,
        "founded_religions": Vec::<String>::new(),
        "religion_beliefs": Vec::<String>::new(),
        "taken_religion_beliefs": Vec::<String>::new(),
        "cities": cities,
        "units": units,
        "diplomacy": {
            "wars": wars,
        },
    })
}

fn bridge_orders_by_turn(events_path: &Path) -> BTreeMap<u32, Value> {
    let raw = std::fs::read_to_string(events_path).expect("read sanitized bridge events.jsonl");
    let mut by_turn: BTreeMap<u32, Vec<Value>> = BTreeMap::new();
    for line in raw.lines().filter(|line| !line.trim().is_empty()) {
        let rec: Value = serde_json::from_str(line).expect("parse bridge event record");
        if rec.get("kind").and_then(Value::as_str) != Some("orders") {
            continue;
        }
        let Some(turn) = rec.get("turn").and_then(Value::as_u64).map(|t| t as u32) else {
            continue;
        };
        by_turn.entry(turn).or_default().push(json!({
            "frame": rec.get("frame").and_then(Value::as_u64).unwrap_or(0),
            "applied": rec.get("applied").and_then(Value::as_u64).unwrap_or(0),
            "queued": rec.get("queued").and_then(Value::as_u64).unwrap_or(0),
            "seen": rec.get("seen").and_then(Value::as_u64).unwrap_or(0),
            "refused": rec.get("refused").and_then(Value::as_u64).unwrap_or(0),
            "missed": rec.get("missed").and_then(Value::as_u64).unwrap_or(0),
            "by": rec.get("by").cloned().unwrap_or_else(|| json!({})),
        }));
    }
    by_turn
        .into_iter()
        .map(|(turn, frames)| {
            let applied: u64 = frames
                .iter()
                .filter_map(|f| f.get("applied").and_then(Value::as_u64))
                .sum();
            let refused: u64 = frames
                .iter()
                .filter_map(|f| f.get("refused").and_then(Value::as_u64))
                .sum();
            (
                turn,
                json!({
                    "frames": frames,
                    "applied": applied,
                    "refused": refused,
                }),
            )
        })
        .collect()
}

fn record_live_mirror_trace(
    events_path: &Path,
    run_tag: &str,
    reverse_sets: bool,
    fault: MirrorFault,
) -> String {
    let orders_by_turn = bridge_orders_by_turn(events_path);
    let mut lines = Vec::new();
    let mut revision = if reverse_sets { 2000u64 } else { 1u64 };
    let mut mirror: Option<LiveMirror> = None;
    let mut previous_revealed = 0usize;

    for turn in 1..=5u32 {
        let snapshot = snapshot_from_events_at(events_path, Some(turn))
            .unwrap_or_else(|err| panic!("snapshot at turn {turn}: {err}"));
        let state = state_from_events(events_path, Some(turn))
            .unwrap_or_else(|| panic!("state at turn {turn} missing"));
        let players = state.seat.players.max(2);
        let max_turns = if state.seat.max_turns > 0 {
            state.seat.max_turns as u32
        } else {
            250
        };

        let live = match mirror.as_mut() {
            None => {
                mirror = Some(LiveMirror::new(&snapshot, &state, players, 1, max_turns, 0));
                mirror.as_mut().unwrap()
            }
            Some(existing) => {
                existing.sync(&snapshot, &state, 0);
                existing
            }
        };

        // Verify live mirror tracks the bridge host snapshot before any fault injection.
        assert_eq!(live.game.turn, state.turn, "mirror turn parity at t{turn}");
        assert_eq!(
            live.game.players[0].civ, "Rome",
            "mirror civ parity at t{turn}"
        );
        assert_eq!(
            live.game.players[0].gold.round() as i64,
            state.gold,
            "mirror gold parity at t{turn}"
        );
        assert_eq!(
            live.game.player_city_ids(0).len(),
            state.cities.len(),
            "mirror city count parity at t{turn}"
        );
        assert_eq!(
            live.game.player_unit_ids(0).len(),
            state.units.len(),
            "mirror unit count parity at t{turn}"
        );
        assert!(
            snapshot.revealed_count() >= previous_revealed,
            "revealed plot count must not shrink across bridge turns"
        );
        previous_revealed = snapshot.revealed_count();

        if turn == 2 && matches!(fault, MirrorFault::CityPopDriftAtTurn2) {
            let cid = live.game.player_city_ids(0)[0];
            live.game.cities.get_mut(&cid).unwrap().pop += 2;
        }
        if turn == 3 && matches!(fault, MirrorFault::TreasuryDriftAtTurn3) {
            live.game.players[0].gold += 7.0;
        }
        if turn == 4 && matches!(fault, MirrorFault::UnitCoordDriftAtTurn4) {
            let mut unit_ids = live.game.player_unit_ids(0);
            unit_ids.sort_unstable();
            let uid = unit_ids[0];
            live.game.units.get_mut(&uid).unwrap().pos.0 += 1;
        }

        lines.push(
            json!({
                "kind": "state",
                "event": "state",
                "turn": turn,
                "phase": "setup",
                "run": run_tag,
                "ctx": if reverse_sets { "candidate" } else { "oracle" },
                "revision": revision,
                "timestamp": format!("2026-12-24T01:00:{turn:02}Z"),
                "state": mirror_state_payload(live, &snapshot, reverse_sets),
            })
            .to_string(),
        );
        revision += 1;

        let turn_orders = orders_by_turn
            .get(&turn)
            .cloned()
            .unwrap_or_else(|| json!({"frames": [], "applied": 0, "refused": 0}));
        lines.push(
            json!({
                "kind": "orders",
                "event": "orders",
                "turn": turn,
                "phase": "orders",
                "run": run_tag,
                "ctx": if reverse_sets { "candidate" } else { "oracle" },
                "revision": revision,
                "timestamp": format!("2026-12-24T01:01:{turn:02}Z"),
                "source": "civvis_mirror",
                "orders": turn_orders["frames"],
                "applied": turn_orders["applied"],
                "refused": turn_orders["refused"],
            })
            .to_string(),
        );
        revision += 1;

        lines.push(
            json!({
                "kind": "turn",
                "event": "turn",
                "turn": turn,
                "phase": "end",
                "run": run_tag,
                "ctx": if reverse_sets { "candidate" } else { "oracle" },
                "revision": revision,
                "timestamp": format!("2026-12-24T01:02:{turn:02}Z"),
                "score": live.game.score(0),
                "cities": live.game.player_city_ids(0).len(),
                "units": live.game.player_unit_ids(0).len(),
                "turns_synced": live.turns_synced,
                "revealed_plots": snapshot.revealed_count(),
            })
            .to_string(),
        );
        revision += 1;
    }

    lines.join("\n") + "\n"
}

#[test]
fn live_mirror_sync_replay_matches_golden_and_localizes_injected_sync_drift() {
    let fixture_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("differential");
    let events_path = fixture_dir.join("live_mirror_events.jsonl");
    let golden_path = fixture_dir.join("live_mirror_golden.jsonl");

    let live_trace =
        record_live_mirror_trace(&events_path, "live-mirror-replay", true, MirrorFault::None);
    let golden = std::fs::read_to_string(&golden_path)
        .expect("read checked-in tests/fixtures/differential/live_mirror_golden.jsonl");

    // 1. Real multi-turn LiveMirror::new + LiveMirror::sync replay matches the
    //    checked-in golden trace across all 15 frames (turns 1-5).
    let (code, report) = run_differential_cli(&golden, &live_trace, "live-mirror-equal", &[]);
    assert_eq!(
        code, 0,
        "live mirror sync replay must match checked-in golden trace: {report}"
    );
    assert_eq!(report["equal"], Value::Bool(true));
    assert_eq!(report["matched_records"], json!(15));
    assert_eq!(report["oracle_turns"], json!([1, 2, 3, 4, 5]));
    assert!(report["first_divergence"].is_null());

    // 2. Deliberate mirror-sync treasury drift at turn 3 (+7 gold -> +700 hundredths)
    //    is caught at (turn=3, phase="setup", path="/gold").
    let gold_drift = record_live_mirror_trace(
        &events_path,
        "live-mirror-gold-fault",
        true,
        MirrorFault::TreasuryDriftAtTurn3,
    );
    let (code, report) = run_differential_cli(&golden, &gold_drift, "live-mirror-gold-fault", &[]);
    assert_eq!(code, 1, "treasury sync drift must exit 1: {report}");
    assert_eq!(report["equal"], Value::Bool(false));
    assert_eq!(report["first_divergence"]["frame"]["turn"], json!(3));
    assert_eq!(report["first_divergence"]["frame"]["phase"], json!("setup"));
    assert_eq!(report["first_divergence"]["path"], json!("/gold"));
    assert_eq!(report["first_divergence"]["oracle_value"], json!(1000));
    assert_eq!(report["first_divergence"]["candidate_value"], json!(1700));

    // 3. Deliberate mirror-sync unit coordinate drift at turn 4 is caught at
    //    (turn=4, phase="setup", path="/units/0/x").
    let unit_drift = record_live_mirror_trace(
        &events_path,
        "live-mirror-unit-fault",
        true,
        MirrorFault::UnitCoordDriftAtTurn4,
    );
    let (code, report) = run_differential_cli(&golden, &unit_drift, "live-mirror-unit-fault", &[]);
    assert_eq!(code, 1, "unit coordinate sync drift must exit 1: {report}");
    assert_eq!(report["equal"], Value::Bool(false));
    assert_eq!(report["first_divergence"]["frame"]["turn"], json!(4));
    assert_eq!(report["first_divergence"]["frame"]["phase"], json!("setup"));
    assert_eq!(report["first_divergence"]["path"], json!("/units/0/x"));

    // 4. Deliberate mirror-sync city population drift on turn 2 (capital founding)
    //    is caught at (turn=2, phase="setup", path="/cities/0/pop").
    let city_drift = record_live_mirror_trace(
        &events_path,
        "live-mirror-city-fault",
        true,
        MirrorFault::CityPopDriftAtTurn2,
    );
    let (code, report) = run_differential_cli(
        &golden,
        &city_drift,
        "live-mirror-city-fault",
        &["--ignore", "/score", "--ignore", "/cities/0/yields/**"],
    );
    assert_eq!(code, 1, "city pop sync drift must exit 1: {report}");
    assert_eq!(report["equal"], Value::Bool(false));
    assert_eq!(report["first_divergence"]["frame"]["turn"], json!(2));
    assert_eq!(report["first_divergence"]["frame"]["phase"], json!("setup"));
    assert_eq!(report["first_divergence"]["path"], json!("/cities/0/pop"));
    assert_eq!(report["first_divergence"]["oracle_value"], json!(1));
    assert_eq!(report["first_divergence"]["candidate_value"], json!(3));
}

#[derive(Clone, Copy)]
enum MidgameMirrorFault {
    None,
    CombatHpDriftAtTurn95,
    EnvoyCountDriftAtTurn97,
    ReligionFollowersDriftAtTurn96,
}

fn midgame_mirror_state_payload(
    live: &LiveMirror,
    snapshot: &Snapshot,
    reverse_sets: bool,
) -> Value {
    let game = &live.game;
    let player = &game.players[0];
    let mut techs: Vec<&str> = player.techs.iter().map(|n| n.as_str()).collect();
    let mut civics: Vec<&str> = player.civics.iter().map(|n| n.as_str()).collect();
    let mut policies: Vec<&str> = player.policies.iter().map(|n| n.as_str()).collect();
    let mut founded_religions: Vec<String> = game
        .players
        .iter()
        .filter_map(|p| p.religion.clone())
        .collect();
    founded_religions.sort();
    founded_religions.dedup();
    let mut religion_beliefs: Vec<&str> =
        player.religion_beliefs.iter().map(|n| n.as_str()).collect();
    religion_beliefs.sort_unstable();
    let mut taken_religion_beliefs: Vec<&str> = game
        .players
        .iter()
        .flat_map(|p| p.religion_beliefs.iter().map(|n| n.as_str()))
        .collect();
    taken_religion_beliefs.sort_unstable();
    taken_religion_beliefs.dedup();
    if reverse_sets {
        techs.reverse();
        civics.reverse();
        policies.reverse();
        founded_religions.reverse();
        religion_beliefs.reverse();
        taken_religion_beliefs.reverse();
    }

    let mut city_ids: Vec<u32> = game.player_city_ids(0);
    city_ids.sort_unstable();
    let cities: Vec<Value> = city_ids
        .into_iter()
        .map(|cid| {
            let city = &game.cities[&cid];
            let (ox, oy) = civvis::hex::axial_to_offset(city.pos.0, city.pos.1);
            let mut buildings: Vec<&str> = city.buildings.iter().map(|b| b.as_str()).collect();
            buildings.sort_unstable();
            let yields = game.city_yields(cid);
            let mut religion_followers: BTreeMap<String, i32> = BTreeMap::new();
            let mut religion_pressure: BTreeMap<String, i64> = BTreeMap::new();
            if let Some(rows) = game.observed_city_faiths.get(&cid) {
                for row in rows {
                    let key = row.religion.clone().unwrap_or_else(|| "none".to_string());
                    *religion_followers.entry(key.clone()).or_insert(0) += row.followers;
                    *religion_pressure.entry(key).or_insert(0) +=
                        (row.pressure * 100.0).round() as i64;
                }
            }
            let majority_religion = religion_followers
                .iter()
                .filter(|(rel, count)| rel.as_str() != "none" && **count > 0)
                .max_by_key(|(_, count)| **count)
                .map(|(rel, _)| rel.clone());
            json!({
                "id": cid,
                "pop": city.pop,
                "x": ox,
                "y": oy,
                "buildings": buildings,
                "religion": majority_religion,
                "religion_followers": religion_followers,
                "religion_pressure": religion_pressure,
                "yields": {
                    "food": (yields.food * 100.0).round() as i64,
                    "production": (yields.production * 100.0).round() as i64,
                    "gold": (yields.gold * 100.0).round() as i64,
                    "science": (yields.science * 100.0).round() as i64,
                    "culture": (yields.culture * 100.0).round() as i64,
                    "faith": (yields.faith * 100.0).round() as i64,
                },
            })
        })
        .collect();

    let mut unit_ids = game.player_unit_ids(0);
    unit_ids.sort_unstable();
    let units: Vec<Value> = unit_ids
        .into_iter()
        .map(|uid| {
            let unit = &game.units[&uid];
            let (ox, oy) = civvis::hex::axial_to_offset(unit.pos.0, unit.pos.1);
            json!({
                "id": uid,
                "host_id": live.civ6_of.get(&uid).copied(),
                "kind": unit.kind.as_str(),
                "x": ox,
                "y": oy,
                "hp": unit.hp,
                "xp": unit.xp,
                "level": unit.level,
                "moves_left": (unit.moves_left * 100.0).round() as i64,
                "embarked": game.is_embarked(unit),
                "sight": game.unit_sight(uid),
            })
        })
        .collect();

    let wars: Vec<usize> = (0..game.players.len())
        .filter(|&other| other != 0 && game.is_at_war(0, other))
        .collect();
    let mut envoys: BTreeMap<String, i64> = BTreeMap::new();
    let mut suzerain_of: Vec<String> = Vec::new();
    for &(minor, count) in &player.envoys {
        if let Some(cs) = game.players.get(minor) {
            let label = if cs.civ.is_empty() {
                format!("minor_{minor}")
            } else {
                cs.civ.clone()
            };
            envoys.insert(label.clone(), count);
            if game.suzerain_of(minor) == Some(0) {
                suzerain_of.push(label);
            }
        }
    }
    suzerain_of.sort();

    json!({
        "civ": player.civ,
        "turn": game.turn,
        "score": game.score(0),
        "gold": (player.gold * 100.0).round() as i64,
        "faith": (player.faith * 100.0).round() as i64,
        "spy_capacity": game.spy_capacity(0),
        "governor_titles": game.governor_titles(0),
        "revealed_plots": snapshot.revealed_count(),
        "unmapped_count": live.unmapped.len(),
        "techs": techs,
        "civics": civics,
        "policies": policies,
        "founded_religions": founded_religions,
        "religion_beliefs": religion_beliefs,
        "taken_religion_beliefs": taken_religion_beliefs,
        "cities": cities,
        "units": units,
        "diplomacy": {
            "wars": wars,
            "envoys": envoys,
            "suzerain_of": suzerain_of,
        },
    })
}

fn record_midgame_mirror_trace(
    events_path: &Path,
    run_tag: &str,
    reverse_sets: bool,
    fault: MidgameMirrorFault,
) -> String {
    let orders_by_turn = bridge_orders_by_turn(events_path);
    let mut lines = Vec::new();
    let mut revision = if reverse_sets { 3000u64 } else { 1u64 };
    let mut mirror: Option<LiveMirror> = None;
    let mut previous_revealed = 0usize;

    for turn in 94..=97u32 {
        let snapshot = snapshot_from_events_at(events_path, Some(turn))
            .unwrap_or_else(|err| panic!("midgame snapshot at turn {turn}: {err}"));
        let state = state_from_events(events_path, Some(turn))
            .unwrap_or_else(|| panic!("midgame state at turn {turn} missing"));
        let players = state.seat.players.max(2);
        let max_turns = if state.seat.max_turns > 0 {
            state.seat.max_turns as u32
        } else {
            250
        };

        let live = match mirror.as_mut() {
            None => {
                mirror = Some(LiveMirror::new(&snapshot, &state, players, 1, max_turns, 0));
                mirror.as_mut().unwrap()
            }
            Some(existing) => {
                existing.sync(&snapshot, &state, 0);
                existing
            }
        };

        // Host-to-mirror parity checks across combat, diplomacy/envoys, and religion.
        assert_eq!(live.game.turn, state.turn, "midgame turn parity at t{turn}");
        assert_eq!(
            live.game.players[0].gold.round() as i64,
            state.gold,
            "midgame gold parity at t{turn}"
        );
        assert_eq!(
            live.game.player_city_ids(0).len(),
            state.cities.len(),
            "midgame city count parity at t{turn}"
        );
        assert_eq!(
            live.game.player_unit_ids(0).len(),
            state.units.len(),
            "midgame unit count parity at t{turn}"
        );
        assert!(
            live.game
                .player_unit_ids(0)
                .iter()
                .any(|uid| live.game.units[uid].hp < 100),
            "midgame capture must exercise wounded combat units at t{turn}"
        );
        assert!(
            live.game
                .player_unit_ids(0)
                .iter()
                .any(|uid| live.game.units[uid].xp > 0),
            "midgame capture must exercise combat XP units at t{turn}"
        );
        assert!(
            !live.game.players[0].envoys.is_empty(),
            "midgame capture must exercise city-state envoys at t{turn}"
        );
        assert!(
            (1..live.game.players.len()).any(|other| live.game.is_at_war(0, other)),
            "midgame capture must exercise active diplomatic war at t{turn}"
        );
        let first_cid = *live.game.player_city_ids(0).iter().min().unwrap();
        assert!(
            live.game
                .observed_city_faiths
                .get(&first_cid)
                .is_some_and(|rows| rows.iter().any(|r| r.religion.is_some() && r.followers > 0)),
            "midgame capture must exercise religious followers & pressure at t{turn}"
        );
        assert!(snapshot.revealed_count() >= previous_revealed);
        previous_revealed = snapshot.revealed_count();

        if turn == 95 && matches!(fault, MidgameMirrorFault::CombatHpDriftAtTurn95) {
            let mut unit_ids = live.game.player_unit_ids(0);
            unit_ids.sort_unstable();
            let uid = unit_ids[0];
            live.game.units.get_mut(&uid).unwrap().hp = 17;
        }
        if turn == 96 && matches!(fault, MidgameMirrorFault::ReligionFollowersDriftAtTurn96) {
            if let Some(rows) =
                std::sync::Arc::make_mut(&mut live.game.observed_city_faiths).get_mut(&first_cid)
            {
                if let Some(row) = rows.iter_mut().find(|r| r.religion.is_some()) {
                    row.followers += 3;
                }
            }
        }
        if turn == 97 && matches!(fault, MidgameMirrorFault::EnvoyCountDriftAtTurn97) {
            if let Some((_, count)) = live.game.players[0].envoys.first_mut() {
                *count += 4;
            }
        }

        lines.push(
            json!({
                "kind": "state",
                "event": "state",
                "turn": turn,
                "phase": "setup",
                "run": run_tag,
                "ctx": if reverse_sets { "candidate" } else { "oracle" },
                "revision": revision,
                "timestamp": format!("2026-12-26T01:00:{turn:02}Z"),
                "state": midgame_mirror_state_payload(live, &snapshot, reverse_sets),
            })
            .to_string(),
        );
        revision += 1;

        let turn_orders = orders_by_turn
            .get(&turn)
            .cloned()
            .unwrap_or_else(|| json!({"frames": [], "applied": 0, "refused": 0}));
        lines.push(
            json!({
                "kind": "orders",
                "event": "orders",
                "turn": turn,
                "phase": "orders",
                "run": run_tag,
                "ctx": if reverse_sets { "candidate" } else { "oracle" },
                "revision": revision,
                "timestamp": format!("2026-12-26T01:01:{turn:02}Z"),
                "source": "civvis_mirror_midgame",
                "orders": turn_orders["frames"],
                "applied": turn_orders["applied"],
                "refused": turn_orders["refused"],
            })
            .to_string(),
        );
        revision += 1;

        lines.push(
            json!({
                "kind": "turn",
                "event": "turn",
                "turn": turn,
                "phase": "end",
                "run": run_tag,
                "ctx": if reverse_sets { "candidate" } else { "oracle" },
                "revision": revision,
                "timestamp": format!("2026-12-26T01:02:{turn:02}Z"),
                "score": live.game.score(0),
                "cities": live.game.player_city_ids(0).len(),
                "units": live.game.player_unit_ids(0).len(),
                "turns_synced": live.turns_synced,
                "revealed_plots": snapshot.revealed_count(),
            })
            .to_string(),
        );
        revision += 1;
    }

    lines.join("\n") + "\n"
}

#[test]
fn live_mirror_midgame_sync_replay_matches_golden_and_localizes_combat_diplo_religion_drift() {
    let fixture_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("differential");
    let events_path = fixture_dir.join("live_mirror_midgame_events.jsonl");
    let golden_path = fixture_dir.join("live_mirror_midgame_golden.jsonl");

    let live_trace = record_midgame_mirror_trace(
        &events_path,
        "live-mirror-midgame-replay",
        true,
        MidgameMirrorFault::None,
    );
    let golden = std::fs::read_to_string(&golden_path)
        .expect("read checked-in tests/fixtures/differential/live_mirror_midgame_golden.jsonl");

    // 1. Mid-game LiveMirror::new + LiveMirror::sync replay matches the
    //    checked-in golden trace across all 12 frames (turns 94-97).
    let (code, report) =
        run_differential_cli(&golden, &live_trace, "live-mirror-midgame-equal", &[]);
    assert_eq!(
        code, 0,
        "midgame mirror sync replay must match checked-in golden trace: {report}"
    );
    assert_eq!(report["equal"], Value::Bool(true));
    assert_eq!(report["matched_records"], json!(12));
    assert_eq!(report["oracle_turns"], json!([94, 95, 96, 97]));
    assert!(report["first_divergence"].is_null());

    // 2. Deliberate combat HP tamper at turn 95 is caught at /units/0/hp.
    let hp_drift = record_midgame_mirror_trace(
        &events_path,
        "live-mirror-midgame-hp-fault",
        true,
        MidgameMirrorFault::CombatHpDriftAtTurn95,
    );
    let (code, report) =
        run_differential_cli(&golden, &hp_drift, "live-mirror-midgame-hp-fault", &[]);
    assert_eq!(code, 1, "combat HP drift must exit 1: {report}");
    assert_eq!(report["first_divergence"]["frame"]["turn"], json!(95));
    assert_eq!(report["first_divergence"]["frame"]["phase"], json!("setup"));
    assert_eq!(report["first_divergence"]["path"], json!("/units/0/hp"));

    // 3. Deliberate religion followers tamper at turn 96 is caught at
    //    /cities/0/religion_followers/*.
    let rel_drift = record_midgame_mirror_trace(
        &events_path,
        "live-mirror-midgame-rel-fault",
        true,
        MidgameMirrorFault::ReligionFollowersDriftAtTurn96,
    );
    let (code, report) =
        run_differential_cli(&golden, &rel_drift, "live-mirror-midgame-rel-fault", &[]);
    assert_eq!(code, 1, "religion followers drift must exit 1: {report}");
    assert_eq!(report["first_divergence"]["frame"]["turn"], json!(96));
    assert_eq!(report["first_divergence"]["frame"]["phase"], json!("setup"));
    let rel_path = report["first_divergence"]["path"].as_str().unwrap_or("");
    assert!(
        rel_path.starts_with("/cities/0/religion_followers/"),
        "expected religion_followers pointer, got {rel_path}"
    );

    // 4. Deliberate city-state envoy count tamper at turn 97 is caught at
    //    /diplomacy/envoys/*.
    let envoy_drift = record_midgame_mirror_trace(
        &events_path,
        "live-mirror-midgame-envoy-fault",
        true,
        MidgameMirrorFault::EnvoyCountDriftAtTurn97,
    );
    let (code, report) = run_differential_cli(
        &golden,
        &envoy_drift,
        "live-mirror-midgame-envoy-fault",
        &["--ignore", "/score", "--ignore", "/cities/**"],
    );
    assert_eq!(code, 1, "envoy count drift must exit 1: {report}");
    assert_eq!(report["first_divergence"]["frame"]["turn"], json!(97));
    assert_eq!(report["first_divergence"]["frame"]["phase"], json!("setup"));
    let envoy_path = report["first_divergence"]["path"].as_str().unwrap_or("");
    assert!(
        envoy_path.starts_with("/diplomacy/envoys/"),
        "expected /diplomacy/envoys/* pointer, got {envoy_path}"
    );
}
