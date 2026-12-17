//! Focused tests for `city-state-before-the-first-capital`.
//!
//! The seat is built the way the live Domination seat runs the opening: the
//! armed `early-conquest-opening`, `conquest-opening-stays-near`,
//! `early-conquest-stands-down`, `declaration-needs-production-parity`,
//! `domination-ignores-city-states` and `first-capital-before-the-walls`, on
//! Online speed, with or without this gene.

use super::super::city_state_harvest::HarvestTarget;
use super::super::early_conquest::{CONQUEST_ASSEMBLY_SHARE, CONQUEST_MIN_PREPARATION_TURNS};
use super::super::objective_board::ObjectiveKey;
use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::game::Game;
use crate::name;
use std::sync::Arc;

fn at(col: i32, row: i32) -> Pos {
    (col, row)
}

/// Seat 0 holds its capital at (6, 12) and a second city at (6, 18). Major 1
/// stands 24 tiles east (past the capital opening's twenty). City-state 2's
/// city is 8 tiles out, city-state 3's 11, both behind Ancient Walls, met and
/// charted. Online speed, turn 30, every starting unit cleared.
fn fixture() -> (Game, u32, u32) {
    fixture_at(at(30, 12), at(14, 12), at(17, 12))
}

/// [`fixture`] with major 1's capital and the two city-states' cities on
/// the tiles named.
fn fixture_at(rival: Pos, near: Pos, far: Pos) -> (Game, u32, u32) {
    let mut game = Game::new_full(4, 60, 30, 5_051_001, 1_000, 0, false);
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    game.barb_camps.clear();
    game.barb_naval_camps.clear();
    for tile in game.map.tiles.values_mut() {
        tile.terrain = name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
    }
    for pos in [at(6, 12), at(6, 18), rival, near, far] {
        assert!(game.map.tiles.contains_key(&pos), "{pos:?} is on the map");
    }
    game.found_city_for(0, at(6, 12), None);
    game.found_city_for(0, at(6, 18), None);
    game.found_city_for(1, rival, None);
    let near = game.found_city_for(2, near, None);
    let far = game.found_city_for(3, far, None);
    for minor in [2, 3] {
        game.players[minor].is_minor = true;
    }
    for cid in [near, far] {
        Arc::make_mut(&mut game.observed_city_max_wall_hp).insert(cid, 100);
    }
    for other in 1..4 {
        game.record_contact(0, other);
    }
    let tiles: Vec<Pos> = game.map.tiles.keys().copied().collect();
    game.players[0].explored.extend(tiles);
    game.at_war.clear();
    game.game_speed = crate::setup::GameSpeed::Online;
    game.turn = 30;
    game.current = 0;
    (game, near, far)
}

/// The live Domination seat's opening genes, with or without this one.
fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_conquest_opening_stays_near();
    ai.enable_early_conquest_stands_down();
    ai.enable_declaration_needs_production_parity();
    ai.enable_domination_ignores_city_states();
    ai.conquest_opening_needs_the_production = false;
    if gene {}
    ai
}

fn unit(game: &mut Game, kind: &str, pos: Pos) -> u32 {
    let uid = game.spawn_test_unit(kind, 0, pos);
    let moves = game.unit_max_moves(uid);
    let unit = game.units.get_mut(&uid).unwrap();
    unit.moves_left = moves;
    unit.moved = false;
    uid
}

/// Five Warriors and an Archer on the ring around `rally`, the city-states'
/// centres at the floor strength an undefended one reads.
fn force_at(game: &mut Game, rally: Pos) -> Vec<u32> {
    let stones: Vec<u32> = game
        .cities
        .values()
        .filter(|city| game.players[city.owner].is_minor)
        .map(|city| city.id)
        .collect();
    for cid in stones {
        Arc::make_mut(&mut game.observed_city_strength).insert(cid, 20.0);
    }
    let ring: Vec<Pos> = game
        .wring(rally, 1)
        .into_iter()
        .filter(|pos| game.city_at(*pos).is_none() && game.unit_ids_at(*pos).is_empty())
        .collect();
    [
        "warrior", "warrior", "warrior", "warrior", "warrior", "archer",
    ]
    .iter()
    .zip(ring)
    .map(|(kind, pos)| unit(game, kind, pos))
    .collect()
}

fn counter(game: &Game, key: &str) -> Option<i64> {
    game.players[0]
        .counters
        .get(&format!("city_state_stone:{key}"))
        .copied()
}

