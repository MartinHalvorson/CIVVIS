//! Same-turn travel to a foreign City Center on the native Religious seat.

use super::*;
use std::sync::Arc;

const HERE: Pos = (8, 7);
const ORIGIN: Pos = (7, 7);
const OTHER: Pos = (8, 6);
const CITY: Pos = (5, 6);

fn march(kind: &str) -> (Game, BasicAi, u32) {
    let mut g = Game::new_full(
        2,
        28,
        18,
        crate::rng::fixture_seed("NATIVEFAITHMARCH", 70_192),
        250,
        0,
        false,
    );
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    // Both improving steps must cost one. The generated map puts a
    // river on the alternate edge, which costs three with two left.
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.wonder = None;
        tile.owner_city = None;
        tile.improvement = None;
        tile.district = None;
    }
    g.place_city(1, CITY, None);
    g.players[0].religion = Some("Buddhism".into());
    Arc::make_mut(&mut g.host_observed).insert(CITY);
    let uid = g.spawn_test_unit(kind, 0, HERE);
    let unit = g.units.get_mut(&uid).unwrap();
    unit.moves_left = 2.0;
    unit.charges = 3;
    unit.hp = 100;
    unit.religion = Some("Buddhism".into());
    let ai = BasicAi::new();
    // The first frame predicted two steps from ORIGIN via HERE. The
    // next frame finds us at HERE, with movement still to use.
    ai.record_path_step(&g, uid, ORIGIN);
    ai.record_path_step(&g, uid, HERE);
    (g, ai, uid)
}

#[cfg(any())]
fn a_partly_executed_march_uses_the_other_improving_tile() {
    for kind in ["missionary", "apostle"] {
        let (mut g, mut ai, uid) = march(kind);
        ai.charts_rival_majorities = true;
        assert!(g.can_move(uid, ORIGIN) && g.can_move(uid, OTHER));
        assert!(ai.step_toward_range(&mut g, 0, uid, CITY, 1));
        assert_eq!(g.units[&uid].pos, OTHER);
        assert!(g.wdist(OTHER, CITY) < g.wdist(HERE, CITY));
    }
}

#[cfg(any())]
fn the_next_turn_releases_the_short_way_back() {
    let (mut g, mut ai, uid) = march("missionary");
    ai.charts_rival_majorities = true;
    g.turn += 1;
    assert!(ai.step_toward_range(&mut g, 0, uid, CITY, 1));
    assert_eq!(g.units[&uid].pos, ORIGIN);
}

#[cfg(any())]
fn a_different_seat_and_a_simulated_board_keep_the_usual_route() {
    for native in [true, false] {
        let (mut g, mut ai, uid) = march("missionary");
        if !native {
            ai.charts_rival_majorities = true;
            Arc::make_mut(&mut g.host_observed).clear();
        }
        assert!(ai.step_toward_range(&mut g, 0, uid, CITY, 1));
        assert_eq!(g.units[&uid].pos, ORIGIN);
    }
}

#[cfg(any())]
fn healing_scouting_and_defending_home_can_retrace_a_step() {
    let (mut g, mut ai, uid) = march("apostle");
    ai.charts_rival_majorities = true;
    let home = (12, 7);
    g.place_city(0, home, None);
    assert!(ai.spreading_abroad(&g, 0, uid, CITY, 1));
    assert!(!ai.spreading_abroad(&g, 0, uid, home, 1));
    assert!(!ai.spreading_abroad(&g, 0, uid, CITY, 0));
    assert!(!ai.spreading_abroad(&g, 0, uid, OTHER, 1));
    g.units.get_mut(&uid).unwrap().hp = 60;
    assert!(!ai.spreading_abroad(&g, 0, uid, CITY, 1));
    g.units.get_mut(&uid).unwrap().hp = 100;
    g.units.get_mut(&uid).unwrap().charges = 1;
    assert!(ai.step_toward_range(&mut g, 0, uid, CITY, 1));
    assert_eq!(g.units[&uid].pos, ORIGIN);
}

#[cfg(any())]
fn ordinary_reversal_protection_is_unchanged_outside_the_march() {
    let (mut g, mut ai, uid) = march("missionary");
    ai.charts_rival_majorities = true;
    assert!(ai.path_step_allowed(&g, uid, HERE, ORIGIN, false));
    ai.whole_turn_backtrack_guard = true;
    assert!(!ai.path_step_allowed(&g, uid, HERE, ORIGIN, false));
    assert!(ai.path_step_allowed(&g, uid, HERE, ORIGIN, true));
    ai.record_path_step(&g, uid, ORIGIN);
    assert!(!ai.path_step_allowed(&g, uid, HERE, ORIGIN, true));
    g.at_war.insert((0, 1));
    assert!(!ai.spreading_abroad(&g, 0, uid, CITY, 1));
}
