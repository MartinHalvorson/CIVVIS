use super::*;
use crate::game::{LeaderPool, VictoryConditions};
use crate::server::Params;
use crate::setup::{
    BaseRuleset, FutureEra, GameSpeed, MapPoles, MapScript, MapTopology, StartPosition,
    TacticsRules, TurnStructure, WorldAge,
};

fn params() -> Params {
    Params {
        map_topology: MapTopology::Flat,
        map_poles: MapPoles::Poles,
        start_position: StartPosition::Standard,
        world_age: WorldAge::Standard,
        disaster_intensity: crate::game::DEFAULT_DISASTER_INTENSITY,
        barbarians: true,
        mercy_rule: None,
        required_victory_types: 1,
        tactics: TacticsRules::default(),
        base_ruleset: BaseRuleset::Civ6,
        start_era: 0,
        future_era: FutureEra::Classic,
        turn_structure: TurnStructure::Sequential,
        num_players: 2,
        width: 20,
        height: 14,
        seed: 1,
        map_script: MapScript::Pangaea,
        game_speed: GameSpeed::Standard,
        max_turns: 500,
        victory_conditions: VictoryConditions::default(),
        no_duel_pacts: false,
        duel_trades: None,
        num_city_states: 1,
        spectate: false,
        difficulty: crate::game::default_difficulty(),
        speed: crate::game::default_speed(),
        teams: Vec::new(),
        cheat_levels: Vec::new(),
        leader_pool: LeaderPool::Civ6,
        civs: Vec::new(),
        supervised: false,
        disaster_frequency: crate::game::DEFAULT_DISASTER_FREQUENCY,
    }
}

/// The players of a frame without who is said to be playing them, or how well.
/// A mirrored frame names its seats for the Civilization VI game it repaints, and has
/// its odds from recorded games of that and not from games played here. That is all it
/// does not share with the board it was rebuilt from.
fn without_seat_names(players: &Value) -> Value {
    let mut players = players.clone();
    for player in players.as_array_mut().unwrap() {
        let player = player.as_object_mut().unwrap();
        for key in [
            "ai_name",
            "ai_player",
            "ai_username",
            "ai_strat_label",
            "ai_controller",
            "game_elo",
            "odds_now",
            "odds_standing_elo",
            "odds_start",
        ] {
            player.remove(key);
        }
    }
    players
}

#[test]
fn mirror_load_never_publishes_an_unseated_frame() {
    let mut session = Session::new(params());
    let game = serde_json::to_value(&session.game).unwrap();
    session.set_view_player(Some(0)).unwrap();
    session.set_spectator_paused(true);
    let expected = session.state();
    assert_eq!(expected["players"][0]["ai_controller"], "CIVVIS default");
    for _ in 0..3 {
        load_uploaded(&mut session, &json!({"game": game, "mirror_player": 0})).unwrap();
        let frame = session.state();
        assert_eq!(frame["view_player"], 0);
        assert_eq!(frame["spectator_paused"], true);
        assert!(session.params.spectate);
        // A mirror never inherits a simulator controller, even for the
        // former human seat. All non-identity data must still match.
        assert!(frame["players"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p.get("ai_controller").is_none() && p.get("game_elo").is_none()));
        assert_eq!(
            without_seat_names(&frame["players"]),
            without_seat_names(&expected["players"])
        );
        assert_eq!(frame["map"], expected["map"]);
        assert_eq!(frame["visible"], expected["visible"]);
    }

    // Owned upload path (`load_uploaded` taking `Value` by move) produces the
    // exact same state without deep-cloning the game payload.
    let mut owned_session = Session::new(params());
    load_uploaded(
        &mut owned_session,
        json!({"game": game, "mirror_player": 0}),
    )
    .unwrap();
    let owned_frame = owned_session.state();
    assert_eq!(owned_frame["map"], expected["map"]);
    assert_eq!(owned_frame["visible"], expected["visible"]);
}

