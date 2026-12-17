//! Focused tests for `first-capital-walks-the-one-landmass`.
//!
//! The seat is the live Domination seat's opening (the parent gene's tests
//! build it the same way), and the board is the live one after the
//! first-meeting capital exchange: the rival capital charted, the ground
//! between not.

use super::super::first_capital_before_the_walls::{
    FIRST_CAPITAL_REACH_TILES, FIRST_CAPITAL_WALK_SLACK,
};
use super::super::test_support::opt_in_off_in_both_controllers;
use super::super::VictoryTarget;
use super::*;
use crate::name;

fn at(col: i32, row: i32) -> Pos {
    (col, row)
}

/// A flat 60x30 grassland board of `capitals.len()` empires on `script`,
/// every starting unit cleared, nobody at war, Online speed, turn 45.
fn board(capitals: &[Pos], script: MapScript) -> Game {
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
    game.map_script = script;
    game.turn = 45;
    game.current = 0;
    game
}

fn capital_of(game: &Game, pid: usize) -> u32 {
    game.player_city_ids(pid)
        .into_iter()
        .find(|cid| game.cities[cid].is_capital)
        .unwrap()
}

/// Our capital at (6, 12), theirs 18 tiles east, met; their capital and its
/// ring charted, the ground between not.
fn fogged(script: MapScript) -> (Game, u32) {
    let mut game = board(&[at(6, 12), at(24, 12)], script);
    game.players[0].met.insert(1);
    game.players[1].met.insert(0);
    let ring = game.wdisk(at(24, 12), 1);
    game.players[0].explored.extend(ring);
    let capital = capital_of(&game, 1);
    (game, capital)
}

/// The live Domination seat's opening genes with
/// `first-capital-before-the-walls`, with or without this one.
fn seat(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::targeting(VictoryTarget::Domination);
    ai.enable_conquest_opening_stays_near();
    ai.enable_early_conquest_stands_down();
    ai.enable_declaration_needs_production_parity();
    ai.conquest_opening_needs_the_production = false;
    ai.base.explore_commit = true;
    if gene {
        ai.enable_first_capital_walks_the_one_landmass();
    }
    ai
}

#[test]
fn pangaea_land_only_and_lakes_are_the_one_landmass_maps() {
    let one: Vec<MapScript> = crate::setup::CIV6_MAP_SCRIPTS
        .iter()
        .map(|spec| spec.script)
        .filter(|script| map_script_is_one_landmass(*script))
        .collect();
    assert_eq!(
        one,
        [MapScript::LandOnly, MapScript::Lakes, MapScript::Pangaea]
    );
    for script in [
        MapScript::InlandSea,
        MapScript::TeninsBall,
        MapScript::GrandCanals,
        MapScript::Continents,
        MapScript::SmallContinents,
        MapScript::Islands,
        MapScript::TacticsPlanet,
    ] {
        assert!(!map_script_is_one_landmass(script), "{script:?}");
    }
}

#[test]
fn the_uncharted_walk_starts_home_stays_in_its_bound_and_ends_beside_the_capital() {
    let game = board(&[at(6, 12), at(24, 12)], MapScript::Pangaea);
    let home = at(6, 12);
    let walk = AdvancedAi::first_capital_walk(&game, 0, 1, home, at(24, 12), true)
        .expect("uncharted ground is land");
    assert_eq!(walk[0], home);
    assert_eq!(game.wdist(walk[walk.len() - 1], at(24, 12)), 1);
    assert_eq!(walk.len(), 18, "the shortest walk: 17 steps");
    assert!(
        AdvancedAi::first_capital_walk(&game, 0, 1, home, at(24, 12), false).is_none(),
        "strict: nothing between is charted"
    );
    let far = at(
        6 + FIRST_CAPITAL_REACH_TILES + FIRST_CAPITAL_WALK_SLACK + 2,
        12,
    );
    assert!(
        AdvancedAi::first_capital_walk(&game, 0, 1, home, far, true).is_none(),
        "past the bound"
    );
}
