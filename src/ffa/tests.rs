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
        "--order-limit 0",
        "--order-limit -1",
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
fn the_default_field_seats_every_deployment_strategy_once() {
    let practice = parse("--candidate siege").unwrap();
    let opponents: BTreeSet<_> = practice.opponents.iter().map(|seat| seat.id).collect();
    let deployed: BTreeSet<_> = strategies::ROSTER
        .iter()
        .filter(|row| row.chassis == strategies::Chassis::Deployment)
        .map(|row| row.id)
        .collect();
    assert_eq!(opponents.len(), N - 1);
    assert_eq!(opponents, deployed);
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
    assert_eq!(b["settings"]["visibility"], "after_upkeep");
    assert_eq!(b["settings"]["resources"], "bbm_abundant");
    assert_eq!(b["settings"]["capital_yields"], "maximum");
    assert_eq!(b["settings"]["minor_start"], "settlers");
    assert_eq!(b["result"]["finished"], false);
    assert!(b["result"]["winner"].is_null());
    assert!(b["result"]["first"].is_null());
    assert!(b["ending"].is_null());
    let field = &b["field"][0];
    assert_eq!(field["turn"], 3);
    assert_eq!(field["seats"].as_array().unwrap().len(), N);
    let focus = &field["seats"][4];
    assert_eq!(focus["raw_prod"], b["samples"][1]["raw_prod"]);
    assert_eq!(focus["yields"]["culture"], b["samples"][1]["cul"]);
    assert!(focus["yields"]["production"].is_number());
    assert!(focus["culture_target"].is_number());
    assert!(focus["space_projects"].is_number());
    assert!(focus["religious_target"].is_number());
    assert!(focus["held_capitals"].is_number());
    assert!(b["separation"].as_array().unwrap().is_empty());
    assert_eq!(b["settings"]["binary_sha256"].as_str().unwrap().len(), 64);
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
        assert!(game.cities.is_empty());
        let mut broken = game.clone();
        let minor = broken
            .players
            .iter()
            .find(|p| p.is_city_state())
            .unwrap()
            .id;
        let unit = broken
            .player_unit_ids(minor)
            .into_iter()
            .find(|u| broken.units[u].kind == "settler")
            .unwrap();
        broken.units.get_mut(&unit).unwrap().kind = civvis::name!("builder");
        assert!(settings.check(&broken, 18904).is_err());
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
        let number = |key: &str| row[key].as_u64().unwrap();
        assert_eq!(number("orders"), number("submitted"));
        assert_eq!(
            number("submitted"),
            number("committed") + number("dropped") + number("skipped")
        );
        for (total, kinds) in [
            ("orders", "planned_by_kind"),
            ("committed", "committed_by_kind"),
        ] {
            assert_eq!(
                row[total],
                row[kinds]
                    .as_object()
                    .unwrap()
                    .values()
                    .map(|n| n.as_u64().unwrap())
                    .sum::<u64>()
            );
        }
    }
}

#[test]
fn unexpected_host_filters_victories_and_results_fail_closed() {
    let p = parse("--candidate jack --through 1").unwrap();
    let mut g = p.opening(94).unwrap();
    g.host_gate = Some(Box::<civvis::host_tactics::Gate>::default());
    assert!(p.check(&g, 94).is_err());
    g.host_gate = None;
    g.victory_conditions.culture = false;
    assert!(p.check(&g, 94).is_err());
    g.victory_conditions = VICTORIES;
    assert!(p.check(&g, 94).is_ok());
    assert!(p.check_outcome(&g));
    assert!(!parse("--candidate jack").unwrap().check_outcome(&g));
    g.victory_type = Some("draw".into());
    assert!(!p.check_outcome(&g));
    g.victory_type = Some("culture".into());
    g.winner = Some(N);
    assert!(!p.check_outcome(&g));
    g.winner = Some(0);
    assert!(p.check_outcome(&g));
}

