//! What World Rankings tells of a rival's Culture Victory.

use super::*;

/// Three majors with a city each, and the tourists each has made.
fn tourists(made: [f64; 3]) -> Game {
    let mut game = Game::new_full(3, 40, 26, 271_828, 250, 0, false);
    for (pid, made) in made.into_iter().enumerate() {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|id| game.units[id].kind == "settler")
            .unwrap();
        let pos = game.units[&settler].pos;
        game.found_city_for(pid, pos, None);
        game.players[pid].culture_lifetime = made * 100.0;
        game.players[pid].met.clear();
    }
    game.board_written();
    game
}

#[test]
fn an_unmet_civilizations_tourists_count_toward_a_met_rivals_need() {
    let mut game = tourists([3.0, 5.0, 40.0]);
    game.record_contact(0, 1);
    assert!(!game.has_met(0, 2));
    assert_eq!(game.culture_visitors_needed(1), 41);
    let view = game.player_decision_view(0);
    assert_eq!(view.culture_visitors_needed(1), 41);
    assert_eq!(view.victory_races(1, 0).culture_target, 41);
    // The one we have not met shows nothing, and neither does a second look.
    assert_eq!(view.observed_culture_target(2), None);
    assert_eq!(view.player_decision_view(0).culture_visitors_needed(1), 41);
}

#[test]
fn our_own_tourists_abroad_do_not_raise_a_rivals_need() {
    let mut game = tourists([50.0, 5.0, 4.0]);
    for rival in [1, 2] {
        game.record_contact(0, rival);
    }
    let need = game.culture_visitors_needed(1);
    // Enough Tourism against us that some of our tourists visit it.
    let visitor = game.tourism_per_visitor();
    game.players[1].tourism_pressure.insert(0, 20.0 * visitor);
    game.board_written();
    let fewer = game.culture_visitors_needed(1);
    assert!(fewer < need, "{fewer} of {need}");
    assert_eq!(
        game.player_decision_view(0).culture_visitors_needed(1),
        fewer
    );
}
