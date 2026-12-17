//! Focused tests for `early-conquest-opening`.
//!
//! Every behavioural test asserts the OFF behaviour on the same board first,
//! so each one is also a proof that the gene changes nothing while it ships
//! off.

use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::game::Game;
use crate::name;
use std::sync::Arc;

fn armed() -> AdvancedAi {
    let ai = AdvancedAi::new();
    ai
}

fn fresh(game: &mut Game, uid: u32) {
    let moves = game.unit_max_moves(uid);
    let unit = game.units.get_mut(&uid).unwrap();
    unit.moves_left = moves;
    unit.attacks_left = 1;
    unit.moved = false;
    unit.acted = false;
}

// ----------------------------------------------------------------- registry

// ------------------------------------------------------------------- target

// -------------------------------------------------------------- reservation

// -------------------------------------------------------------- declaration

// ------------------------------------------------------------- vision guard

// ---------------------------------------------------------- the continuation

// ---------------------------------------------------------------------
// `conquest-takes-the-soft-city`
// ---------------------------------------------------------------------

fn soft_city_armed() -> AdvancedAi {
    let ai = armed();
    ai
}

// ------------------------------------------------------------ search scout

// -------------------------------------------------------------- adopted war

// ------------------------------------------------------------ wall breaker

// ------------------------------------- conquest-opening-needs-the-production

fn needs_the_production() -> AdvancedAi {
    let mut ai = armed();
    ai.enable_conquest_opening_needs_the_production();
    ai
}

/// Every unit the capital can train, in `turns` on the host's own menu.
fn fast_capital(game: &mut Game, capital: u32, turns: f64) {
    let menu: std::collections::BTreeMap<String, crate::game::HostMenuEntry> = game
        .producible_items(0, capital)
        .into_iter()
        .map(|item| {
            (
                Game::production_block_key(&item),
                crate::game::HostMenuEntry {
                    cost: None,
                    turns: Some(turns),
                },
            )
        })
        .collect();
    Arc::make_mut(&mut game.host_buildable).insert(capital, menu);
}

// ----------------------------------------------- conquest-opening-stays-near

fn stays_near() -> AdvancedAi {
    let mut ai = armed();
    ai.enable_conquest_opening_stays_near();
    ai
}

// ------------------------------------------------- opening-yields-to-walls

fn wall_up(game: &mut Game, cid: u32) {
    let city = game.cities.get_mut(&cid).unwrap();
    city.buildings.push(name!("walls"));
    city.wall_hp = 100;
}

#[test]
fn opening_yields_to_walls_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("opening-yields-to-walls", |ai| ai.opening_yields_to_walls);
}

#[test]
fn declaration_needs_production_parity_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("declaration-needs-production-parity", |ai| {
        ai.declaration_needs_production_parity
    });
}

// ------------------------------------------------------------ stands down

#[test]
fn early_conquest_stands_down_is_a_native_opt_in_off_in_both_controllers() {
    opt_in_off_in_both_controllers("early-conquest-stands-down", |ai| {
        ai.early_conquest_stands_down
    });
}