/// The stone named on `near` with its force and a Ram at the rally,
/// declared, on the turn after.
fn declared() -> (Game, AdvancedAi, u32) {
    let (mut game, near, _) = fixture();
    let mut ai = seat(true);
    ai.maintain_conquest_opening();
    let rally = ai.conquest_opening.as_ref().expect("named").rally;
    force_at(&mut game, rally);
    unit(&mut game, "battering_ram", rally);
    ai.maintain_conquest_opening();
    assert!(ai.conquest_declaration(&mut game, 0), "the war opens");
    (game, ai, near)
}

// ----------------------------------------------------------------- registry

// ------------------------------------------------------------------- target

#[test]
fn a_lighter_garrison_breaks_a_distance_tie() {
    // City-state 3 stands 8 tiles out as well, with nobody home; 2 holds a
    // Warrior the seat can see.
    let (mut game, near, other) = fixture_at(at(30, 12), at(14, 12), at(14, 4));
    let home = at(6, 12);
    assert_eq!(game.wdist(home, at(14, 4)), game.wdist(home, at(14, 12)));
    let ai = seat(true);
    let scan = ai.city_state_stone_scan(&game, 0, home);
    assert_eq!(scan.best.map(|best| best.2), Some(near), "a tie goes by id");
    game.spawn_test_unit("warrior", 2, at(14, 12));
    unit(&mut game, "scout", at(13, 12));
    let scan = ai.city_state_stone_scan(&game, 0, home);
    assert_eq!(
        scan.best.map(|best| (best.3, best.2)),
        Some((3, other)),
        "the empty city"
    );
}

#[test]
fn every_ineligible_city_state_is_refused_with_its_reason() {
    let home = at(6, 12);
    let reason = |game: &Game| seat(true).city_state_stone_scan(game, 0, home);

    let (mut game, _, _) = fixture();
    game.players[0].explored.remove(&at(14, 12));
    game.players[0].explored.remove(&at(17, 12));
    let scan = reason(&game);
    assert_eq!(scan.best, None);
    assert_eq!(scan.refused.map(|r| r.2), Some("its city is not charted"));

    // Both 13 tiles out.
    let (game, _, _) = fixture_at(at(30, 12), at(19, 12), at(6, 25));
    let scan = reason(&game);
    assert_eq!(scan.best, None);
    assert_eq!(
        scan.refused.map(|r| r.2),
        Some("too far: past the 12 tiles a stepping stone reaches"),
        "13 tiles"
    );

    let (mut game, near, far) = fixture();
    for cid in [near, far] {
        Arc::make_mut(&mut game.observed_city_max_wall_hp).insert(cid, 200);
    }
    let scan = reason(&game);
    assert_eq!(scan.best, None);
    assert_eq!(scan.refused.map(|r| r.2), Some("walled past Ancient Walls"));

    let (mut game, _, _) = fixture();
    game.players[1].envoys = vec![(2, 3), (3, 3)];
    assert_eq!(game.suzerain_of(2), Some(1));
    let scan = reason(&game);
    assert_eq!(scan.best, None);
    assert_eq!(scan.refused.map(|r| r.2), Some("it has a suzerain"));

    let (mut game, _, _) = fixture();
    game.players[0].envoys = vec![(2, 3), (3, 3)];
    let scan = reason(&game);
    assert_eq!(scan.best, None);
    assert_eq!(scan.refused.map(|r| r.2), Some("we are its suzerain"));

    let (mut game, _, _) = fixture();
    for minor in [2, 3] {
        game.players[0].met.remove(&minor);
        game.players[minor].met.remove(&0);
    }
    let scan = reason(&game);
    assert_eq!((scan.met, scan.best), (0, None), "no city-state met");

    // A Free City is a minor seat, never a city-state to take.
    let (mut game, _, _) = fixture();
    for minor in [2, 3] {
        game.players[minor].is_barbarian = true;
        game.players[minor].is_free_city = true;
    }
    let scan = reason(&game);
    assert_eq!(
        (scan.met, scan.best),
        (0, None),
        "the Free Cities are not a stone"
    );
}

// ---------------------------------------------------------------- the force

// ----------------------------------------------------------- the declaration

// ------------------------------------------------------------------- after

// ------------------------------------------------------- the stone's clock

/// Ancient Walls standing on `cid` (the fixture's walls are the observed
/// maximum alone), as a live city-state's are.
fn stand_walls(game: &mut Game, cid: u32) {
    let city = game.cities.get_mut(&cid).unwrap();
    city.buildings.push(name!("walls"));
    city.wall_hp = 100;
}

/// An ordinary early plan for the production and research pickers.
fn expansion_plan(game: &Game) -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 6,
        assessed_turn: game.turn,
        rush: false,
    }
}
