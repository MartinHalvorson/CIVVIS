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
    if keep {}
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
