//! Headless deterministic replay -> `tools/civ6_differential.py` integration test.
//!
//! Proves the live Rust engine and the Python differential comparator stay locked
//! on one transition contract:
//! 1. Two independent headless runs from the same seed emit byte-equivalent
//!    canonical multi-turn transition traces (`state`, `orders`, `turn`) across
//!    different transport envelopes and reversed set-field orderings.
//! 2. Injecting a real rule perturbation into a candidate run (France gaining
//!    Castles and thus `+1` Spy capacity via `unique_leader_add_spy_capacity`,
//!    or toggling Portugal's `porta_do_cerco_extra_sight`) is caught by
//!    `tools/civ6_differential.py` with exit code 1 at the exact turn, phase,
//!    and RFC 6901 JSON pointer.

use civvis::game::{Action, Game};
use civvis::name;
use serde_json::{json, Value};
use std::path::PathBuf;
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
