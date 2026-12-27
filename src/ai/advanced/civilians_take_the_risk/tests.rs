use super::super::civilian_safety::REACH_SCAN_RADIUS;
use super::super::test_support::opt_in_off_in_both_controllers;
use super::*;
use crate::Pos;
use std::sync::Arc;

/// Two majors at peace on open ground, a Settler of ours three tiles from home
/// and a Barbarian Warrior two tiles from it. Returns the Settler and its tile.
fn board() -> (Game, u32, Pos) {
    let mut game = Game::new_full(2, 30, 20, 8_145, 120, 0, true);
    for pid in 0..2 {
        let settler = game
            .player_unit_ids(pid)
            .into_iter()
            .find(|unit| game.units[unit].kind == "settler")
            .unwrap();
        let pos = game.units[&settler].pos;
        game.remove_unit(settler);
        game.found_city_for(pid, pos, None);
    }
    for unit in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(unit);
    }
    for position in game.map.tiles.keys().copied().collect::<Vec<_>>() {
        let tile = game.map.tiles.get_mut(&position).unwrap();
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
        tile.improvement = None;
        game.players[0].explored.insert(position);
    }
    game.barb_camps.clear();
    game.current = 0;
    game.turn = 50;
    let home = game.cities[&game.player_city_ids(0)[0]].pos;
    let rival = game.cities[&game.player_city_ids(1)[0]].pos;
    let start = game
        .wring(home, 3)
        .into_iter()
        .max_by_key(|pos| (game.wdist(*pos, rival), *pos))
        .unwrap();
    let raid = game
        .wring(start, 2)
        .into_iter()
        .max_by_key(|pos| (game.wdist(*pos, home), *pos))
        .unwrap();
    let settler = game.spawn_test_unit("settler", 0, start);
    let barbarian = game.barb_pid.expect("a game with Barbarians");
    game.spawn_test_unit("warrior", barbarian, raid);
    (game, settler, start)
}

fn risk(ai: &AdvancedAi, game: &Game, settler: u32, at: Pos) -> f64 {
    let visible = ai.battlefront_visibility(game, 0);
    ai.settlement_tile_risk(game, 0, Some(settler), at, &visible)
}

fn reads_a_raider(ai: &AdvancedAi, game: &Game, at: Pos) -> bool {
    !ai.barbarian_reach(game, 0, at, REACH_SCAN_RADIUS)
        .is_empty()
}

#[test]
fn a_settler_prices_no_barbarian_until_a_major_is_at_war_with_it() {
    let (mut game, settler, at) = board();
    let careful = AdvancedAi::new();
    let mut brave = AdvancedAi::new();
    brave.enable_settlers_walk_through_raiders();
    assert!(risk(&careful, &game, settler, at) > 0.0);
    assert_eq!(risk(&brave, &game, settler, at), 0.0);
    // The seat of a live board stays careful.
    let mut live = game.clone();
    Arc::make_mut(&mut live.host_observed).insert((4, 8));
    assert!(risk(&brave, &live, settler, at) > 0.0);
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    assert!(risk(&brave, &game, settler, at) > 0.0);
}

#[test]
fn civilians_read_no_raider_until_a_major_is_at_war_with_them() {
    let (mut game, _, at) = board();
    let careful = AdvancedAi::new();
    let mut brave = AdvancedAi::new();
    brave.enable_civilians_ignore_raiders();
    assert!(reads_a_raider(&careful, &game, at));
    assert!(!reads_a_raider(&brave, &game, at));
    let mut live = game.clone();
    Arc::make_mut(&mut live.host_observed).insert((4, 8));
    assert!(reads_a_raider(&brave, &live, at));
    game.record_contact(0, 1);
    game.at_war.insert((0, 1));
    assert!(reads_a_raider(&brave, &game, at));
}

#[test]
fn one_more_settler_never_passes_the_city_target() {
    let (game, _, _) = board();
    let mut wide = AdvancedAi::new();
    assert_eq!(wide.one_more_settler(&game, 0, 1, 4), 1);
    wide.enable_one_more_settler_walks();
    assert_eq!(wide.one_more_settler(&game, 0, 1, 4), 2);
    assert_eq!(wide.one_more_settler(&game, 0, 2, 2), 2);
    // A closed pipeline stays closed, and a wider one is not narrowed.
    assert_eq!(wide.one_more_settler(&game, 0, 0, 4), 0);
    assert_eq!(wide.one_more_settler(&game, 0, 2, 1), 2);
}

#[test]
fn the_three_genes_are_opt_in() {
    opt_in_off_in_both_controllers("settlers-walk-through-raiders", |ai| {
        ai.settlers_walk_through_raiders
    });
    opt_in_off_in_both_controllers("civilians-ignore-raiders", |ai| ai.civilians_ignore_raiders);
    opt_in_off_in_both_controllers("one-more-settler-walks", |ai| ai.one_more_settler_walks);
}
