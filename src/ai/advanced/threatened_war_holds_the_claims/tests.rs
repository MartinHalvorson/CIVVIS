use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;

/// Two majors with a capital each, met, no units.
fn board(war: bool) -> Game {
    let mut game = Game::new_full(2, 24, 16, 7_953, 300, 0, false);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
    }
    for pid in 0..2 {
        for unit in game.player_unit_ids(pid) {
            game.remove_unit(unit);
        }
    }
    game.record_contact(0, 1);
    if war {
        game.at_war.insert((0, 1));
    }
    game.turn = 161;
    game.current = 0;
    game
}

fn plan(strategy: GrandStrategy) -> StrategicPlan {
    StrategicPlan {
        strategy,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: 0,
        rush: false,
    }
}

fn holding() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai
}