/// Handing a game to an agent changes who plays on, not what has been built, so the
/// reading stays where it was (#12467).
#[test]
fn a_seat_handed_to_an_agent_keeps_its_game_elo() {
    let mut session = Session::new(params());
    session.game.turn = 60;
    let before = session.state()["players"][0]["game_elo"].clone();
    assert_eq!(before["rated"], false, "a person has no rating");
    session.seat_strategy_at(0, "swing").unwrap();
    session.params.spectate = true;
    let after = session.state();
    assert_eq!(after["players"][0]["game_elo"], before);
}

/// A mirrored game is Civilization VI's table, not ours. The live mirror was
/// dealing its rivals our top-rated site agents, so a Deity game read
/// SwingVote 1192, JackOfAllTrades 1211 and TouristTrap 1178 beside a seat of
/// ours called StrategicArchitect (2026-11-13). Operator, the same day: "for
/// validation games, the player should just be something like "Civ 6 Deity
/// AI" or whatever the level is. for self-play games where we control the
/// player ai strategy, then we should list out the actual strategy being
/// used." 2026-11-16: "change civ 6 ai player name template to: "8 Deity
/// Firaxis AI" or whatever for the level". And 2026-11-19: "we can change
/// firaxis ai player name to 8 Deity AI Firaxis format". 2026-12-24: "lets
/// standardize the player naming format to "Lv 8 (Deity) CIVVIS HolyRoller"
/// or "Lv 4 (Prince) RHAI v5.222 Beta" or "Lv 6 (Emperor) Firaxis"".
#[test]
fn a_mirrored_table_names_civilization_vis_ai_and_the_lane_we_play() {
    let mut setup = params();
    setup.num_players = 4;
    let mut session = Session::new(setup);
    // The board `mirror::rebuild_from_state` hands over: the host's level,
    // our seat in the human slot, and rivals the seat has met.
    session.game.difficulty = "deity".to_string();
    assert!(session.game.human_seats.contains(&0));
    for rival in 1..4 {
        session.game.players[0].met.insert(rival);
    }
    let game = serde_json::to_value(&session.game).unwrap();
    let majors = |state: &Value| -> Vec<Value> {
        state["players"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["is_minor"] != json!(true) && p["is_barbarian"] != json!(true))
            .cloned()
            .collect()
    };

    load_uploaded(
        &mut session,
        &json!({"game": game, "mirror_player": 0, "mirror_strategy": "diplomatic"}),
    )
    .unwrap();
    let seats = majors(&session.state());
    assert_eq!(seats.len(), 4);
    // Nothing on this board says how anybody is doing, so the odds are still the ones
    // our agent's record at Deity gives it.
    let (start, now) = (&seats[0]["odds_start"], &seats[0]["odds_now"]);
    assert!(start
        .as_f64()
        .is_some_and(|odds| (0.05..0.25).contains(&odds)));
    assert_eq!(start, now);
    for seat in &seats {
        if seat["id"] == json!(0) {
            assert_eq!(seat["ai_player"], json!("Lv 4 (Prince) CIVVIS SwingVote"));
        } else {
            assert_eq!(seat["ai_player"], json!("Lv 8 (Deity) Firaxis"));
            assert_eq!(seat["ai_strat_label"], json!("Civilization VI's own AI"));
        }
        // Nobody at this table is one of our rated agents, and nothing in
        // this process is playing a seat for a name to be generated from.
        assert!(seat["ai_agent"].is_null(), "{seat}");
        assert!(seat["ai_elo"].is_null(), "{seat}");
        assert!(seat["ai_name"].is_null(), "{seat}");
    }

    // The level is the host's own, whatever it is.
    session.game.difficulty = "immortal".to_string();
    let game = serde_json::to_value(&session.game).unwrap();
    load_uploaded(
        &mut session,
        &json!({"game": game, "mirror_player": 0, "mirror_strategy": "civvis"}),
    )
    .unwrap();
    let seats = majors(&session.state());
    assert_eq!(
        seats[0]["ai_player"],
        json!("Lv 4 (Prince) CIVVIS JackOfAllTrades")
    );
    assert_eq!(seats[1]["ai_player"], json!("Lv 7 (Immortal) Firaxis"));

    // A follower that names no lane, or one the decider would refuse, still
    // publishes its frame: our seat is then our agent without a lane.
    for body in [
        json!({"game": game, "mirror_player": 0}),
        json!({"game": game, "mirror_player": 0, "mirror_strategy": "SwingVote"}),
        json!({"game": game, "mirror_player": 0, "mirror_strategy": 7}),
    ] {
        load_uploaded(&mut session, &body).unwrap();
        let seats = majors(&session.state());
        assert_eq!(
            seats[0]["ai_player"],
            json!("Lv 4 (Prince) CIVVIS Advanced AI")
        );
        assert_eq!(seats[1]["ai_player"], json!("Lv 7 (Immortal) Firaxis"));
    }

    // The mod the game says its computer players use takes their name.
    load_uploaded(
        &mut session,
        &json!({"game": game, "mirror_player": 0, "mirror_rivals": "CIVVIS AI fix"}),
    )
    .unwrap();
    let seats = majors(&session.state());
    assert_eq!(
        seats[0]["ai_player"],
        json!("Lv 4 (Prince) CIVVIS Advanced AI")
    );
    assert_eq!(
        seats[1]["ai_player"],
        json!("Lv 7 (Immortal) CIVVIS AI fix")
    );

    // At a Hot Seat table other seats are ours too. A lane nobody knows and a
    // seat that is no number leave the rival's name standing.
    load_uploaded(
        &mut session,
        json!({"game": game, "mirror_player": 0, "mirror_rivals": "RHAI v5.227 Beta",
            "mirror_seats": {"1": "religious", "2": "nonsense", "x": "science"}}),
    )
    .unwrap();
    let seats = majors(&session.state());
    assert_eq!(
        seats[1]["ai_player"],
        json!("Lv 7 (Immortal) CIVVIS LeapOfFaith")
    );
    for rival in &seats[2..4] {
        assert_eq!(
            rival["ai_player"],
            json!("Lv 7 (Immortal) RHAI v5.227 Beta")
        );
    }

    // The same board as a world of our own is still dealt our agents: the
    // names above belong to the mirror, not to the save.
    let mut watched = params();
    watched.num_players = 4;
    watched.spectate = true;
    let mut watched = Session::new(watched);
    let mut save = session.game.clone();
    save.human_seats.clear();
    load_uploaded(
        &mut watched,
        &json!({"game": serde_json::to_value(&save).unwrap()}),
    )
    .unwrap();
    for seat in majors(&watched.state()) {
        let agent = seat["ai_agent"].as_str().expect("a rated agent");
        assert!(crate::strategies::find(agent).is_some());
    }
}

