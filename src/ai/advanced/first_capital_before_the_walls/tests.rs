//! Focused tests for `first-capital-before-the-walls`.
//!
//! The seat is built the way the live Domination seat runs the opening: the
//! armed `early-conquest-opening`, `conquest-opening-stays-near`,
//! `early-conquest-stands-down` and `declaration-needs-production-parity`,
//! on Online speed, past the shipped turn-40 naming deadline.

use crate::game::Game;
use std::sync::Arc;

fn meet(game: &mut Game, rival: usize) {
    game.players[0].met.insert(rival);
    game.players[rival].met.insert(0);
}

fn capital_of(game: &Game, pid: usize) -> u32 {
    game.player_city_ids(pid)
        .into_iter()
        .find(|cid| game.cities[cid].is_capital)
        .unwrap()
}

fn set_walls(game: &mut Game, cid: u32, hp: i32) {
    Arc::make_mut(&mut game.observed_city_max_wall_hp).insert(cid, hp);
}
