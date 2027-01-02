use super::*;
use crate::ai::{AdvancedAi, Ai};

fn save(game: &Game) -> String {
    let value = crate::protocol::save_value(game).expect("a game can be saved");
    value.to_string()
}

/// Two players and a city-state on a small map.
fn game() -> Game {
    Game::new(2, 26, 16, 20_270_101, 200, 1)
}

fn round(game: &mut Game, seats: &mut [AdvancedAi]) {
    let turn = game.turn;
    while game.turn == turn && !game.is_finished() {
        let seat = game.current;
        seats[seat].take_turn(game, seat);
    }
}

#[test]
fn a_kept_game_is_the_game_and_plays_on_as_it_did() {
    let mut game = game();
    let seat = |_| AdvancedAi::new();
    let mut seats: Vec<AdvancedAi> = (0..game.players.len()).map(seat).collect();
    let mut kept: Vec<(KeptGame, String)> = Vec::new();
    let mut copy = None;
    for turn in 0..30 {
        if turn == 12 {
            copy = Some(game.clone());
        }
        let before = kept.last().map(|(before, _)| before);
        kept.push((KeptGame::of(&game, before), save(&game)));
        round(&mut game, &mut seats);
    }
    for (kept, save_then) in &kept {
        assert!(save(&kept.game()) == *save_then);
    }
    // Played on from the middle by agents that have just sat down, the kept
    // game and a plain copy of it are one game.
    let (half, then) = &kept[12];
    let mut from_kept = half.game();
    let mut copy = copy.expect("the twelfth turn was played");
    for game in [&mut from_kept, &mut copy] {
        let mut seats: Vec<AdvancedAi> = (0..game.players.len()).map(seat).collect();
        for _ in 0..8 {
            round(game, &mut seats);
        }
    }
    assert!(save(&from_kept) == save(&copy));
    // And the turns kept are as they were.
    assert!(save(&half.game()) == *then);
}
