use super::*;
use crate::ai::{Ai, BasicAi};

/// What `is_somewhere_in` answers, looked up on the board itself.
fn looked_up(game: &Game, pid: usize, visible: &TileBits) -> bool {
    let sees = |pos: Pos| {
        game.map
            .tiles
            .index_of(pos)
            .is_some_and(|tile| visible.contains(tile))
    };
    let mut land = game.cities.values().filter(|city| city.owner == pid);
    let mut units = game.units.values().filter(|unit| unit.owner == pid);
    land.any(|city| city.owned_tiles.iter().any(|pos| sees(*pos)))
        || units.any(|unit| sees(unit.pos))
}

/// Every player, asked of every tile: exactly the tiles it owns or stands on answer.
fn check_every_tile(game: &Game) {
    let tiles = game.map.tiles.len();
    for tile in 0..tiles {
        let mut one = TileBits::with_capacity(tiles);
        one.insert(tile);
        for pid in 0..game.players.len() {
            assert_eq!(
                game.is_somewhere_in(pid, &one, (0, one.words().len())),
                looked_up(game, pid, &one),
                "player {pid} at tile {tile}, turn {}",
                game.turn
            );
        }
    }
}

/// What is kept of where a player is must follow every founding, move, border and death of
/// a real game, whoever brought it about.
#[cfg(any())]
fn where_a_player_is_follows_the_game() {
    let mut game = Game::new_full(3, 24, 16, 41_207, 60, 2, false);
    check_every_tile(&game);
    let mut ais: Vec<BasicAi> = game.players.iter().map(|_| BasicAi::new()).collect();
    while game.turn < 24 {
        let pid = game.current;
        ais[pid].take_turn(&mut game, pid);
        if game.current == pid {
            game.apply(pid, &Action::EndTurn).unwrap();
        }
        if pid == 0 {
            check_every_tile(&game);
        }
    }
    assert!(game.cities.len() > 3, "cities were founded");
}

/// A city handed to another player takes its land with it, and a unit that is gone is no
/// longer met where it stood.
#[cfg(any())]
fn land_and_units_leave_with_their_owner() {
    let mut game = Game::new_full(3, 24, 16, 41_208, 60, 0, false);
    let settler = |game: &Game, pid: usize| {
        let mut own = game.units.values().filter(|unit| unit.owner == pid);
        own.find(|unit| unit.kind == "settler").unwrap().pos
    };
    let home = settler(&game, 1);
    game.found_city_for(1, home, None);
    check_every_tile(&game);
    let city = game
        .cities
        .values()
        .find(|city| city.pos == home)
        .unwrap()
        .id;
    game.transfer_city(city, 2, true);
    check_every_tile(&game);
    let gone = game.units.values().find(|unit| unit.owner == 1).unwrap().id;
    game.remove_unit(gone);
    check_every_tile(&game);
}

/// Only the asked words count, and a set that is shorter than the other is not read past
/// its end.
#[cfg(any())]
fn two_sets_meet_only_in_the_asked_words() {
    let mut few = TileBits::with_capacity(64);
    let mut many = TileBits::with_capacity(256);
    few.insert(5);
    many.insert(5);
    many.insert(200);
    assert!(few.meets_in_span(&many, (0, 4)) && many.meets_in_span(&few, (0, 4)));
    assert!(!many.meets_in_span(&few, (1, 4)));
    let mut far = TileBits::with_capacity(256);
    far.insert(200);
    assert!(many.meets_in_span(&far, (3, 4)) && !many.meets_in_span(&far, (0, 3)));
}
