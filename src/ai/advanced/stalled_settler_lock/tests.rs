use super::*;
use crate::ai::advanced::stalled_settler_site::STALLED_SETTLER_WALK_STANDARD;
use crate::ai::advanced::test_support::opt_in_off_in_both_controllers;

/// Seat 0 with a capital at (3, 8) and a Settler three tiles out at (6, 8),
/// too near the capital to found underfoot; open grassland everywhere.
fn board() -> (Game, u32) {
    let mut g = Game::new_full(2, 30, 18, 7926, 250, 1, true);
    g.current = 0;
    g.clear_mirror_cities();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.hills = false;
        tile.resource = None;
        tile.river_edges = [true; 6];
    }
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    let capital = g.spawn_test_unit("settler", 0, (3, 8));
    g.apply(0, &Action::FoundCity { unit: capital }).unwrap();
    let uid = g.spawn_test_unit("settler", 0, (6, 8));
    (g, uid)
}

fn allowance(g: &Game) -> u32 {
    g.standard_duration(STALLED_SETTLER_WALK_STANDARD).max(1)
}

/// The next turn: the clock is one turn further out and the Settler has its
/// moves back.
fn next_turn(g: &mut Game, ai: &mut AdvancedAi, uid: u32) {
    g.turn += 1;
    let out = ai
        .settler_walk_clock
        .get(&uid)
        .map_or(0, |(_, _, out)| *out)
        + 1;
    ai.settler_walk_clock.insert(uid, (1, g.turn, out));
    let moves = g.unit_max_moves(uid);
    g.units.get_mut(&uid).unwrap().moves_left = moves;
}

/// Raiders on the open tiles beside `site`; returns how many were placed.
fn raiders_beside(g: &mut Game, site: Pos, keep_clear: Pos) -> usize {
    let barb = g.barb_pid.expect("a barbarian seat");
    let mut placed = 0;
    for pos in g.wdisk(site, 1) {
        if pos == site || pos == keep_clear || placed >= 2 {
            continue;
        }
        let open = g.city_at(pos).is_none() && g.unit_ids_at(pos).is_empty();
        if open {
            g.spawn_test_unit("warrior", barb, pos);
            placed += 1;
        }
    }
    placed
}

/// A stalled Settler past its allowance, with the stalled rule's first
/// pick taken: `(game, ai, settler, site)`.
fn stalled_with_a_pick(keep: bool) -> (Game, AdvancedAi, u32, Pos) {
    let (mut g, uid) = board();
    let mut ai = AdvancedAi::new();
    ai.enable_stalled_settler_takes_a_safe_site();
    if keep {
        ai.enable_stalled_settler_keeps_its_safe_site();
    }
    g.turn += 1;
    ai.settler_walk_clock
        .insert(uid, (1, g.turn, allowance(&g) + 1));
    let here = g.units[&uid].pos;
    assert!(
        !g.can_found_city(uid),
        "fixture: too near the capital to found"
    );
    let (site, _) = ai
        .stalled_settler_site(&g, 0, uid)
        .expect("fixture: a safe legal site within four tiles");
    assert_ne!(site, here);
    assert!(ai.stalled_settler_step(&mut g, 0, uid).is_some());
    assert_eq!(ai.settler_targets.get(&uid), Some(&site));
    // The step may have reached the site; put the Settler back where it
    // stood so the next turn still has a walk to make.
    g.relocate(uid, here);
    (g, ai, uid, site)
}

#[cfg(any())]
fn stalled_settler_keeps_its_safe_site_is_opt_in() {
    opt_in_off_in_both_controllers("stalled-settler-keeps-its-safe-site", |ai| {
        ai.stalled_settler_keeps_its_safe_site
    });
}

/// The finding: raiders move up beside the stalled pick. Stock, the rule
/// drops the site (its ground is over the step-risk limit) and the Settler
/// is handed another; under the gene it keeps the site it named.
#[cfg(any())]
fn raiders_beside_the_pick_do_not_send_the_settler_elsewhere() {
    for keep in [false, true] {
        let (mut g, mut ai, uid, site) = stalled_with_a_pick(keep);
        assert_eq!(
            ai.stalled_settler_locks.get(&uid).map(|(pos, _)| *pos),
            keep.then_some(site),
            "only the gene locks the pick"
        );
        next_turn(&mut g, &mut ai, uid);
        let here = g.units[&uid].pos;
        assert!(raiders_beside(&mut g, site, here) > 0);
        let visible = ai.battlefront_visibility(&g, 0);
        assert!(
            ai.settlement_tile_risk(&g, 0, Some(uid), site, &visible) > SETTLER_STEP_RISK_LIMIT,
            "fixture: the raiders put the site over the step-risk limit"
        );
        let acted = ai.stalled_settler_step(&mut g, 0, uid);
        // Kept: still walking to the site, or founded on it.
        let kept = acted.is_some()
            && (ai.settler_targets.get(&uid) == Some(&site) || g.city_at(site).is_some());
        assert_eq!(kept, keep, "keep={keep}: acted {acted:?}");
        if keep && g.city_at(site).is_none() {
            assert_eq!(
                ai.stalled_settler_locks.get(&uid).map(|(pos, _)| *pos),
                Some(site)
            );
        }
    }
}

/// A lock that never clears is released after its limit and the site set
/// aside for this Settler, so the stalled rule picks again.
#[cfg(any())]
fn a_lock_is_released_after_its_limit() {
    let (mut g, mut ai, uid, site) = stalled_with_a_pick(true);
    let limit = g.standard_duration(STALLED_SETTLER_LOCK_STANDARD).max(1);
    let here = g.units[&uid].pos;
    raiders_beside(&mut g, site, here);
    for _ in 0..limit {
        next_turn(&mut g, &mut ai, uid);
    }
    let _ = ai.stalled_settler_step(&mut g, 0, uid);
    assert_ne!(
        ai.stalled_settler_locks.get(&uid).map(|(pos, _)| *pos),
        Some(site),
        "the old lock is gone"
    );
    assert!(ai.settler_site_is_dead(uid, site), "the site is set aside");
}

/// A city founded beside the locked site breaks its legality: the lock is
/// released and the Settler is not walked onto an illegal plot.
#[cfg(any())]
fn a_site_that_fails_a_founding_guard_releases_the_lock() {
    let (mut g, mut ai, uid, site) = stalled_with_a_pick(true);
    next_turn(&mut g, &mut ai, uid);
    let here = g.units[&uid].pos;
    let near = g
        .wring(site, 2)
        .into_iter()
        .find(|pos| {
            *pos != here
                && g.city_at(*pos).is_none()
                && g.unit_ids_at(*pos).is_empty()
                && g.wdist(*pos, (3, 8)) >= 4
        })
        .expect("room for a second city");
    let founder = g.spawn_test_unit("settler", 1, near);
    g.current = 1;
    g.apply(1, &Action::FoundCity { unit: founder }).unwrap();
    g.current = 0;
    assert!(!ai.stalled_settler_lock_holds(&g, 0, uid, site));
    let _ = ai.stalled_settler_step(&mut g, 0, uid);
    assert_ne!(ai.settler_targets.get(&uid), Some(&site));
    assert_ne!(
        ai.stalled_settler_locks.get(&uid).map(|(pos, _)| *pos),
        Some(site)
    );
}
