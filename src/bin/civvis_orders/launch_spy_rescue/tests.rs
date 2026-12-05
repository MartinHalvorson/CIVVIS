use super::*;
use civvis::mirror::{StateCity, StateMenuItem, StateRival};
use civvis::setup::GameSpeed;
use std::sync::Arc;

fn mali_before_mars() -> (Game, StateSnapshot) {
    let mut game = Game::new_full(6, 24, 18, 61129, 250, 0, false);
    game.difficulty = "deity".to_owned();
    game.game_speed = GameSpeed::Online;
    game.victory_conditions.science = true;
    Arc::make_mut(&mut game.host_observed).insert((4, 4));
    let state = StateSnapshot {
        turn: 169,
        gold: 503,
        spy_capacity: Some(2),
        cities: vec![StateCity {
            id: 100,
            ..Default::default()
        }],
        rivals: vec![StateRival {
            player: 4,
            captives_of_ours: Some(2),
            science_projects: Some(vec![
                "PROJECT_LAUNCH_EARTH_SATELLITE".to_owned(),
                "PROJECT_LAUNCH_MOON_LANDING".to_owned(),
            ]),
            ..Default::default()
        }],
        ..Default::default()
    };
    (game, state)
}

#[test]
fn the_empty_native_network_asks_to_free_a_real_captive_within_post_plan_cash() {
    let (game, state) = mali_before_mars();
    let mut orders = Vec::new();
    assert!(!append(&game, &state, &mut orders, 189.0));
    assert!(orders.is_empty(), "queued spending can use the rescue cash");
    assert!(append(&game, &state, &mut orders, 240.0));
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].kind, "buy");
    assert_eq!(orders[0].subject, Some(4));
    assert_eq!(orders[0].verb.as_deref(), Some("CAPTIVE"));
    assert_eq!(orders[0].pos, Some((90, 0)));
    assert!(!append(&game, &state, &mut orders, 503.0));
    assert_eq!(orders.len(), 1, "an allocated deal is not replaced");
}

#[test]
fn an_agent_in_transit_or_soon_to_finish_makes_a_second_recovery_unnecessary() {
    let (mut game, mut state) = mali_before_mars();
    let mut orders = Vec::new();
    Arc::make_mut(&mut game.host_inbound_spy_posts).insert(90);
    assert!(!append(&game, &state, &mut orders, 503.0));
    Arc::make_mut(&mut game.host_inbound_spy_posts).clear();
    state.cities[0].producing = Some("UNIT_SPY".to_owned());
    state.cities[0].production_turns = 3.0;
    assert!(!append(&game, &state, &mut orders, 503.0));
    state.cities[0].production_turns = 18.0;
    assert!(append(&game, &state, &mut orders, 503.0));
    orders = vec![Order {
        kind: "produce",
        subject: Some(100),
        verb: Some("UNIT_SPY".to_owned()),
        pos: None,
    }];
    state.cities[0].producing = None;
    state.cities[0].buildable = Some(vec![StateMenuItem {
        t: "UNIT_SPY".to_owned(),
        p: 3.0,
        ..Default::default()
    }]);
    assert!(!append(&game, &state, &mut orders, 503.0));
    assert_eq!(orders.len(), 1);
}

#[test]
fn rescue_waits_when_the_race_has_not_started_or_there_is_no_time_left() {
    let (game, mut state) = mali_before_mars();
    let mut orders = Vec::new();
    let projects = state.rivals[0].science_projects.as_mut().unwrap();
    projects.pop();
    assert!(!append(&game, &state, &mut orders, 503.0));
    state.rivals[0].science_projects = Some(vec!["PROJECT_LAUNCH_EXOPLANET_EXPEDITION".to_owned()]);
    state.rivals[0].science_victory_points = 20.0;
    state.rivals[0].science_victory_points_needed = 25.0;
    state.rivals[0].science_victory_points_per_turn = 2.0;
    assert!(!append(&game, &state, &mut orders, 503.0));
    state.rivals[0].science_victory_points = 0.0;
    state.rivals[0].at_war = true;
    assert!(!append(&game, &state, &mut orders, 503.0));
    state.rivals[0].at_war = false;
    state.frame = 1;
    assert!(!append(&game, &state, &mut orders, 503.0));
    state.frame = 0;
    assert!(append(&game, &state, &mut orders, 503.0));
}

#[test]
fn a_recovery_cannot_reopen_a_war_peace_alliance_or_favor_market_session() {
    let (game, state) = mali_before_mars();
    for (kind, subject) in [
        ("war", 4),
        ("peace", 4),
        ("alliance", 2),
        ("favor_market", 2),
    ] {
        let mut existing = vec![Order {
            kind,
            subject: Some(subject),
            verb: None,
            pos: None,
        }];
        assert!(!append(&game, &state, &mut existing, 503.0));
        assert_eq!(existing.len(), 1);
        assert_eq!(existing[0].kind, kind);
    }
}
