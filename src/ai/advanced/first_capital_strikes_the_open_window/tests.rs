//! Focused tests for `first-capital-strikes-the-open-window`.
//!
//! The seat is the live Domination seat's opening: the armed
//! `early-conquest-opening`, `conquest-opening-stays-near`,
//! `early-conquest-stands-down`, `declaration-needs-production-parity` and
//! `first-capital-before-the-walls`, on Online speed at turn 45. Every test
//! reads the same board with this gene off first, which is today's
//! behaviour.

use super::super::{GrandStrategy, StrategicPlan, VictoryTarget};
use super::*;
use crate::game::Game;
use crate::name;
use crate::Pos;
use std::sync::Arc;

/// A flat 60x30 board of `capitals.len()` empires, every starting unit
/// cleared, nobody at war, Online speed, turn 45.
fn board(capitals: &[Pos]) -> Game {
    let mut game = Game::new_full(capitals.len(), 60, 30, 90_909, 1_000, 0, false);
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
    for (pid, pos) in capitals.iter().enumerate() {
        game.found_city_for(pid, *pos, None);
    }
    game.at_war.clear();
    game.game_speed = crate::setup::GameSpeed::Online;
    game.turn = 45;
    game.current = 0;
    game
}

fn meet(game: &mut Game, rival: usize) {
    game.players[0].met.insert(rival);
    game.players[rival].met.insert(0);
}

fn meet_and_explore(game: &mut Game, rival: usize) {
    meet(game, rival);
    let tiles: Vec<Pos> = game.map.tiles.keys().copied().collect();
    game.players[0].explored.extend(tiles);
}

fn at_war(game: &mut Game, a: usize, b: usize) {
    game.at_war.insert((a, b));
    game.at_war.insert((b, a));
}

/// The live seat's opening, with or without this gene.
fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_conquest_opening_stays_near();
    ai.enable_early_conquest_stands_down();
    ai.enable_declaration_needs_production_parity();
    ai.conquest_opening_needs_the_production = false;
    if gene {
        ai.enable_first_capital_strikes_the_open_window();
    }
    ai
}

fn capital_of(game: &Game, pid: usize) -> u32 {
    game.player_city_ids(pid)
        .into_iter()
        .find(|cid| game.cities[cid].is_capital)
        .unwrap()
}

fn set_walls(game: &mut Game, cid: u32, hp: i32) {
    Arc::make_mut(&mut game.observed_city_max_wall_hp).insert(cid, hp);
    game.cities.get_mut(&cid).unwrap().wall_hp = hp;
}

fn set_strength(game: &mut Game, cid: u32, strength: f64) {
    Arc::make_mut(&mut game.observed_city_strength).insert(cid, strength);
}

fn unit(game: &mut Game, kind: &str, pos: Pos) -> u32 {
    let uid = game.spawn_test_unit(kind, 0, pos);
    let moves = game.unit_max_moves(uid);
    let unit = game.units.get_mut(&uid).unwrap();
    unit.moves_left = moves;
    unit.attacks_left = 1;
    unit.moved = false;
    unit.acted = false;
    uid
}

/// `count` bodies of ours of `kind` on the ring `radius` around `around`.
fn bodies(game: &mut Game, kind: &str, around: Pos, radius: i32, count: usize) -> Vec<u32> {
    let ring: Vec<Pos> = game
        .wring(around, radius)
        .into_iter()
        .filter(|pos| game.city_at(*pos).is_none() && game.unit_ids_at(*pos).is_empty())
        .collect();
    let spawned: Vec<u32> = ring
        .into_iter()
        .take(count)
        .map(|pos| unit(game, kind, pos))
        .collect();
    assert_eq!(spawned.len(), count, "the ring had room");
    spawned
}

fn plan() -> StrategicPlan {
    StrategicPlan {
        strategy: GrandStrategy::Expansion,
        target_player: None,
        target_city: None,
        threatened_city: None,
        desired_cities: 10,
        assessed_turn: 45,
        rush: false,
    }
}

/// Our second city: no strike opens before the empire holds two.
fn second_city(game: &mut Game) {
    game.found_city_for(0, (6, 18), None);
}

// ----------------------------------------------------------------- registry

// --------------------------------------------------- 1. the campaign stays

// ---------------------------------------------------------- 2. go on the board

// ------------------------------------------------------- 3. a soft capital

// ------------------------------------------------- 4. the deadline's grace

// --------------------------------------- live 063232Z: loop, rout, objective

// ------------------------------------------- live 071743Z: the token strike

// ------------------------------------------- 7. the search combs the ring

/// Our capital at (20, 15) with the ground within eight tiles of it charted,
/// a rival's 30 tiles east and unmet, turn 8 at Online, a free Scout at
/// `scout_at`.
fn searching(gene: bool, scout_at: Pos) -> (Game, AdvancedAi, u32) {
    let mut game = board(&[(20, 15), (50, 15)]);
    game.turn = 8;
    let near = game.wdisk((20, 15), 8);
    game.players[0].explored.extend(near);
    let scout = unit(&mut game, "scout", scout_at);
    let mut ai = seat(gene);
    ai.base.explore_commit = true;
    (game, ai, scout)
}