#[test]
fn mirrored_rivals_keep_their_assigned_names_without_changing_the_game_or_odds() {
    let mut setup = params();
    setup.num_players = 4;
    let mut session = Session::new(setup);
    session.game.difficulty = "immortal".to_string();
    session.game.players[0].met.insert(1);
    let turn = session.game.turn;
    let mut game = serde_json::to_value(&session.game).unwrap();
    game["mirror_standings"] = json!({"turn": turn, "rows": {
        "0":{"alive":true,"civvis_opening":"tourist"},
        "1":{"alive":true}, "2":{"alive":true}, "3":{"alive":true}
    }});
    let mut frame = |game: &Value, rivals: Option<&str>| {
        load_uploaded(
            &mut session,
            &json!({"game":game,"mirror_player":0,"mirror_strategy":"science","mirror_rivals":rivals}),
        )
        .unwrap();
        session.state()
    };
    let workshop = Some("CIVVIS AI fix");
    let before = frame(&game, workshop);
    let rows = &mut game["mirror_standings"]["rows"];
    rows["1"]["civvis_opening"] = json!("forward");
    rows["2"]["civvis_opening"] = json!("holy");
    rows["3"]["civvis_opening"] = json!("stock");
    let named = frame(&game, workshop);
    let players = &named["players"];
    assert_eq!(players[0]["ai_username"], "CIVVIS MoonshotFactory");
    assert_eq!(
        players[1]["ai_player"],
        "Lv 7 (Immortal) CIVVIS ForwardSettle"
    );
    assert_eq!(players[2]["ai_username"], "CIVVIS LeapOfFaith");
    assert_eq!(players[3]["ai_username"], "CIVVIS AI fix");
    assert!(players[2]["ai_agent"].is_null() && players[2]["ai_elo"].is_null());
    assert_eq!(
        without_seat_names(players),
        without_seat_names(&before["players"])
    );
    for key in ["map", "cities", "units", "visible"] {
        assert_eq!(named[key], before[key]);
    }
    assert_eq!(frame(&game, None)["players"][1]["ai_username"], "Firaxis");
    assert_eq!(
        frame(&game, Some("RHAI"))["players"][2]["ai_username"],
        "RHAI"
    );
    game["mirror_standings"]["rows"]["1"]["hotseat_lane"] = json!("diplomatic");
    let dev = frame(&game, None);
    assert_eq!(dev["players"][1]["ai_username"], "CIVVIS SwingVote");
    assert!(dev["players"][1]["ai_agent"].is_null());
    game["mirror_standings"]["turn"] = json!(turn + 1);
    assert_eq!(frame(&game, None)["players"][1]["ai_username"], "Firaxis");
    assert_eq!(
        frame(&game, workshop)["players"][1]["ai_username"],
        "CIVVIS AI fix"
    );
}

