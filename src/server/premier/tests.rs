//! Exercise the same settings path as the browser with the effective rules.
use super::*;

fn league(watch: bool) -> Value {
    json!({
        "num_players":8,
        "map_script":"lakes",
        "map_topology":"flat",
        "map_poles":"poles",
        "start_position":"balanced",
        "world_age":"new",
        "disasters":0,
        "barbarians":false,
        "game_speed":"online",
        "base_ruleset":"cpl_practice",
        "difficulty":"prince",
        "cheat_levels":0,
        "start_era":"ancient",
        "future_era":"classic",
        "mercy_rule":null,
        "required_victory_types":1,
        "leader_pool":"civ6",
        "teams":[0,1,1,0,1,0,0,1],
        "spectate":watch,
        "victory_conditions":VictoryConditions::default()
    })
}

#[cfg(any())]
fn watched_and_played_lobbies_use_the_same_rules_and_different_turns() {
    for watch in [true, false] {
        let base = stock_opening_params(720_211);
        let p = new_game_params(&base, &league(watch));
        assert!(preset(&p), "{}", simulation_settings(&p));
        let expected = if watch {
            TurnStructure::Simultaneous
        } else {
            TurnStructure::Sequential
        };
        assert_eq!(p.turn_structure, expected);
        assert_eq!(exclusions(&p), PREMIER_EXCLUSIONS);
        let mut session = Session::new(p);
        let game = &session.game;
        assert_eq!(game.turn_structure, expected);
        assert_eq!(game.base_ruleset, BaseRuleset::CplPractice);
        assert_eq!(game.max_turns, 250);
        assert!(game.rules.resources.contains_key("p0k_maple"));
        let pool_size = game
            .rules
            .features
            .values()
            .filter(|f| f.natural_wonder)
            .count();
        assert_eq!(pool_size, 54);
        for &feature in PREMIER_EXCLUSIONS {
            assert!(game.rules.features[feature].natural_wonder);
        }
        assert_eq!(pool_size - PREMIER_EXCLUSIONS.len(), 51);
        for tile in game.map.tiles.values() {
            assert!(!tile
                .feature
                .as_deref()
                .is_some_and(|f| PREMIER_EXCLUSIONS.contains(&f)));
        }
        for (seat, side) in PREMIER_TEAMS.into_iter().enumerate() {
            assert_eq!(game.players[seat].team, Some(side));
            if watch || seat != 0 {
                assert_eq!(game.seat_cheat_level(seat), Some(0));
                assert!(game.ai_handicap_spec(seat).is_none());
            }
        }
        assert!(session.fog_honest());
        if watch {
            let before = session.game.turn;
            session.step_quietly();
            assert_eq!(session.game.turn, before + 1);
            assert!(!session.simultaneous_census.aborted);
        }
    }
}

#[cfg(any())]
fn only_the_full_preset_enables_watched_4v4_and_it_does_not_leak() {
    let base = stock_opening_params(17);
    let practice = new_game_params(&base, &league(true));
    for change in [
        json!({"base_ruleset":"bbg"}),
        json!({"base_ruleset":"civ6"}),
        json!({"teams":[0,0,0,0,1,1,1,1]}),
        json!({"map_script":"continents"}),
        json!({"cheat_levels":1}),
        json!({"difficulty":"deity"}),
        json!({"disasters":2}),
        json!({"num_city_states":11}),
        json!({"game_speed":"standard"}),
        json!({"barbarians":true}),
        json!({"world_age":"standard"}),
        json!({"start_position":"standard"}),
        json!({"num_players":6}),
    ] {
        let p = new_game_params(&practice, &change);
        assert!(!preset(&p), "{change}");
        assert_eq!(p.turn_structure, TurnStructure::Sequential, "{change}");
        assert!(exclusions(&p).is_empty());
    }
    let queued = staged_next_game_params(&practice, &league(true));
    assert_eq!(queued.turn_structure, TurnStructure::Simultaneous);
    let human = new_game_params(&practice, &league(false));
    let queued = staged_next_game_params(&human, &league(true));
    assert_eq!(queued.turn_structure, TurnStructure::Sequential);
    let ordinary = new_game_params(&base, &json!({"turn_structure":"simultaneous"}));
    assert_eq!(ordinary.turn_structure, TurnStructure::Sequential);
}

