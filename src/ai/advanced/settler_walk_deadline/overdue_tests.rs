use super::*;
use std::sync::Arc;

const FOG: Pos = (10, 6);
const LAND: Pos = (13, 8);

/// A walk through fog is possible, but the only confirmed site is farther.
fn coast(land: Pos) -> (Game, AdvancedAi, u32) {
    let mut g = Game::new_full(1, 24, 16, 815_203, 180, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    g.found_city_for(0, (3, 8), None);
    let uid = g.spawn_test_unit("settler", 0, (10, 8));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    Arc::make_mut(&mut g.rules).enable_unknown_terrain();
    let tile = g.map.tiles.get_mut(&FOG).unwrap();
    tile.terrain = crate::name!("unknown");
    tile.assumed_traversable = true;
    Arc::make_mut(&mut g.host_observed).insert(land);
    let blocked: Vec<_> = g
        .map
        .tiles
        .keys()
        .copied()
        .filter(|p| ![FOG, land].contains(p))
        .collect();
    Arc::make_mut(&mut g.blocked_city_sites).extend(blocked);
    g.turn = 110;
    g.board_written();
    let mut ai = AdvancedAi::new();
    ai.enable_overdue_settler_founds_what_it_reaches();
    ai.enable_settler_fallback_takes_seen_ground();
    ai.settler_walk_clock.insert(uid, (1, g.turn, 100));
    assert_eq!(
        ai.settler_legal_among(&g, 0, uid, vec![FOG, land]),
        vec![FOG, land]
    );
    (g, ai, uid)
}

#[cfg(any())]
fn the_overdue_walk_prefers_land_and_can_still_explore() {
    let (mut g, ai, uid) = coast(LAND);
    assert_eq!(ai.overdue_settler_site(&g, 0, uid).unwrap().0, LAND);
    Arc::make_mut(&mut g.blocked_city_sites).insert(LAND);
    assert_eq!(ai.overdue_settler_site(&g, 0, uid).unwrap().0, FOG);
}

#[cfg(any())]
fn landing_keeps_the_confirmed_target_instead_of_restoring_fog() {
    let (mut g, mut ai, uid) = coast(LAND);
    ai.overdue_settler_sites.insert(uid, (FOG, g.turn - 2));
    ai.settler_targets.insert(uid, LAND);
    assert_eq!(ai.overdue_settler_step(&mut g, 0, uid), Some(true));
    assert_eq!(ai.overdue_settler_sites.get(&uid), Some(&(LAND, g.turn)));
    assert_eq!(ai.settler_targets.get(&uid), Some(&LAND));
    assert!(g.wdist(g.units[&uid].pos, LAND) < 3);
}

#[cfg(any())]
fn a_blocked_or_unobserved_alternative_cannot_break_the_hold() {
    for blocked in [true, false] {
        let (mut g, mut ai, uid) = coast(LAND);
        if blocked {
            Arc::make_mut(&mut g.blocked_city_sites).insert(LAND);
        } else {
            Arc::make_mut(&mut g.host_observed).clear();
        }
        let old = (FOG, g.turn - 2);
        ai.overdue_settler_sites.insert(uid, old);
        ai.settler_targets.insert(uid, LAND);
        let _ = ai.overdue_settler_step(&mut g, 0, uid);
        assert_eq!(ai.overdue_settler_sites.get(&uid), Some(&old));
    }
}

#[cfg(any())]
fn one_extra_tile_only_for_the_confirmed_site_already_chosen() {
    for (island, expected) in [((15, 8), (15, 8)), ((16, 8), FOG)] {
        let (mut g, mut ai, uid) = coast(island);
        assert_eq!(ai.overdue_settler_site(&g, 0, uid).unwrap().0, FOG);
        ai.overdue_settler_sites.insert(uid, (FOG, g.turn - 1));
        ai.settler_targets.insert(uid, island);
        let _ = ai.overdue_settler_step(&mut g, 0, uid);
        assert_eq!(ai.overdue_settler_sites[&uid].0, expected);
    }
}