#[test]
fn two_foundings_keep_their_sites_after_capture_and_never_shift_after_removal() {
    use civvis::game::Action;
    let mut g = parse("--candidate jack").unwrap().opening(138).unwrap();
    let sites = [0, 1].map(|pid| g.units[&g.player_unit_ids(pid)[0]].pos);
    let start = g.log.len();
    let next = g.next_id;
    for (unit, pos) in sites.into_iter().enumerate() {
        let id = g.place_city(0, pos, None);
        g.log.push(0, Action::FoundCity { unit: unit as u32 });
        if unit == 0 {
            g.cities.get_mut(&id).unwrap().owner = 1;
        }
    }
    let mut trace = record::Trace::default();
    trace.committed(&g, start, next, 1, 0);
    assert_eq!(trace.decisions.len(), 2);
    for (decision, site) in trace.decisions.iter().zip(sites) {
        assert_eq!(decision["choice"], json!(site).to_string());
    }
    for turn in [10, 11, 20, 21] {
        g.turn = turn;
        trace.observe(&g, 0, false);
    }
    assert_eq!(trace.payback.len(), 4);
    for (age, sites) in [10, 20].into_iter().zip(trace.payback.as_chunks::<2>().0) {
        assert!(sites.iter().all(|s| s["age"] == age));
        assert_eq!(sites[0]["held"], false);
        assert_eq!(sites[0]["pop"], 0);
        assert_eq!(sites[1]["held"], true);
        assert!(sites[1]["pop"].as_i64().unwrap() > 0);
    }
    g.log.push(0, Action::FoundCity { unit: 97 });
    let mut missing = record::Trace::default();
    missing.committed(&g, start, next, 1, 0);
    assert_eq!(missing.decisions.len(), 3);
    assert!(missing.decisions.iter().all(|v| v["choice"] == "unknown"));
}

#[test]
fn a_planned_order_can_be_absent_after_simultaneous_resolution() {
    use civvis::game::Action;
    struct Plan;
    impl Ai for Plan {
        fn take_turn(&mut self, g: &mut Game, pid: usize) {
            g.log.push(pid, Action::FoundCity { unit: 777 });
            g.log.push(pid, Action::EndTurn);
        }
    }
    let g = parse("--candidate jack").unwrap().opening(168).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut player = watch::Watch {
        inner: Box::new(Plan),
        readings: tx,
    };
    player.take_turn(&mut g.clone(), 0);
    let dropped = civvis::simultaneous::OrderReceipt {
        seat: 0,
        turn: g.turn,
        index: 0,
        planned: Action::FoundCity { unit: 777 },
        bound: None,
        outcome: civvis::simultaneous::OrderOutcome::Dropped,
    };
    let row = rx.try_recv().unwrap().finish(&[dropped], None).unwrap();
    assert_eq!(row["dropped"], 1);
    assert_eq!(row["changes"][0]["planned"]["unit"], 777);
    player.take_turn(&mut g.clone(), 0);
    assert!(rx.try_recv().unwrap().finish(&[], None).is_err());
    assert_eq!(row["planned_by_kind"]["found_city"], 1);
    assert_eq!(row["orders"], 1);
    assert_eq!(row["committed"], 0);
}

#[test]
fn order_budget_is_the_same_for_every_major_and_ends_at_the_actual_prefix() {
    let setup = parse(
        "--reference jack --candidate jack --seat 7 --order-limit 1 --through 4 --measure-time",
    )
    .unwrap();
    let [a, b] = setup.pair(4212).unwrap();
    assert_eq!(a["settings"]["order_limit"], 1);
    assert!(a["settings"].get("seconds_per_order").is_none());
    assert!(a["planning"][0].get("input_limit").is_none());
    assert!(a["submissions"][0].get("input_limit").is_none());
    assert_eq!(a["submissions"], b["submissions"]);
    assert_eq!(
        a["calls_per_seat"],
        serde_json::json!([3, 3, 3, 3, 3, 3, 3, 3, 3, 3])
    );
    assert_eq!(a["decisions"], b["decisions"]);
    assert_eq!(a["towns"], b["towns"]);
    let rows = a["submissions"].as_array().unwrap();
    assert_eq!(rows.len(), N * 3);
    for seat in 0..N {
        let plans = rows
            .iter()
            .filter(|row| row["seat"] == seat)
            .collect::<Vec<_>>();
        assert_eq!(plans.len(), 3);
        assert!(plans
            .iter()
            .all(|row| row["submitted"] == row["planned"].as_u64().unwrap().min(1)));
        assert!(plans.iter().any(|row| row["planned"].as_u64().unwrap() > 1));
    }
}

