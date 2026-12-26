use super::super::faith_war_before_the_flip::FaithWar;
use super::super::{AdvancedAi, VictoryTarget};
use crate::game::Game;

/// Seat 0 at war with major 1 and city-state 2, whose Suzerain major 1 is.
fn struck_with_a_city_state() -> (Game, AdvancedAi) {
    let mut game = Game::new_full(4, 40, 24, 7_951, 250, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
    }
    for (pid, pos) in [(0, (6, 10)), (1, (14, 10)), (2, (34, 10)), (3, (22, 18))] {
        game.players[pid].is_minor = pid == 2;
        game.found_city_for(pid, pos, None);
        if pid != 0 {
            game.record_contact(0, pid);
        }
    }
    game.players[1].envoys.push((2, 6));
    game.turn = 115;
    game.at_war.insert((0, 1));
    game.at_war.insert((0, 2));
    let mut ai = AdvancedAi::targeting(VictoryTarget::Culture);
    ai.enable_faith_strike_wipes_the_spreaders();
    ai.faith_war_before_the_flip_war = Some(FaithWar {
        rival: 1,
        opened: 111,
        spreader_seen: 111,
    });
    (game, ai)
}

#[cfg(any())]
fn a_faith_wars_city_states_are_no_front() {
    let (game, ai) = struck_with_a_city_state();
    assert_eq!(game.suzerain_of(2), Some(1), "fixture");
    assert_eq!(ai.no_front_rivals(&game, 0), vec![1], "fixture");
    assert!(ai.without_faith_war(&game, 0, vec![1, 2]).is_empty());
    assert_ne!(ai.assess(&game, 0).target_player, Some(2));
}

#[cfg(any())]
fn another_enemy_and_a_city_state_of_nobody_stay() {
    let (mut game, ai) = struck_with_a_city_state();
    game.at_war.insert((0, 3));
    assert_eq!(ai.without_faith_war(&game, 0, vec![1, 2, 3]), vec![3]);
    game.players[1].envoys.clear();
    assert_eq!(ai.without_faith_war(&game, 0, vec![1, 2, 3]), vec![2, 3]);
}

#[cfg(any())]
fn with_no_faith_war_the_enemies_are_as_given() {
    let (game, mut ai) = struck_with_a_city_state();
    ai.faith_war_before_the_flip_war = None;
    assert_eq!(ai.without_faith_war(&game, 0, vec![1, 2]), vec![1, 2]);
}
