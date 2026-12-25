//! Kupe opens at sea.

use super::*;
use crate::game::{Game, GameOptions};

/// A Duel board of open Ocean with land on it wherever `dry` says.
fn sea(dry: impl Fn(i32, i32) -> bool) -> WorldMap {
    let mut wm = WorldMap::new(44, 26);
    for tile in wm.tiles.values_mut() {
        let (column, row) = hex::axial_to_offset(tile.pos.0, tile.pos.1);
        let terrain = if dry(column, row) {
            "grassland"
        } else {
            "ocean"
        };
        tile.terrain = terrain.into();
        tile.feature = None;
        tile.resource = None;
    }
    wm
}

fn at(column: i32, row: i32) -> Pos {
    hex::offset_to_axial(column, row)
}

#[test]
fn a_start_at_sea_is_the_middle_of_the_open_water_farthest_from_everyone() {
    let rows = Rows::of(None);
    // Land but for a lagoon of 9 by 9 and one of 7 by 7.
    let lagoon = |column: i32, row: i32, west: i32, south: i32, size: i32| {
        (west..west + size).contains(&column) && (south..south + size).contains(&row)
    };
    let wm = sea(|column, row| !lagoon(column, row, 4, 8, 9) && !lagoon(column, row, 30, 8, 7));
    // In the first, three plots from the shore every way: the middle 3 by 3.
    // In the second, the middle alone.
    for (start, site) in [(at(2, 20), at(33, 11)), (at(36, 4), at(7, 13))] {
        assert_eq!(at_sea::place(&wm, rows, false, &[start], 1), [site]);
    }
    // A second seat keeps from the first as well.
    let two = at_sea::place(&wm, rows, false, &[at(2, 20)], 2);
    assert_eq!(two[0], at(33, 11));
    assert!(lagoon(
        hex::axial_to_offset(two[1].0, two[1].1).0,
        hex::axial_to_offset(two[1].0, two[1].1).1,
        4,
        8,
        9
    ));
    // Ice on the water is not open water.
    let mut iced = wm.clone();
    iced.tiles.get_mut(&at(33, 11)).unwrap().feature = Some(crate::name!("ice"));
    let site = at_sea::place(&iced, rows, false, &[at(2, 20)], 1)[0];
    assert!(hex::axial_to_offset(site.0, site.1).0 < 13);
}

#[test]
fn a_map_with_too_little_open_sea_has_no_room_for_one() {
    let rows = Rows::of(None);
    let strait = |width: i32| sea(move |column, row| column >= width || !(5..12).contains(&row));
    // Seven rows of 7 give one middle each, and it takes eight.
    assert!(!at_sea::has_room(&strait(7), rows, false, 1));
    assert!(at_sea::has_room(&strait(9), rows, false, 1));
    assert!(!at_sea::has_room(&strait(9), rows, false, 3));
    // A water map asks for one stretch of five.
    assert!(at_sea::has_room(&strait(5), rows, true, 7));
    assert!(!at_sea::has_room(&strait(4), rows, true, 1));
}

fn game(civs: &[&str], seed: u64) -> Game {
    let mut options = GameOptions::new(civs.len(), 74, 46, seed, 100, 6);
    options.map_script = MapScript::Continents;
    options.civs = civs.iter().map(|civ| civ.to_string()).collect();
    Game::new_with(options)
}

#[test]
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
#[test]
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
