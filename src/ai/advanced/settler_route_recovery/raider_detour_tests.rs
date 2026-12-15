//! A guarded march cannot use a plot the bridge will refuse.
use super::super::civilian_safety::REACH_SCAN_RADIUS;
use super::*;
use std::sync::Arc;

const HERE: Pos = (6, 6);
const DIRECT: Pos = (7, 6);
const SITE: Pos = (12, 6);

fn march(kind: &str) -> (Game, AdvancedAi, u32, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 6_293, 250, 0, true);
    g.current = 0;
    g.clear_mirror_cities();
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
        tile.cliff_edges = [false; 6];
        tile.river_edges = [false; 6];
    }
    let uid = g.spawn_test_unit("settler", 0, HERE);
    let guard = g.spawn_test_unit("swordsman", 0, HERE);
    let barb = g.barb_pid.unwrap();
    let raider = if kind == "warrior" { (9, 4) } else { (10, 3) };
    let enemy = g.spawn_test_unit(kind, barb, raider);
    g.host_observed = Arc::new([raider].into_iter().collect());
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    let mut ai = AdvancedAi::new();
    ai.enable_live_bridge();
    ai.settlement_safety = true;
    ai.settler_targets.insert(uid, SITE);
    ai.settler_guards.insert(uid, guard);
    (g, ai, uid, guard, enemy)
}

fn leg(g: &Game, ai: &AdvancedAi, uid: u32, site: Pos) -> RaiderLeg {
    let reach = ai.barbarian_reach(g, 0, HERE, REACH_SCAN_RADIUS);
    ai.settler_raider_detour(g, 0, uid, DIRECT, site, &reach)
}

fn alternative(g: &Game, ai: &AdvancedAi, uid: u32) -> Option<Pos> {
    match leg(g, ai, uid, SITE) {
        RaiderLeg::Around { step, .. } => Some(step),
        _ => None,
    }
}

#[cfg(any())]
fn a_stacked_pair_keeps_its_site_and_walks_outside_the_capture_floor() {
    let (mut g, mut ai, uid, guard, enemy) = march("warrior");
    assert_eq!(g.route_step(uid, SITE, 0), Some(DIRECT));
    assert!(g.unit_visible_to(enemy, 0));
    let reach = ai.barbarian_reach(&g, 0, HERE, REACH_SCAN_RADIUS);
    assert!(reach.covers(&g, DIRECT));
    let step = alternative(&g, &ai, uid).expect("route round the south");
    assert!(!reach.covers(&g, step));
    assert!(g.wdist(step, SITE) <= g.wdist(HERE, SITE));
    assert!(ai.settler_step_out_of_reach(&mut g, 0, uid, SITE));
    assert_eq!(g.units[&uid].pos, step);
    assert_eq!(g.units[&guard].pos, step);
    assert_eq!(ai.settler_targets.get(&uid), Some(&SITE));
}

#[cfg(any())]
fn a_spent_guard_a_capture_scar_or_a_blocked_destination_rules_out_the_detour() {
    let (mut g, mut ai, uid, guard, _) = march("warrior");
    let step = alternative(&g, &ai, uid).unwrap();
    g.units.get_mut(&guard).unwrap().moves_left = 0.0;
    assert_eq!(alternative(&g, &ai, uid), None);
    g.units.get_mut(&guard).unwrap().moves_left = 2.0;
    ai.settler_capture_scars.insert(step, g.turn + 1);
    assert_ne!(alternative(&g, &ai, uid), Some(step));
    ai.settler_capture_scars.clear();
    for pos in g.nbrs(SITE) {
        g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
    }
    assert_eq!(alternative(&g, &ai, uid), None);
}

#[cfg(any())]
fn native_routes_refusals_and_founding_legs_keep_their_own_rules() {
    let (mut g, mut ai, uid, _, _) = march("warrior");
    let first = alternative(&g, &ai, uid).unwrap();
    ai.settler_targets.insert(uid, DIRECT);
    assert_eq!(alternative(&g, &ai, uid), None);
    assert_eq!(leg(&g, &ai, uid, DIRECT), RaiderLeg::Ordinary);
    ai.settler_targets.insert(uid, SITE);
    ai.enable_live_move_refusal_break();
    ai.base
        .move_refusal_blocks
        .insert(uid, (DIRECT, g.turn + 2));
    assert_eq!(alternative(&g, &ai, uid), Some(first));
    ai.base.move_refusal_blocks.insert(uid, (first, g.turn + 2));
    assert_ne!(alternative(&g, &ai, uid), Some(first));
    ai.base.move_refusal_blocks.insert(uid, (SITE, g.turn + 2));
    assert_eq!(alternative(&g, &ai, uid), None);
    ai.base.move_refusal_blocks.clear();
    g.host_observed = Arc::default();
    assert_eq!(alternative(&g, &ai, uid), None);
}