#[test]
fn pacing_is_a_single_public_schedule_with_a_positive_allowance() {
    for invalid in [
        "0",
        "-1",
        "25",
        "1.5",
        "3 --order-limit 3",
        "3 --seconds-per-order 1",
    ] {
        assert!(parse(&format!("--candidate ffa --seconds-per-order {invalid}")).is_err());
    }
    assert!(parse("--candidate ffa --order-limit 3 --seconds-per-order 2").is_err());
    for seconds in 1..=24 {
        let drill = parse(&format!("--candidate ffa --seconds-per-order {seconds}")).unwrap();
        for (range, base) in [
            (1..=5, 30usize),
            (6..=10, 35),
            (11..=20, 45),
            (21..=30, 65),
            (31..=50, 70),
            (51..=75, 75),
            (76..=100, 80),
            (101..=250, 85),
        ] {
            for t in range {
                let cap = drill.inputs.at(t).unwrap().get();
                assert!(cap * seconds + 6 <= base && (cap + 1) * seconds + 6 > base);
            }
        }
    }
}

#[test]
fn a_changed_limit_applies_to_both_arms_every_seat_and_each_receipt() {
    let drill = parse("--reference ffa --candidate ffa --seconds-per-order 14 --seat 7 --through 7 --measure-time").unwrap();
    let [a, b] = drill.pair(4212).unwrap();
    assert_eq!(a["settings"]["seconds_per_order"], 14);
    assert!(a["settings"]["order_limit"].is_null());
    assert_eq!(a["submissions"], b["submissions"]);
    assert_eq!(a["reviews"], b["reviews"]);
    assert_eq!(a["decisions"], b["decisions"]);
    let subs = a["submissions"].as_array().unwrap();
    assert_eq!(subs.len(), N * 6);
    for t in 1..=6 {
        let cap = if t <= 5 { 1u64 } else { 2 };
        for pid in 0..N {
            let r = subs
                .iter()
                .find(|r| r["turn"] == t && r["seat"] == pid)
                .unwrap();
            assert_eq!(r["input_limit"], cap);
            assert_eq!(r["submitted"], r["planned"].as_u64().unwrap().min(cap));
        }
        for row in [&a, &b] {
            let call = &row["planning"][t - 1];
            assert_eq!(call["turn"], t);
            assert_eq!(call["input_limit"], cap);
            let count = |k: &str| call[k].as_u64().unwrap();
            assert_eq!(
                count("submitted"),
                count("committed") + count("skipped") + count("dropped")
            );
            assert_eq!(count("submitted"), count("orders").min(cap));
            assert!(count("clock_seconds") >= cap * 14 + 6);
        }
    }
    let constant = parse("--candidate ffa --order-limit 1 --seat 7 --through 7")
        .unwrap()
        .pair(4212)
        .unwrap();
    assert_eq!(constant[0]["start_id"], a["start_id"]);
    assert_ne!(constant[0]["rules_id"], a["rules_id"]);
}

#[test]
fn a_peace_option_is_distinct_from_a_pending_offer_and_a_resolved_war() {
    use civvis::game::Action;
    let mut g = parse("--candidate jack").unwrap().opening(169).unwrap();
    g.current = 0;
    g.turn = 36;
    g.players[0].met.insert(1);
    g.players[1].met.insert(0);
    g.apply(0, &Action::DeclareWar { player: 1 }).unwrap();
    let mut history = fronts::History::default();
    let mut tick = |g: &Game| history.after(g, g.turn, 0);
    tick(&g);
    let options = |g: &Game| watch::peace_menu(&g.player_decision_view(g.current), g.current);
    let blocked = options(&g);
    assert_eq!(blocked.len(), 1);
    assert_eq!(blocked[0]["offer"], false);
    let release = g.peace_available_at(0, 1).unwrap();
    for t in 37..=release.max(46) {
        g.turn = t;
        tick(&g);
    }
    assert_eq!(options(&g)[0]["offer"], true);
    g.apply(0, &Action::offer_peace(1)).unwrap();
    assert_eq!(options(&g)[0]["pending"], true);
    assert_eq!(options(&g)[0]["offer"], false);
    g.current = 1;
    assert_eq!(options(&g)[0]["accept"], true);
    let deal = g.pending_deals.last().unwrap().id;
    g.apply(1, &Action::AcceptDeal { deal }).unwrap();
    g.turn += 1;
    tick(&g);
    assert!(options(&g).is_empty());
    assert_eq!(history.events.len(), 4);
    for (i, event) in ["started", "review", "review", "ended"]
        .into_iter()
        .enumerate()
    {
        let row = &history.events[i];
        assert_eq!(row["changes"][0]["event"], event);
        assert_eq!(row["after"]["seats"].as_array().unwrap().len(), 10);
    }
    assert_eq!(history.events[1]["changes"][0]["elapsed"], 5);
    assert_eq!(history.events[2]["changes"][0]["elapsed"], 10);
}