/// Operator, 2027-01-01: "in civvis single player mode while I am playing civ i
/// should not be able to watch as the other civs".
#[test]
fn whoever_is_playing_watches_no_other_civilization() {
    let refused = |session: &mut Session| {
        for player in [json!(1), Value::Null] {
            let before = session.state();
            let answer = view(session, &json!({"player": player}));
            assert!(answer["error"].as_str().unwrap().contains("playing"));
            assert_eq!(session.state(), before);
        }
        // Their own view is the one on screen: asking for it gives nothing up.
        let before = session.state();
        assert!(view(session, &json!({"player": 0}))["error"].is_null());
        assert_eq!(session.state(), before);
    };
    let allowed = |session: &mut Session| {
        assert_ne!(session.state()["own_seat_only"], true);
        let seen = view(session, &json!({"player": 1}));
        assert!(seen["error"].is_null());
        assert_eq!(seen["view_player"], 1);
    };

    // A game played here, until it is over or the seat has fallen.
    let playing = || Session::new(params());
    let mut session = playing();
    assert_eq!(session.state()["own_seat_only"], true);
    refused(&mut session);
    assert!(!session.params.spectate, "the game is still the player's");
    session.game.winner = Some(1);
    allowed(&mut session);
    let mut fallen = playing();
    fallen.game.players[0].alive = false;
    allowed(&mut fallen);

    // A game of Civilization VI, shown beside it: a person's seat is held to
    // its own view, and a decider's is not.
    let mut mirror = playing();
    let game = serde_json::to_value(&mirror.game).unwrap();
    let frame = json!({"game": game, "mirror_player": 0, "mirror_person": true});
    load_uploaded(&mut mirror, &frame).unwrap();
    assert_eq!(mirror.state()["own_seat_only"], true);
    refused(&mut mirror);
    load_uploaded(&mut mirror, &json!({"game": game, "mirror_player": 0})).unwrap();
    allowed(&mut mirror);

    // A world nobody plays is watched from anywhere.
    let mut setup = params();
    setup.spectate = true;
    allowed(&mut Session::new(setup));
}

#[test]
fn invalid_mirror_seat_keeps_the_previous_frame() {
    let mut session = Session::new(params());
    session.set_view_player(Some(0)).unwrap();
    session.set_spectator_paused(true);
    let before = session.state();
    let game = serde_json::to_value(&session.game).unwrap();
    for seat in [json!(999), json!(-1), Value::Null, json!("0")] {
        assert!(
            load_uploaded(&mut session, &json!({"game": game, "mirror_player": seat})).is_err()
        );
        assert_eq!(session.state(), before);
    }
}

