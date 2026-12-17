//! Focused tests for `breaker-walks-under-a-shield`.
//!
//! The seat is the live Domination seat's opening (`early-conquest-opening`,
//! `first-capital-before-the-walls`, `first-capital-strikes-the-open-window`,
//! `opening-yields-to-walls`) on Online speed at turn 45, its first capital
//! 18 tiles east behind Ancient Walls. Every test reads the board with this
//! gene off as well, which is today's behaviour.

use super::super::test_support::opt_in_off_in_both_controllers;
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
    for cid in game.cities.keys().copied().collect::<Vec<_>>() {
        game.cities.get_mut(&cid).unwrap().queue.clear();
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
    ai.enable_first_capital_strikes_the_open_window();
    ai.enable_opening_yields_to_walls();
    if gene {
        ai.enable_breaker_walks_under_a_shield();
    }
    ai.base.journal = crate::reasoning::Journal::recording();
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

fn unit(game: &mut Game, kind: &str, owner: usize, pos: Pos) -> u32 {
    let uid = game.spawn_test_unit(kind, owner, pos);
    fresh(game, uid);
    uid
}

/// A new turn's movement and attack for `uid`.
fn fresh(game: &mut Game, uid: u32) {
    let moves = game.unit_max_moves(uid);
    let unit = game.units.get_mut(&uid).unwrap();
    unit.moves_left = moves;
    unit.attacks_left = 1;
    unit.moved = false;
    unit.acted = false;
    unit.fortified = false;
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

fn headlines(ai: &AdvancedAi) -> Vec<(String, String)> {
    ai.base
        .journal
        .since(0)
        .thoughts
        .into_iter()
        .map(|thought| (thought.headline, thought.detail))
        .collect()
}

/// Whether a land soldier or a city of ours holds the breaker's tile.
fn shielded(game: &Game, ram: u32) -> bool {
    let pos = game.units[&ram].pos;
    game.city_at(pos)
        .is_some_and(|cid| game.cities[&cid].owner == 0)
        || game.unit_ids_at(pos).iter().any(|id| {
            *id != ram
                && game.units[id].owner == 0
                && game.rules.units[game.units[id].kind].class == "military"
        })
}

// ----------------------------------------------------------------- registry

#[test]
fn breaker_walks_under_a_shield_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("breaker-walks-under-a-shield", |ai| {
        ai.breaker_walks_under_a_shield
    });
}

// ------------------------------------------------------------------- off

// ------------------------------------------------------------- 1. the march

// ------------------------------------------------------ 3. the assault order

// --------------------------------------------------- 4. the breaker is lost

// ------------------------------------- the first live city-state war's shape