#[cfg(any())]
fn a_guard_can_leave_the_radius_with_its_settler_but_cannot_redirect_a_retreat() {
    let (mut g, mut ai, uid, _, old) = march("warrior");
    g.remove_unit(old);
    let pos = (8, 4);
    let barb = g.barb_pid.unwrap();
    g.spawn_test_unit("warrior", barb, pos);
    g.host_observed = Arc::new([pos].into_iter().collect());
    let reach = ai.barbarian_reach(&g, 0, HERE, REACH_SCAN_RADIUS);
    assert!(reach.covers(&g, HERE));
    let step = alternative(&g, &ai, uid).unwrap();
    assert!(!reach.covers(&g, step));
    ai.settler_guards.remove(&uid);
    assert_eq!(leg(&g, &ai, uid, SITE), RaiderLeg::Ordinary);
}

#[cfg(any())]
fn a_refused_exit_does_not_send_a_safe_pair_back_into_the_veto() {
    let (mut g, mut ai, uid, _, _) = march("warrior");
    let first = alternative(&g, &ai, uid).unwrap();
    for pos in g.nbrs(HERE) {
        if pos != DIRECT && pos != first {
            g.map.tiles.get_mut(&pos).unwrap().terrain = crate::name!("mountain");
        }
    }
    ai.enable_live_move_refusal_break();
    ai.base.move_refusal_blocks.insert(uid, (first, g.turn + 2));
    assert_eq!(leg(&g, &ai, uid, SITE), RaiderLeg::Stop);
    ai.base.move_refusal_blocks.clear();
    assert_eq!(alternative(&g, &ai, uid), Some(first));
}

#[cfg(any())]
fn a_second_frame_that_rejects_the_side_step_keeps_the_pair_off_the_held_tile() {
    let (mut g, mut ai, uid, guard, _) = march("warrior");
    let step = alternative(&g, &ai, uid).unwrap();
    // t113 of civvis-t11-20261206T051152Z. The next frame still showed
    // the pair at the origin, but the earlier walk had visited the detour.
    ai.base.record_path_step(&g, uid, step);
    assert!(!ai.base.path_step_allowed(&g, uid, HERE, step, false));
    assert!(!ai.settler_step_out_of_reach(&mut g, 0, uid, SITE));
    assert_eq!(g.units[&uid].pos, HERE);
    assert_eq!(g.units[&guard].pos, HERE);
    assert_eq!(ai.settler_targets.get(&uid), Some(&SITE));
}

#[cfg(any())]
fn a_second_step_cannot_lose_the_first_move_when_the_detour_is_blocked() {
    let (mut g, ai, uid, guard, _) = march("warrior");
    g.units.get_mut(&guard).unwrap().moves_left = 0.0;
    assert_eq!(leg(&g, &ai, uid, SITE), RaiderLeg::Ordinary);
    g.units.get_mut(&uid).unwrap().moved = true;
    assert_eq!(leg(&g, &ai, uid, SITE), RaiderLeg::Stop);
}

#[cfg(any())]
fn a_skirmisher_or_ranger_is_checked_at_three_tiles_but_a_scout_is_separate() {
    for kind in ["scout", "skirmisher", "ranger"] {
        let (mut g, ai, uid, _, raider) = march(kind);
        let pos = g.units[&raider].pos;
        for neighbor in g.nbrs(pos) {
            g.map.tiles.get_mut(&neighbor).unwrap().terrain = crate::name!("mountain");
        }
        assert_eq!(g.wdist(pos, DIRECT), 3);
        assert!(!g.threat_reach(raider).contains(&DIRECT));
        assert_eq!(
            alternative(&g, &ai, uid).is_some(),
            kind != "scout",
            "{kind}"
        );
        assert!(
            !ai.military_raider_reach(&g, 0, HERE, REACH_SCAN_RADIUS)
                .covers(&g, DIRECT),
            "{kind}"
        );
    }
}