#[test]
fn ordinary_save_load_keeps_its_existing_behavior() {
    let mut session = Session::new(params());
    let game = serde_json::to_value(&session.game).unwrap();
    load_uploaded(&mut session, &json!({"game": game})).unwrap();
    assert!(!session.params.spectate);
}

#[test]
fn direct_and_wrapped_uploads_keep_the_same_rivals_and_plans() {
    let mut session = Session::new(params());
    let mut memory = crate::ai::SavedAiMemory {
        advanced_state: true,
        peace_until: 18,
        ..Default::default()
    };
    memory.settler_targets.insert(701, (11, 9));
    let save = crate::protocol::save_value_with_memories(
        &session.game,
        Some("siege"),
        &[(1, memory)].into(),
    )
    .unwrap();
    for body in [
        json!({"protocol_version": crate::protocol::PROTOCOL_VERSION, "game": save}),
        save,
    ] {
        load_uploaded(&mut session, body).unwrap();
        assert_eq!(session.rival_strategy_name(), Some("siege"));
        let plans = session.saved_ai_memories();
        assert_eq!(plans[&1].peace_until, 18);
        assert_eq!(plans[&1].settler_targets[&701], (11, 9));
    }
}

#[test]
fn a_direct_upload_checks_its_envelope_before_replacing_the_session() {
    let mut session = Session::new(params());
    let before = session.state();
    let mut save = crate::protocol::save_value(&session.game).unwrap();
    save["save_format_version"] = json!(crate::protocol::SAVE_FORMAT_VERSION + 1);
    let error = load_uploaded(&mut session, &save).unwrap_err();
    assert!(error.contains("unsupported save_format_version"));
    save["save_format_version"] = json!(crate::protocol::SAVE_FORMAT_VERSION);
    save["ai_memories"] = json!("corrupt");
    let error = load_uploaded(&mut session, save).unwrap_err();
    assert!(error.contains("invalid ai_memories"));
    assert_eq!(session.state(), before);
}

/// What `/policy-effects` prints adds up: each measure's card tenths sum to
/// the net's. Rounded one by one, 0.25 and 0.25 printed 0.3 and 0.3 under a
/// deck of 0.5, and 11.94, 0.02 and 0.03 printed 11.9 under 12.0.
#[test]
fn printed_policy_shares_add_up_to_the_printed_net() {
    assert_eq!(tenths_summing_to(&[0.25, 0.25], 5), vec![3, 2]);
    assert_eq!(
        tenths_summing_to(&[11.94, 0.02, 0.03], 120),
        vec![120, 0, 0]
    );
    assert_eq!(tenths_summing_to(&[1.62, 0.33, 0.0], 20), vec![16, 4, 0]);
    assert_eq!(tenths_summing_to(&[-0.25, -0.25], -5), vec![-2, -3]);
    assert_eq!(tenths_summing_to(&[1.0, -0.36, 0.0], 6), vec![10, -4, 0]);
    assert_eq!(tenths_summing_to(&[], 0), Vec::<i64>::new());

    use crate::game::{EmpireReading, PolicyLedger, PolicyWorth};
    let card = |policy: &str, faith: f64, gold: f64| PolicyWorth {
        policy: crate::name::Name::new(policy),
        worth: EmpireReading {
            faith,
            gold,
            ..EmpireReading::default()
        },
    };
    let ledger = PolicyLedger {
        anarchy: false,
        with: EmpireReading::default(),
        net: EmpireReading {
            faith: 0.7,
            gold: 11.98,
            ..EmpireReading::default()
        },
        cards: vec![
            card("civil_prestige", 0.35, 1.93),
            card("retainers", 0.35, 10.05),
        ],
    };
    let answer = policy_effects_answer(84, 0, &ledger);
    assert_eq!(answer["net"], json!({"faith": 0.7, "gold": 12.0}));
    assert_eq!(
        answer["cards"][0]["worth"],
        json!({"faith": 0.4, "gold": 1.9}),
        "{answer}"
    );
    assert_eq!(
        answer["cards"][1]["worth"],
        json!({"faith": 0.3, "gold": 10.1}),
        "{answer}"
    );
}

