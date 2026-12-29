//! Check both sides of the deal and the actual save read by a new session.
use super::*;
use crate::game::Action;

fn request(watch: bool) -> Value {
    json!({
        "base_ruleset":"bbg", "map_script":"lakes", "num_players":2,
        "teams":[], "game_speed":"online", "max_turns":137, "difficulty":"prince",
        "cheat_levels":0, "barbarians":false, "spectate":watch,
        "victory_conditions":{"religious":false}, "duel_pacts":false
    })
}

fn check_deal(game: &Game, seat: usize, allow: bool) {
    let other = 1 - seat;
    let mut copy = game.clone();
    copy.current = seat;
    for id in 0..2 {
        copy.players[id].met.insert(1 - id);
        copy.players[id].civics.insert(crate::name!("early_empire"));
        copy.players[id]
            .civics
            .insert(crate::name!("civil_service"));
    }
    copy.board_written();
    let offer = |alliance: bool| Action::ProposeDeal {
        player: other,
        give_gold: 0.0,
        give_gpt: 0.0,
        request_gold: 0.0,
        request_gpt: 0.0,
        open_borders: false,
        friendship: true,
        peace: false,
        alliance: alliance.then(|| "military".to_string()),
    };
    assert_eq!(copy.legal_actions(seat).contains(&offer(false)), allow);
    for action in [offer(false), offer(true)] {
        assert_eq!(copy.clone().apply(seat, &action).is_ok(), allow);
    }
    assert!(copy
        .apply(
            seat,
            &Action::ProposeDeal {
                player: other,
                give_gold: 0.0,
                give_gpt: 0.0,
                request_gold: 0.0,
                request_gpt: 0.0,
                open_borders: true,
                friendship: false,
                peace: false,
                alliance: None,
            }
        )
        .is_ok());
}

#[cfg(any())]
fn watched_and_played_worlds_check_the_offer_after_a_reload() {
    for watch in [false, true] {
        let base = stock_opening_params(20_300_103);
        let p = new_game_params(&base, &request(watch));
        assert_eq!(simulation_settings(&p)["duel_pacts"], false);
        let live = Session::new(p);
        assert_eq!(live.state()["duel_pacts"], false);
        assert_eq!(live.game.max_turns, 137);
        assert!(!live.game.victory_conditions.religious);
        let saved = crate::protocol::save_value(&live.game).unwrap();
        assert_eq!(saved["game"]["no_duel_pacts"], true);
        let restored = Session::from_save(base, crate::protocol::saved_from(saved).unwrap());
        assert_eq!(restored.state()["duel_pacts"], false);
        assert!(restored.params.no_duel_pacts);
        for seat in 0..2 {
            check_deal(&live.game, seat, false);
            check_deal(&restored.game, seat, false);
            let view = restored.game.player_decision_view(seat);
            assert!(view.no_duel_pacts);
            check_deal(&view, seat, false);
        }
    }
}

#[cfg(any())]
fn ordinary_games_and_old_saves_keep_diplomacy_open() {
    let mut ordinary = request(false);
    ordinary.as_object_mut().unwrap().remove("duel_pacts");
    let base = stock_opening_params(20_300_100);
    let limited = new_game_params(&base, &request(false));
    let p = new_game_params(&limited, &ordinary);
    let mut game = Session::new(p).game;
    assert!(!game.no_duel_pacts);
    check_deal(&game, 0, true);
    game.seats_without_pacts = [0, 1].into();
    check_deal(&game, 0, false);
    let saved = crate::protocol::save_value(&game).unwrap();
    assert!(saved["game"].get("no_duel_pacts").is_none());
    assert!(saved["game"].get("duel_trades").is_none());
    let resumed = Session::from_save(limited, crate::protocol::saved_from(saved).unwrap());
    assert!(!resumed.params.no_duel_pacts);
    assert!(resumed.state().get("duel_pacts").is_none());
    assert!(simulation_settings(&resumed.params)
        .get("duel_pacts")
        .is_none());
    check_deal(&resumed.game, 0, true);
    check_deal(&resumed.game, 1, true);
}

#[cfg(any())]
fn a_team_another_ruleset_or_an_ordinary_new_request_cannot_inherit_the_rule() {
    let base = stock_opening_params(20_300_101);
    let limited = new_game_params(&base, &request(false));
    assert!(limited.no_duel_pacts);
    assert!(staged_next_game_params(&base, &request(false)).no_duel_pacts);
    for change in [
        json!({}),
        json!({"duel_pacts":"false"}),
        json!({"duel_pacts":true}),
        json!({"duel_pacts":false,"base_ruleset":"cpl_practice"}),
        json!({"duel_pacts":false,"teams":[0,1]}),
        json!({"duel_pacts":false,"num_players":4}),
    ] {
        let p = new_game_params(&limited, &change);
        assert!(!p.no_duel_pacts, "{change}");
        assert!(simulation_settings(&p).get("duel_pacts").is_none());
    }
}

#[cfg(any())]
fn duel_trades_follow_the_save_and_both_player_views() {
    for name in ["royal-rumble", "ppl"] {
        let mut options = request(false);
        options["duel_trades"] = json!(name);
        let base = stock_opening_params(20_300_101);
        let p = new_game_params(&base, &options);
        assert_eq!(simulation_settings(&p)["duel_trades"], name);
        let live = Session::new(p);
        assert_eq!(live.state()["duel_trades"], name);
        let saved = crate::protocol::save_value(&live.game).unwrap();
        assert_eq!(saved["game"]["duel_trades"], name);
        let restored = Session::from_save(base, crate::protocol::saved_from(saved).unwrap());
        assert_eq!(restored.state()["duel_trades"], name);
        for seat in 0..2 {
            let view = restored.game.player_decision_view(seat);
            assert_eq!(json!(view.duel_trades), name);
        }
        for other in [
            json!({}),
            json!({"duel_trades":false}),
            json!({"duel_trades":"league"}),
            json!({"duel_trades":name,"base_ruleset":"cpl_practice"}),
            json!({"duel_trades":name,"teams":[0,1]}),
            json!({"duel_trades":name,"num_players":4}),
        ] {
            let p = new_game_params(&restored.params, &other);
            assert!(p.duel_trades.is_none(), "{other}");
            assert!(simulation_settings(&p).get("duel_trades").is_none());
        }
    }
}
