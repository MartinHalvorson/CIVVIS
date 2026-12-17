use super::super::{AdvancedAi, VictoryTarget};
use crate::game::Game;

/// Seat 0 and major 1 at peace, each with a capital; player 2 a city-state
/// with a city, at war with seat 0.
fn city_state_war() -> Game {
    let mut game = Game::new_full(3, 24, 16, 7_971, 300, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every seat starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    game.players[2].is_minor = true;
    for pid in 0..3 {
        for other in pid + 1..3 {
            game.record_contact(pid, other);
        }
    }
    game.turn = 90;
    game.at_war.insert((0, 2));
    game
}
