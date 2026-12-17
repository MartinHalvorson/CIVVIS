//! Focused tests for `first-capital-before-the-walls`.
//!
//! The seat is built the way the live Domination seat runs the opening: the
//! armed `early-conquest-opening`, `conquest-opening-stays-near`,
//! `early-conquest-stands-down` and `declaration-needs-production-parity`,
//! on Online speed, past the shipped turn-40 naming deadline.

use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::ai::advanced::early_conquest::ConquestOpening;
use crate::game::Game;
use crate::name;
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

/// The live Domination seat's opening genes, with or without this one.
fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_conquest_opening_stays_near();
    ai.enable_early_conquest_stands_down();
    ai.enable_declaration_needs_production_parity();
    ai.conquest_opening_needs_the_production = false;
    if gene {}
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
}

fn unit(game: &mut Game, kind: &str, pos: Pos) -> u32 {
    let uid = game.spawn_test_unit(kind, 0, pos);
    let moves = game.unit_max_moves(uid);
    let unit = game.units.get_mut(&uid).unwrap();
    unit.moves_left = moves;
    unit.moved = false;
    uid
}

fn at(col: i32, row: i32) -> Pos {
    (col, row)
}

/// Three guarded cities plus exactly the nominal strike quota. One of those
/// bodies shadows a Settler, so it is unavailable to the actual strike.
fn escorted_quota(kind: &str) -> (Game, AdvancedAi, u32, u32) {
    let mut game = board(&[at(6, 12), at(24, 12)]);
    meet_and_explore(&mut game, 1);
    game.found_city_for(0, at(6, 18), None);
    game.found_city_for(0, at(11, 18), None);
    for pos in [at(6, 12), at(6, 18), at(11, 18)] {
        unit(&mut game, "archer", pos);
    }
    let mut bodies = Vec::new();
    for pos in [at(12, 12), at(13, 12), at(14, 12), at(15, 12)] {
        bodies.push(unit(&mut game, "warrior", pos));
    }
    for pos in [at(12, 14), at(13, 14)] {
        bodies.push(unit(&mut game, "archer", pos));
    }
    let escort = bodies
        .into_iter()
        .find(|uid| game.units[uid].kind == kind)
        .unwrap();
    let settler = unit(&mut game, "settler", at(15, 14));
    let mut ai = seat(true);
    ai.settler_guards.insert(settler, escort);
    ai.maintain_conquest_opening();
    assert!(ai.conquest_opening.is_some(), "fixture: named opening");
    assert!(
        !ai.conquest_opening
            .as_ref()
            .unwrap()
            .force
            .contains(&escort),
        "the actual strike already excludes its civilian escort"
    );
    let capital = capital_of(&game, 0);
    (game, ai, capital, escort)
}

#[test]
fn queued_replacements_still_count_and_the_off_arm_keeps_its_census() {
    let (mut game, ai, capital, _) = escorted_quota("warrior");
    let counts = ai.counts(&game, 0);
    assert_eq!(
        seat(false).first_capital_shortfall(&game, 0, &counts),
        (0, 0)
    );
    assert_eq!(ai.first_capital_shortfall(&game, 0, &counts), (0, 1));
    game.apply(
        0,
        &crate::game::Action::Produce {
            city: capital,
            item: crate::game::Item::Unit {
                unit: name!("warrior"),
            },
        },
    )
    .unwrap();
    assert_eq!(
        ai.first_capital_shortfall(&game, 0, &ai.counts(&game, 0)),
        (0, 0),
        "the queued replacement prevents another city claiming the same slot"
    );
}

#[test]
fn reserved_bodies_use_the_same_classification_as_the_empire_census() {
    let (mut game, ai, _, escort) = escorted_quota("archer");
    // The census counts a land siege weapon as ranged. Even though the
    // opening would not train it as its Archer, its separate civilian
    // assignment cannot satisfy the free ranged-body quota.
    game.units.get_mut(&escort).unwrap().kind = name!("catapult");
    assert_eq!(
        ai.first_capital_shortfall(&game, 0, &ai.counts(&game, 0)),
        (1, 0)
    );
}

#[test]
fn stale_foreign_and_recon_escort_bindings_do_not_remove_free_soldiers() {
    let (mut game, mut ai, _, _) = escorted_quota("warrior");
    ai.settler_guards.clear();
    let scout = unit(&mut game, "scout", at(15, 15));
    let foreign = game.spawn_test_unit("warrior", 1, at(22, 12));
    ai.settler_guards.insert(900_001, scout);
    ai.settler_guards.insert(900_002, foreign);
    ai.settler_guards.insert(900_003, u32::MAX);
    assert_eq!(
        ai.first_capital_shortfall(&game, 0, &ai.counts(&game, 0)),
        (0, 0),
        "Scouts are already excluded; foreign and missing units never entered our census"
    );
}
