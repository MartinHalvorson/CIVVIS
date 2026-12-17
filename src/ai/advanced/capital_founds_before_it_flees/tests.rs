//! `capital-founds-before-it-flees`: a cityless seat's Settler founds where
//! it stands when a raider is in reach (seen or remembered), when its walk
//! runs past the deadline, and rather than walk more than two turns; a seat
//! with a city, an army that would break the city and the gene off do not.
//!
//! The boards copy the recorded one of hotseat check game `crash-p4-fa`
//! seat p1 (Greece), shifted by (-10, -24) in Civilization VI offset
//! coordinates (an even row shift keeps the hex layout): the Settler on its
//! site (25, 34) on turn 3 with a barbarian Scout at (22, 34), three tiles
//! off, and its Warrior far to the south-west at (20, 37); on turn 4 the
//! Settler one tile on at (26, 34) with that Scout out of sight and
//! remembered from turn 3.

use super::*;
use crate::ai::advanced::RememberedHostile;
use crate::game::Game;
use crate::Pos;
use std::collections::BTreeSet;
use std::sync::Arc;

fn at(col: i32, row: i32) -> Pos {
    crate::hex::offset_to_axial(col, row)
}

/// The site the turn-1 walk chose, recorded (25, 34).
fn site() -> Pos {
    at(15, 10)
}

/// The barbarian Scout's turn-3 tile, recorded (22, 34).
fn scout_tile() -> Pos {
    at(12, 10)
}

/// A flat grassland world on turn 3: seat 0 holds no city, every tile is in
/// sight (the live board's visible set), and its Warrior stands far off.
fn world() -> Game {
    let mut g = Game::new_full(2, 30, 24, 61_128, 250, 0, true);
    g.current = 0;
    g.turn = 3;
    g.clear_mirror_cities();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.improvement = None;
        tile.river_edges = [false; 6];
    }
    let everywhere: Vec<Pos> = g.map.tiles.keys().copied().collect();
    g.players[0].explored.extend(everywhere.iter().copied());
    g.host_observed = Arc::new(everywhere.into_iter().collect::<BTreeSet<Pos>>());
    g.spawn_test_unit("warrior", 0, at(10, 13));
    g
}

fn settler_at(g: &mut Game, pos: Pos) -> u32 {
    let uid = g.spawn_test_unit("settler", 0, pos);
    g.units.get_mut(&uid).unwrap().moves_left = 2.0;
    uid
}

/// The live seat's settler policy: the capture lessons (with the host's
/// capturing barbarian Scouts), the formationless escort and its settlement
/// safety, and the threat detour; `on` adds the gene.
fn seat(on: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_live_settler_capture_lessons();
    ai.enable_live_barbarian_scouts_capture();
    ai.enable_live_formationless_settler_shadow();
    ai.enable_settler_threat_detour();
    // The live ledger withholds `barbarian-scouts-are-scouts` (the seat's
    // `why.log` line 1, `ledger_withheld`), which is why the recorded Scout
    // priced the site at 38.
    ai.disable_barbarian_scouts_are_scouts();
    ai.settlement_safety = true;
    if on {}
    ai
}

/// Turn 3: the Settler on its chosen site, the Scout three tiles off.
fn turn_three(on: bool) -> (Game, AdvancedAi, u32, crate::reasoning::Journal) {
    let mut g = world();
    let barbarian = g.barb_pid.unwrap();
    g.spawn_test_unit("scout", barbarian, scout_tile());
    let uid = settler_at(&mut g, site());
    let mut ai = seat(on);
    ai.settler_targets.insert(uid, site());
    ai.capital_founds_clock = Some(1);
    let journal = crate::reasoning::Journal::recording();
    ai.attach_journal(journal.handle());
    (g, ai, uid, journal)
}

fn founded_lines(journal: &crate::reasoning::Journal) -> usize {
    journal
        .since(0)
        .thoughts
        .iter()
        .filter(|thought| thought.headline.starts_with("Founding the capital at"))
        .filter(|thought| thought.detail.contains("capital-founds-before-it-flees"))
        .count()
}

#[test]
fn a_walk_longer_than_two_turns_gives_way_to_the_capital() {
    // No threat; the cached site is `distance` tiles east on flat grassland,
    // a turn a tile (`opening_walk_turns`).
    let board = |on: bool, distance: i32| {
        let mut g = world();
        let here = site();
        let uid = settler_at(&mut g, here);
        let mut ai = seat(on);
        ai.settler_targets.insert(uid, (here.0 + distance, here.1));
        let journal = crate::reasoning::Journal::recording();
        ai.attach_journal(journal.handle());
        (g, ai, uid, here, journal)
    };
    let (mut g, mut ai, uid, here, _) = board(false, 4);
    ai.advanced_settler_step(&mut g, 0, uid);
    assert!(
        g.player_city_ids(0).is_empty(),
        "off, it walks the four turns"
    );
    assert_ne!(g.units[&uid].pos, here);

    let (mut g, mut ai, uid, here, journal) = board(true, 4);
    assert!(ai.advanced_settler_step(&mut g, 0, uid));
    assert!(
        g.city_at(here).is_some(),
        "on, a four-turn walk is not taken"
    );
    assert_eq!(founded_lines(&journal), 1);

    // A walk of two turns still goes ahead.
    let (mut g, mut ai, uid, here, journal) = board(true, 2);
    ai.advanced_settler_step(&mut g, 0, uid);
    assert!(g.player_city_ids(0).is_empty(), "a two-turn walk stands");
    assert_ne!(g.units[&uid].pos, here);
    assert_eq!(founded_lines(&journal), 0);
}

#[test]
fn a_long_walk_from_a_refused_plot_founds_one_step_off() {
    // Recorded turn 10: the Settler stood three tiles from a city-state, its
    // site more than two turns off; the plot beside it was legal.
    let mut g = world();
    let here = site();
    let uid = settler_at(&mut g, here);
    g.blocked_city_sites = Arc::new([here].into_iter().collect());
    let mut ai = seat(true);
    ai.settler_targets.insert(uid, (here.0 + 4, here.1));
    assert!(ai.advanced_settler_step(&mut g, 0, uid));
    assert!(g.city_at(here).is_none());
    let city = g.player_city_ids(0)[0];
    assert_eq!(g.wdist(g.cities[&city].pos, here), 1);

    // Nowhere legal within a step: the walk goes on.
    let mut g = world();
    let uid = settler_at(&mut g, here);
    let mut blocked: BTreeSet<Pos> = g.wdisk(here, 1).into_iter().collect();
    blocked.insert(here);
    g.blocked_city_sites = Arc::new(blocked);
    let mut ai = seat(true);
    ai.settler_targets.insert(uid, (here.0 + 4, here.1));
    ai.advanced_settler_step(&mut g, 0, uid);
    assert!(g.player_city_ids(0).is_empty());
    assert!(g.units.contains_key(&uid));
}
