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
#[test]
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
#[test]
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
#[test]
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

/// A board laid from a host's export takes from the pieces of others only whom they have
/// met: the same players as where their sight is worked out in full, and none of the ground.
#[test]
fn a_host_board_learns_whom_the_others_met_and_no_more() {
    let mut met_early = 0;
    for seed in 0..12 {
        let lay = |hold: bool| {
            let mut game = Game::new_full(5, 26, 18, 41_300 + seed, 60, 3, true);
            for uid in game.units.keys().copied().collect::<Vec<_>>() {
                game.remove_unit(uid);
            }
            for player in game.players.iter_mut() {
                player.met.clear();
                player.explored = Default::default();
            }
            game.hold_the_memory(hold);
            let tiles: Vec<Pos> = game.map.tiles.keys().copied().collect();
            let mut roll = 7_919 * (seed + 1);
            for piece in 0..45 {
                roll = (roll * 1_103_515_245 + 12_345) % (1 << 31);
                let pos = tiles[(roll / 8) as usize % tiles.len()];
                let owner = piece % game.players.len();
                let dry = !game.rules.is_water(&game.map.tiles[&pos]);
                if piece % 3 == 0 && dry && game.city_at(pos).is_none() {
                    game.place_city(owner, pos, None);
                } else {
                    game.spawn_unit(["warrior", "scout"][piece % 2], owner, pos);
                }
            }
            game
        };
        let (whole, host) = (lay(false), lay(true));
        for (seen, told) in whole.players.iter().zip(host.players.iter()) {
            assert_eq!(seen.met, told.met, "seed {seed}, player {}", seen.id);
            assert_eq!(seen.envoys, told.envoys, "seed {seed}, player {}", seen.id);
            let ours = seen.id == MIRRORED_SEAT;
            assert_eq!(told.explored.is_empty(), !ours, "player {}", seen.id);
            assert!(!ours || seen.explored == told.explored);
            met_early += seen.met.len();
        }
    }
    assert!(met_early > 100, "only {met_early} meetings");
}