/// Units under standing orders, walked by one `/travel`, stand where the page
/// put them when it asked for every step of every walk on its own.
#[test]
fn travellers_walk_as_they_did_a_step_at_a_time() {
    let mut together = Session::new(params());
    let mut apart = Session::new(params());
    // A Settler's first turn can be one hill long: these have a morning's walk
    // in them, so that a journey is several steps.
    for session in [&mut together, &mut apart] {
        for unit in session.game.player_unit_ids(0) {
            session.game.units.get_mut(&unit).unwrap().moves_left = 6.0;
        }
    }
    let saved = |session: &Session| serde_json::to_value(&session.game).unwrap();
    assert_eq!(saved(&together), saved(&apart));

    let mut orders = Vec::new();
    for unit in together.game.player_unit_ids(0) {
        let start = together.game.units[&unit].pos;
        let far = together
            .game
            .map
            .tiles
            .keys()
            .copied()
            .filter(|pos| together.game.route_step(unit, *pos, 0).is_some())
            .max_by_key(|pos| (together.game.wdist(start, *pos), *pos))
            .expect("a unit has somewhere to go");
        orders.push((unit, start, far));
    }
    assert!(orders.len() > 1, "more than one unit is on the road");

    // The page as it was: a route asked for and a move given for every tile.
    let mut steps = 0;
    for (unit, _, far) in &orders {
        let ask = json!({"unit": unit, "to": [far.0, far.1]});
        while apart.game.units[unit].moves_left > 0.0 {
            let before = apart.game.units[unit].pos;
            let step = route_step(&apart, &ask)["step"].clone();
            let order = json!({"action": {"type": "move_to", "unit": unit, "to": step}});
            let outcome = action(&mut apart, &order, Session::state);
            if outcome.out["error"].is_string() || apart.game.units[unit].pos == before {
                break;
            }
            steps += 1;
        }
    }
    assert!(steps > orders.len(), "somebody takes more than one step");

    let asked = json!({"orders": orders
        .iter()
        .map(|(unit, _, far)| json!({"unit": unit, "to": [far.0, far.1]}))
        .collect::<Vec<_>>()});
    let read = std::cell::Cell::new(0);
    let out = travel(&mut together, &asked, |session| {
        read.set(read.get() + 1);
        session.state()
    });
    assert_eq!(
        read.get(),
        1,
        "the world is read once, when all of them stand"
    );
    assert_eq!(saved(&together), saved(&apart));
    assert_eq!(out["units"], apart.state()["units"]);
    for (unit, start, _) in &orders {
        let stands = together.game.units[unit].pos;
        assert_ne!(stands, *start);
        // The path drawn is the whole walk, each tile of it once.
        let path = out["movement_paths"][unit.to_string()].as_array().unwrap();
        assert_eq!(path.first(), Some(&json!([start.0, start.1])));
        assert_eq!(path.last(), Some(&json!([stands.0, stands.1])));
        assert!(path.windows(2).all(|pair| pair[0] != pair[1]));
    }
    assert!(out["walks"]
        .as_array()
        .unwrap()
        .iter()
        .all(|walk| walk["no_route"] == json!(false)));
}

