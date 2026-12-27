//! Kupe opens at sea, and the computer brings him ashore.

use super::*;
use crate::setup::MapScript;

fn game(civs: &[&str], seed: u64) -> Game {
    let mut options = GameOptions::new(civs.len(), 74, 46, seed, 100, 6);
    options.map_script = MapScript::Continents;
    options.civs = civs.iter().map(|civ| civ.to_string()).collect();
    Game::new_with(options)
}

#[cfg(any())]
fn kupe_opens_on_the_ocean_and_everyone_else_on_land() {
    for seed in 0..4 {
        let game = game(&["Rome", "Maori", "Egypt", "Aztec"], 7_100 + seed);
        let settler = |seat: usize| {
            let mut own = game.units.values().filter(|unit| unit.owner == seat);
            own.find(|unit| unit.kind == "settler").unwrap().pos
        };
        for seat in 0..4 {
            let tile = &game.map.tiles[&settler(seat)];
            assert_eq!(
                tile.terrain == "ocean",
                seat == 1,
                "seed {seed} seat {seat}"
            );
        }
        // The water about him is open, and his Toa's forerunner is beside him.
        let start = settler(1);
        let mut near = game.map.disk(start, 3).into_iter();
        assert!(near.all(|plot| game
            .map
            .get(plot)
            .is_none_or(|tile| tile.terrain == "ocean")));
        let mut own = game.units.values().filter(|unit| unit.owner == 1);
        assert!(own.any(|unit| unit.kind == "warrior" && game.map.distance(unit.pos, start) == 1));
    }
}

/// The computer player finds land and founds there.
#[cfg(any())]
fn a_computer_player_brings_kupe_ashore() {
    use crate::ai::{run_game_observed, AdvancedAi};
    let mut founded = Vec::new();
    for seed in 0..4 {
        let mut game = game(&["Rome", "Maori", "Egypt", "Aztec"], 7_200 + seed);
        game.max_turns = 25;
        let mut players = AdvancedAi::fleet(&game);
        let mut ashore = None;
        run_game_observed(&mut game, &mut players, |game| {
            if ashore.is_none() && game.cities.values().any(|city| city.owner == 1) {
                ashore = Some(game.turn);
            }
        });
        founded.push(ashore);
    }
    println!("Kupe's capital, by turn: {founded:?}");
    assert!(founded.iter().all(Option::is_some), "{founded:?}");
}
