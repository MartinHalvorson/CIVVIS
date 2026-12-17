use super::*;
use crate::game::Action;

/// Our capital and player 1's founded capital, every unit removed. Returns
/// the game, our capital's position and the rival capital's position.
fn two_capitals(seed: u64) -> (Game, Pos, Pos) {
    let mut game = Game::new_full(2, 74, 46, seed, 200, 0, false);
    for pid in 0..2 {
        game.current = pid;
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        game.apply(pid, &Action::FoundCity { unit: settler })
            .unwrap();
    }
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.current = 0;
    let ours = game.cities[&game.player_city_ids(0)[0]].pos;
    let theirs = game.cities[&game.player_city_ids(1)[0]].pos;
    (game, ours, theirs)
}

/// A land tile exactly `distance` from `from`, if the map has one.
fn land_at(game: &Game, from: Pos, distance: i32) -> Option<Pos> {
    game.map
        .tiles
        .values()
        .filter(|tile| {
            !game.rules.is_water(tile)
                && game.rules.is_passable(tile)
                && game.wdist(from, tile.pos) == distance
        })
        .map(|tile| tile.pos)
        .min()
}

fn gene_on() -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai
}