/// What `/travel` will not do: walk another seat's unit, a unit that is there
/// already, or one that has no way, which is the one it says so of.
#[test]
fn a_travel_order_that_cannot_be_walked_leaves_the_world_as_it_was() {
    let mut session = Session::new(params());
    let before = serde_json::to_value(&session.game).unwrap();
    let mine = session.game.player_unit_ids(0)[0];
    let theirs = session.game.player_unit_ids(1)[0];
    let stands = session.game.units[&mine].pos;
    let off_the_map = [-40, -40];
    assert!(session
        .game
        .route_step(mine, (off_the_map[0], off_the_map[1]), 0)
        .is_none());
    let asked = json!({"orders": [
        {"unit": theirs, "to": [stands.0, stands.1]},
        {"unit": mine, "to": [stands.0, stands.1]},
        {"unit": mine, "to": off_the_map},
        {"to": [stands.0, stands.1]},
    ]});
    let out = travel(&mut session, &asked, Session::state);
    assert_eq!(serde_json::to_value(&session.game).unwrap(), before);
    assert!(out["movement_paths"].is_null());
    assert!(out["error"].is_null());
    assert_eq!(
        out["walks"],
        json!([
            {"unit": theirs, "no_route": false},
            {"unit": mine, "no_route": false},
            {"unit": mine, "no_route": true},
        ])
    );
}

#[test]
fn mirror_standings_survive_the_followers_save_load_without_revealing_the_map() {
    let mut session = Session::new(params());
    let mut game = serde_json::to_value(&session.game).unwrap();
    session.set_view_player(Some(0)).unwrap();
    let before = session.state();
    game["mirror_standings"] = json!({"turn":session.game.turn,"rows":{"1":{
        "player":1, "cities":10,"production":161.688,"science":70,"food":210,"unit_count":29,
        "alive":true, "civ":"CIVILIZATION_INDONESIA", "avg_housing_surplus":1.5,
        "met":true, "units":[{"x":1,"y":2}], "ai_plan":"ignored"
    }}});
    for _ in 0..2 {
        load_uploaded(
            &mut session,
            &json!({"game":game,"mirror_player":0,"mirror_rivals":"RHAI"}),
        )
        .unwrap();
        let frame = session.state();
        let row = &frame["players"][1];
        assert_eq!(row["cities"], 10);
        assert_eq!(row["yields"]["production"], 161.7);
        assert_eq!(row["unit_count"], 29);
        assert_eq!(row["avg_housing_surplus"], 1.5);
        assert_eq!(row["met"], before["players"][1]["met"]);
        assert_eq!(frame["start_era"], "ancient");
        if row["met"] == false {
            assert!(row["odds_handicap_elo"].is_null() && row["game_elo"].is_null());
            assert!(row["odds_now"].is_null() && row["odds_prior_elo"].is_null());
        }
        assert!(row["units"].is_null());
        assert_ne!(row["ai_plan"], "ignored");
        for key in ["map", "cities", "units", "visible"] {
            assert_eq!(frame[key], before[key]);
        }
        let mut bytes = Vec::new();
        assert!(save(&session, &mut bytes));
        game = serde_json::from_slice::<Value>(&bytes).unwrap()["game"].take();
    }
    load_uploaded(&mut session, &json!({"game":game})).unwrap();
    assert!(session.mirror_standings().is_none());
    assert!(session.state()["players"][1]["mirror_standing"].is_null());
}

fn watched_after(turns: u32) -> Session {
    let mut session = Session::new(Params {
        spectate: true,
        ..params()
    });
    session.autoplay(turns);
    session
}

/// The figure a row of the standings shows for each box, by the box's name.
const SHOWN: [(&str, &[&str]); 18] = [
    ("cities", &["cities"]),
    ("loyalty", &["avg_loyalty_per_turn"]),
    ("population", &["population"]),
    ("housing", &["avg_housing_surplus"]),
    ("food", &["avg_food_surplus"]),
    ("p10_happiness", &["p10_amenity_surplus"]),
    ("happiness", &["avg_amenity_surplus"]),
    ("production", &["production_base"]),
    ("production_effective", &["production_effective"]),
    ("science", &["yields", "science"]),
    ("culture", &["yields", "culture"]),
    ("faith", &["yields", "faith"]),
    ("tourism", &["tourism_per_turn"]),
    ("gold", &["gold_per_turn"]),
    ("units", &["unit_count"]),
    ("suzerain", &["suzerain_count"]),
    ("wonders", &["wonder_count"]),
    ("score", &["score"]),
];

