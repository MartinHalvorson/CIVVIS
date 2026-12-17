use super::super::faith_war_before_the_flip::FaithWar;
use super::super::AdvancedAi;
use crate::game::Game;

/// Three majors in contact, each with a capital; seat 0 is at war with
/// major 1, the faith war's rival.
fn faith_war_on_one() -> (Game, AdvancedAi) {
    let mut game = Game::new_full(3, 24, 16, 7_941, 300, 0, false);
    for pid in 0..3 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .expect("every major starts with a settler");
        game.found_city_for(pid, game.units[&settler].pos, None);
        game.remove_unit(settler);
    }
    for pid in 0..3 {
        for other in pid + 1..3 {
            game.record_contact(pid, other);
        }
    }
    game.turn = 90;
    game.at_war.insert((0, 1));
    let mut ai = AdvancedAi::new();
    ai.faith_war_before_the_flip_war = Some(FaithWar {
        rival: 1,
        opened: 88,
        spreader_seen: 88,
    });
    (game, ai)
}
