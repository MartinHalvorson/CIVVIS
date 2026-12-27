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
    g.edit_rules().enable_unknown_terrain();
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

fn fallback_tile(g: &mut Game, at: Pos) {
    Arc::make_mut(&mut g.blocked_city_sites).remove(&at);
    Arc::make_mut(&mut g.host_observed).insert(at);
    g.board_written();
}

fn linked_walk(land: Pos) -> (Game, AdvancedAi, u32, u32) {
    let (mut g, mut ai, uid) = coast(land);
    let here = g.units[&uid].pos;
    let guard = g.spawn_test_unit("warrior", 0, here);
    g.apply(
        0,
        &Action::LinkUnits {
            unit: guard,
            with: uid,
        },
    )
    .unwrap();
    ai.enable_live_formationless_settler_shadow();
    ai.overdue_settler_sites.insert(uid, (land, g.turn - 1));
    (g, ai, uid, guard)
}

fn adjacent_site(g: &mut Game, near: Pos) {
    for pos in g.nbrs(near) {
        let tile = g.map.tiles.get_mut(&pos).unwrap();
        tile.hills = true;
        tile.feature = Some(crate::name!("forest"));
    }
    fallback_tile(g, near);
}

#[cfg(any())]
fn overdue_computer_settler_founds_beside_the_guard_that_waits_for_it() {
    let (mut g, mut ai, uid, guard) = linked_walk(LAND);
    let near = (11, 8);
    adjacent_site(&mut g, near);
    let here = g.units[&uid].pos;
    assert!(!g.can_move(uid, near));
    assert_eq!(ai.overdue_settler_step(&mut g, 0, uid), Some(true));
    assert!(g.city_at(near).is_some());
    assert!(!g.units.contains_key(&uid));
    assert_eq!(g.units[&guard].linked_to, None);
    assert_eq!(g.units[&guard].pos, here);
    assert!(!ai.overdue_settler_sites.contains_key(&uid));
}

#[cfg(any())]
fn a_link_does_not_defer_a_city_the_overdue_settler_can_found_here() {
    let (mut g, mut ai, uid, _) = linked_walk(LAND);
    let here = g.units[&uid].pos;
    adjacent_site(&mut g, (11, 8));
    fallback_tile(&mut g, here);
    assert_eq!(ai.overdue_settler_step(&mut g, 0, uid), Some(true));
    assert!(g.city_at(here).is_some());
}

#[cfg(any())]
fn an_ordinary_escort_or_a_settler_with_no_trip_keeps_its_link() {
    for case in 0..8 {
        let (mut g, mut ai, uid, guard) = linked_walk(LAND);
        let near = (11, 8);
        adjacent_site(&mut g, near);
        match case {
            0 => ai.disable_live_formationless_settler_shadow(),
            1 => Arc::make_mut(&mut g.host_observed).clear(),
            2 => g.units.get_mut(&uid).unwrap().moves_left = 0.0,
            3 => {
                ai.settler_walk_clock.insert(uid, (g.turn, g.turn, 0));
            }
            4 => Arc::make_mut(&mut g.blocked_city_sites).extend([near]),
            5 => {
                let cost = g.step_cost_for(uid, g.units[&uid].pos, near);
                g.units.get_mut(&uid).unwrap().moves_left = cost;
                g.board_written();
            }
            6 => {
                Arc::make_mut(&mut g.host_observed).remove(&near);
            }
            _ => {
                // The tile is legal but the order to found would fail.
                g.players[0].policies.insert(crate::name!("isolationism"));
            }
        }
        let _ = ai.overdue_settler_step(&mut g, 0, uid);
        assert_eq!(g.units[&uid].linked_to, Some(guard), "case {case}");
        assert_eq!(g.units[&guard].linked_to, Some(uid), "case {case}");
    }
}

#[cfg(any())]
fn a_held_distant_site_can_give_way_to_a_city_underfoot() {
    let (mut g, mut ai, uid) = coast(LAND);
    let here = g.units[&uid].pos;
    fallback_tile(&mut g, here);
    let since = g.turn - 3;
    assert_eq!(ai.overdue_city_this_turn(&g, 0, uid, LAND, since + 1), None);
    assert_eq!(ai.overdue_city_this_turn(&g, 0, uid, (11, 8), since), None);
    assert_eq!(
        ai.overdue_city_this_turn(&g, 0, uid, LAND, since),
        Some(here)
    );
    ai.overdue_settler_sites.insert(uid, (LAND, since));
    assert_eq!(ai.overdue_settler_step(&mut g, 0, uid), Some(true));
    assert!(g.city_at(here).is_some());
    assert!(!ai.overdue_settler_sites.contains_key(&uid));
}

#[cfg(any())]
fn the_nearby_alternative_must_be_legal_and_leave_a_move_to_found() {
    let (mut g, mut ai, uid) = coast(LAND);
    let near = (11, 8);
    let since = g.turn - 4;
    assert_eq!(ai.overdue_city_this_turn(&g, 0, uid, LAND, since), None);
    // The flat, empty, dry fixture values a distant bare site below
    // the walk margin. Put some productive land beside the city.
    adjacent_site(&mut g, near);
    let here = g.units[&uid].pos;
    let cost = g.step_cost_for(uid, here, near);
    g.units.get_mut(&uid).unwrap().moves_left = cost;
    g.board_written();
    assert_eq!(ai.overdue_city_this_turn(&g, 0, uid, LAND, since), None);
    g.units.get_mut(&uid).unwrap().moves_left = cost + 1.0;
    g.board_written();
    assert!(ai.settler_legal_sites_within(&g, 0, uid, 1).contains(&near));
    assert!(g.can_move(uid, near));
    assert_eq!(g.route_step(uid, near, 0), Some(near));
    assert!(ai.settle_value(&g, 0, near) > SETTLER_WALK_DEADLINE_STEP_MARGIN);

    assert_eq!(
        ai.overdue_city_this_turn(&g, 0, uid, LAND, since),
        Some(near)
    );
    ai.overdue_settler_sites.insert(uid, (LAND, since));
    assert_eq!(ai.overdue_settler_step(&mut g, 0, uid), Some(true));
    assert!(g.city_at(near).is_some());
}