#[test]
fn every_box_of_the_standings_tells_what_makes_its_figure() {
    let session = watched_after(60);
    let players = session.state()["players"].clone();
    for pid in 0..2 {
        let told = stat_sources(&session, &format!("/stat-sources?player={pid}"));
        assert_eq!(told["known"], true);
        assert_eq!(told["turn"], session.game.turn);
        for (key, path) in SHOWN {
            let stat = &told["stats"][key];
            let shown = path.iter().fold(&players[pid], |row, step| &row[*step]);
            let (shown, total) = (shown.as_f64().unwrap(), stat["total"].as_f64().unwrap());
            assert!((shown - total).abs() < 0.051, "{key}: {shown} and {total}");
            // As printed, to the tenth, the lines are the whole of it.
            let lines = stat["lines"].as_array().unwrap();
            let tenths = |value: &Value| (value["amount"].as_f64().unwrap() * 10.0).round() as i64;
            let sum: i64 = lines.iter().map(tenths).sum();
            assert!(lines.len() <= STAT_LINES, "{key}: {}", lines.len());
            if !lines.is_empty() {
                assert_eq!(sum, (total * 10.0).round() as i64, "{key}: {lines:?}");
            }
        }
        assert!(told["stats"]["military"]["total"].as_f64().unwrap() > 0.0);
    }

    let city = session.game.player_city_ids(0)[0];
    let told = stat_sources(&session, &format!("/stat-sources?player=0&city={city}"));
    let cities = session.state()["cities"].clone();
    let row = cities.as_array().unwrap().iter();
    let row = row.clone().find(|row| row["id"] == city).unwrap();
    assert_eq!(told["stats"]["science"]["total"], row["yields"]["science"]);
    assert_eq!(told["stats"]["food"]["total"], row["yields"]["food"]);
    assert_eq!(told["stats"]["production"]["total"], row["production_base"]);
}

#[test]
fn a_seat_is_not_told_what_makes_a_rivals_figures() {
    let mut session = watched_after(60);
    session.set_view_player(Some(0)).unwrap();
    let own = stat_sources(&session, "/stat-sources?player=0");
    assert_eq!(own["known"], true);
    assert!(own["stats"]["science"].is_object());

    let met = session.game.has_met(0, 1);
    let rival = stat_sources(&session, "/stat-sources?player=1");
    assert_eq!(rival["known"], false);
    let told: Vec<&String> = rival["stats"].as_object().unwrap().keys().collect();
    assert_eq!(told, if met { vec!["score"] } else { vec![] });
    let row = &session.state()["players"][1];
    assert!(row["production_base"].is_null() && row["production_effective"].is_null());

    let city = session.game.player_city_ids(1)[0];
    let inside = stat_sources(&session, &format!("/stat-sources?player=1&city={city}"));
    if inside["known"] == false {
        assert!(inside["stats"].as_object().unwrap().is_empty());
    }
    for wrong in ["", "?player=99", "?player=x", "?player=0&city=99999"] {
        let answer = stat_sources(&session, &format!("/stat-sources{wrong}"));
        assert!(answer["error"].is_string(), "{wrong}: {answer}");
    }
}

#[test]
fn a_long_box_tells_its_smallest_lines_together() {
    let line = |at: usize| StatLine {
        label: format!("line {at}"),
        count: at % 3,
        amount: at as f64 + 0.25,
    };
    let lines: Vec<StatLine> = (1..=20).map(line).collect();
    let sources = StatSources {
        total: lines.iter().map(|line| line.amount).sum(),
        lines,
        ..StatSources::default()
    };
    let told = stat_box(sources, "smaller sources");
    let lines = told["lines"].as_array().unwrap();
    assert_eq!(lines.len(), STAT_LINES);
    assert_eq!(lines[STAT_LINES - 1]["label"], "7 smaller sources");
    let sum: f64 = lines
        .iter()
        .map(|line| line["amount"].as_f64().unwrap())
        .sum();
    assert!((sum - 215.0).abs() < 1e-6, "{sum}");
}
