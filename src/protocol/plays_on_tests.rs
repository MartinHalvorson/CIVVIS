//! A game brought back from its save goes on as the game it was saved from.

use super::*;
use crate::ai::{AdvancedAi, Ai};
use crate::game::{Action, GameOptions, GAME_MODES};

/// Everybody's turn, once round the table.
fn a_round(game: &mut Game, ais: &mut [AdvancedAi]) {
    let turn = game.turn;
    while game.winner.is_none() && game.turn == turn {
        let seat = game.current;
        ais[seat].take_turn(game, seat);
        if game.winner.is_none() && game.current == seat {
            game.apply(seat, &Action::EndTurn).expect("a turn can end");
        }
    }
}

/// A field left out of the save shows here once the game reads it: the same
/// agents, with all they remember, go on from the world and from its save, and
/// the two are compared whole after every round.
#[cfg(any())]
fn a_reloaded_game_plays_on_as_it_would_have() {
    let mut options = GameOptions::new(4, 44, 28, 20_261_227, 120, 4);
    options.difficulty = "deity".into();
    options.game_modes = GAME_MODES.iter().map(|mode| mode.to_string()).collect();
    let mut game = Game::new_with(options);
    let mut ais = AdvancedAi::fleet(&game);
    for saved_on in [25, 60] {
        while game.turn < saved_on {
            a_round(&mut game, &mut ais);
        }
        let mut back = game_from_save(save_value(&game).expect("it is written")).expect("it loads");
        let mut others = ais.clone();
        for _ in 0..4 {
            a_round(&mut game, &mut ais);
            a_round(&mut back, &mut others);
            let (was, is) = (save_value(&game).unwrap(), save_value(&back).unwrap());
            let differs: Vec<&String> = was["game"]
                .as_object()
                .unwrap()
                .iter()
                .filter(|(field, value)| is["game"].get(field) != Some(value))
                .map(|(field, _)| field)
                .collect();
            assert!(
                differs.is_empty() && was == is,
                "saved on turn {saved_on}, another game by turn {}: {differs:?}",
                game.turn
            );
        }
    }
}
