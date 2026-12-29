//! The two seats play exactly the same opening. Practice is never allowed
//! to award a victory for reaching a diagnostic checkpoint.
use super::*;

fn parse(line: &str) -> Result<Practice, String> {
    Practice::parse(
        &line
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    )
}

const DRAFT: &str = "LEADER_TRAJAN,LEADER_BARBAROSSA,LEADER_POUNDMAKER,LEADER_AMANITORE,LEADER_JAYAVARMAN,LEADER_LADY_SIX_SKY,LEADER_PACHACUTI,LEADER_PEDRO,LEADER_PETER_GREAT,LEADER_SEONDEOK";

#[test]
fn just_one_known_agent_per_seat_and_no_lobby_overrides() {
    assert!(parse("").is_err());
    for bad in [
        "--players 9",
        "--teams 01234",
        "--mods other",
        "--cheat-level 1",
        "--seed 1 --seed 1",
        "--seat 10",
        "--candidate jack",
        "--through 0",
        "--through 251",
        "--reference missing",
        "--opponents tourist,moonshot",
        "--pairs 0",
        "--pairs 2 --seed 18446744073709551615",
        "--map battlefield",
        "--leaders LEADER_TRAJAN",
        "--leaders LEADER_UNKNOWN",
        "--leaders LEADER_TRAJAN,LEADER_TRAJAN",
        "--turns 25",
    ] {
        assert!(parse(&format!("--candidate siege {bad}")).is_err(), "{bad}");
    }
}

#[test]
fn read_back_every_bonus_team_and_draft() {
    let p = parse(&format!(
        "--candidate siege --seat 7 --map highlands --leaders {DRAFT}"
    ))
    .unwrap();
    let mut g = p.opening(512).unwrap();
    for (i, id) in DRAFT.split(',').enumerate() {
        assert_eq!(leader(&g, i), Some(id));
        assert_eq!(g.seat_cheat_level(i), Some(0));
        g.seat_cheat_levels.insert(i, 1);
        assert!(p.check(&g, 512).is_err());
        g.seat_cheat_levels.insert(i, 0);
        g.players[i].team = Some(1);
        assert!(p.check(&g, 512).is_err());
        g.players[i].team = None;
    }
    assert!(p.check(&g, 513).is_err());
    g.duel_trades = None;
    assert!(p.check(&g, 512).is_err());
    g.duel_trades = Some(DuelTrades::CplFfa);
    std::sync::Arc::make_mut(&mut g.observed_leader_types).insert(0, "LEADER_SEONDEOK".to_owned());
    assert!(p.check(&g, 512).is_err());
}

#[test]
fn cloned_openings_replay_and_cutoff_does_not_end_a_match() {
    let p = parse("--candidate jack --through 3 --seat 4").unwrap();
    let [mut a, b] = p.pair(931).unwrap();
    assert_eq!(a["arm"], "reference");
    assert_eq!(b["arm"], "candidate");
    a["arm"] = json!("candidate");
    assert_eq!(a, b);
    assert_eq!(b["samples"][0]["turn"], 1);
    assert_eq!(b["samples"][1]["turn"], 3);
    assert_eq!(b["settings"]["limit"], 250);
    assert_eq!(b["result"]["finished"], false);
    assert!(b["result"]["winner"].is_null());
    assert!(b["result"]["first"].is_null());
    assert!(b["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|v| v["kind"] == "found_city" && v["choice"] != "null"));
    let q = parse("--candidate siege --through 1 --seat 4").unwrap();
    let [c, d] = q.pair(931).unwrap();
    assert_eq!(b["start_id"], c["start_id"]);
    assert_eq!(c["start_id"], d["start_id"]);
    assert_eq!(c["rules_id"], d["rules_id"]);
    assert_eq!(c["roster"][4], "jack");
    assert_eq!(d["roster"][4], "siege");
    let [e, _] = q.pair(932).unwrap();
    assert_ne!(e["start_id"], d["start_id"]);
    assert_eq!(e["rules_id"], d["rules_id"]);
}

#[test]
fn refusal_is_symmetric_and_changes_only_the_conditions_stamp() {
    use civvis::game::{Action, DealItems};
    let standard = parse("--candidate jack --through 1").unwrap();
    let stress = parse("--candidate jack --through 1 --refuse both").unwrap();
    let [a, _] = standard.pair(64).unwrap();
    let [b, _] = stress.pair(64).unwrap();
    assert_eq!(a["start_id"], b["start_id"]);
    assert_ne!(a["rules_id"], b["rules_id"]);
    let mut g = stress.opening(64).unwrap();
    for i in 0..N {
        let partner = (i + 1) % N;
        let mut offer = DealItems::default();
        offer.resources.insert("silk".into(), 1);
        let trade = Action::Trade {
            player: partner,
            offer: Box::new(offer),
            request: Box::default(),
        };
        let pact = Action::ProposeDeal {
            player: partner,
            give_gold: 0.,
            give_gpt: 0.,
            request_gold: 0.,
            request_gpt: 0.,
            open_borders: false,
            friendship: true,
            peace: false,
            alliance: None,
        };
        for a in [&trade, &pact] {
            assert!(g.check_host_gate(i, a).is_some());
            assert!(g.player_decision_view(i).check_host_gate(i, a).is_some());
        }
        assert!(g
            .check_host_gate(i, &Action::MakePeace { player: partner })
            .is_none());
    }
}

#[test]
fn all_practice_maps_read_back_their_actual_grid_and_leaders() {
    for map in PREMIER_MAPS.into_iter().chain(["highlands"]) {
        let settings = parse(&format!("--candidate jack --map {map}")).unwrap();
        let game = settings.opening(18904).unwrap();
        assert_eq!(game.map_script.id(), map);
        assert!((0..N).all(|i| leader(&game, i).is_some()));
    }
}

#[test]
fn measurement_preserves_orders_and_observes_only_taken_turns() {
    let [a, _] = parse("--candidate jack --through 4")
        .unwrap()
        .pair(143)
        .unwrap();
    let [mut timed, _] = parse("--measure-time --candidate jack --through 4")
        .unwrap()
        .pair(143)
        .unwrap();
    let readings = timed["planning"].take();
    assert_eq!(timed, a);
    assert_eq!(readings.as_array().unwrap().len(), 3);
    for (t, row) in readings.as_array().unwrap().iter().enumerate() {
        assert_eq!(row["turn"], t + 1);
        assert!(row["elapsed_us"].is_u64());
        assert!(row["orders"].is_u64());
    }
}