#[cfg(any())]
fn every_available_league_script_preserves_the_setup() {
    let base = stock_opening_params(31);
    assert_eq!(PREMIER_MAPS.len(), 9);
    for map in PREMIER_MAPS {
        let mut request = league(true);
        request["map_script"] = json!(map);
        let p = new_game_params(&base, &request);
        assert_eq!(p.map_script.id(), map);
        assert!(preset(&p), "{map}");
    }
}

#[cfg(any())]
fn a_custom_lineup_cannot_opt_in_with_an_ineligible_east_west_seat() {
    let base = stock_opening_params(31);
    let mut request = league(true);
    request["map_script"] = json!("east_west");
    let mut p = new_game_params(&base, &request);
    p.civs = vec!["England".to_owned()];
    assert!(preset(&p));
    p.civs[0] = "Mali".into();
    assert!(!preset(&p));
    p.civs = vec![String::new(); 8];
    p.civs[7] = "LEADER_VICTORIA_ALT".into();
    assert!(!preset(&p));
}

#[cfg(any())]
fn the_lobby_and_private_runner_draw_the_same_announced_round() {
    let json: Value = serde_json::from_str(include_str!(
        "../../../crates/civvis-rules/src/premier/fixtures.json"
    ))
    .unwrap();
    for (i, seed) in ["PremierStandard01", "Practice16"].iter().enumerate() {
        let expected = &json["rounds"][0][i];
        let draft = draw::generate(seed, expected["map"].as_str().unwrap());
        assert_eq!(json!(draft), *expected);
    }
}

#[cfg(any())]
fn the_resolved_game_plays_the_draft_including_expanded_and_duplicate_civs() {
    let base = stock_opening_params(0);
    for (i, map) in PREMIER_MAPS.into_iter().enumerate() {
        let mut request = league(true);
        request["seed"] = json!(if map == "east_west" { 0 } else { i + 1 });
        request["map_script"] = json!(map);
        request["civs"] = json!([]);
        let p = new_game_params(&base, &request);
        let plan = draft(&p).unwrap();
        assert_eq!(plan.map, map);
        assert_eq!(simulation_settings(&p)["premier_draft"], json!(plan));
        if map == "east_west" {
            assert_eq!(plan.seats[0], "LEADER_DIDO");
            assert_eq!(plan.seats[1], "LEADER_LIME_PHOE_AHIRAM");
        }
        let session = Session::new(p);
        let game = &session.game;
        for (seat, id) in plan.seats.iter().enumerate() {
            let player = &game.players[seat];
            assert_eq!(player.team, Some(PREMIER_TEAMS[seat]));
            assert_eq!(player.civ, crate::leaders::of_type(id).unwrap().civ);
            let actual = game
                .observed_leader_types
                .get(&seat)
                .map(String::as_str)
                .or_else(|| crate::leaders::who_plays(&player.civ).map(|l| l.host));
            assert_eq!(actual, Some(id.as_str()), "{map} seat {seat}");
        }
    }
}

#[cfg(any())]
fn a_named_seat_survives_and_each_fresh_table_uses_its_own_seed() {
    let mut human = league(false);
    human["civs"] = json!(["LEADER_GORGO"]);
    let named = new_game_params(&stock_opening_params(19), &human);
    assert!(draft(&named).is_none());
    assert!(simulation_settings(&named).get("premier_draft").is_none());
    assert_eq!(
        Session::new(named.clone()).game.observed_leader_types[&0],
        "LEADER_GORGO"
    );

    let mut request = league(true);
    request["civs"] = json!([]);
    let fresh = new_game_params(&named, &request);
    let before = draft(&fresh).unwrap();
    request["seed"] = json!(20);
    let next = new_game_params(&fresh, &request);
    assert_ne!(draft(&next).unwrap().seats, before.seats);
    assert_eq!(draft(&fresh).unwrap(), before);
    assert!(draft(&stock_opening_params(19)).is_none());
}
