//! A Builder in town has a blocked assignment to the east and a farm to the west.

use super::*;
use std::sync::Arc;

const HOME: Pos = (5, 5);
const EAST: Pos = (6, 5);
const WEST: Pos = (4, 5);
const PLAN: GrandStrategy = GrandStrategy::Expansion;

fn fixture() -> (Game, AdvancedAi, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 91_515, 150, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.resource = None;
        tile.feature = None;
        tile.improvement = None;
        tile.river_edges = [false; 6];
    }
    let city = g.found_city_for(0, HOME, None);
    Arc::make_mut(&mut g.observed_city_worked_tiles).insert(city, vec![WEST]);
    g.players[0].techs.insert(crate::name!("irrigation"));
    g.players[1].is_barbarian = true;
    g.barb_pid = Some(1);
    g.at_war.extend([(0, 1), (1, 0)]);
    let uid = g.spawn_test_unit("builder", 0, HOME);
    let raider = g.spawn_test_unit("warrior", 1, (7, 5));
    assert!(g.player_can_see(0, (7, 5)));
    assert!(g.threat_reach(raider).contains(&EAST));
    assert!(!g.threat_reach(raider).contains(&WEST));
    let mut ai = AdvancedAi::new();
    ai.enable_builder_barbarian_safety();
    ai.enable_builders_work_through_raiders();
    ai.builder_targets.insert(uid, EAST);
    (g, ai, uid, raider)
}

#[test]
fn a_blocked_job_gives_way_to_the_worked_farm() {
    let (mut g, mut ai, uid, _) = fixture();
    let mut off = ai.clone();
    off.disable_builders_work_through_raiders();
    let mut reference = g.clone();
    assert!(!off.advanced_builder_step(&mut reference, 0, uid, PLAN));
    assert_eq!(reference.units[&uid].pos, HOME);
    let charges = g.units[&uid].charges;
    assert!(ai.advanced_builder_step(&mut g, 0, uid, PLAN));
    assert_eq!(g.units[&uid].pos, WEST);
    assert_eq!(g.map.tiles[&WEST].improvement, Some(crate::name!("farm")));
    assert_eq!(g.units[&uid].charges, charges - 1);
    assert!(!ai.builder_targets.contains_key(&uid));
}

#[test]
fn a_costly_step_keeps_the_job_without_spending_a_charge() {
    let (mut g, mut ai, uid, _) = fixture();
    g.players[0].techs.insert(crate::name!("mining"));
    g.map.tiles.get_mut(&WEST).unwrap().hills = true;
    let charges = g.units[&uid].charges;
    assert!(ai.builder_takes_nearby_work(&mut g, 0, uid, PLAN, EAST, &HashSet::new()));
    assert_eq!(g.units[&uid].pos, WEST);
    assert_eq!(g.units[&uid].moves_left, 0.0);
    assert_eq!(g.units[&uid].charges, charges);
    assert_eq!(ai.builder_targets[&uid], WEST);
    assert!(g.map.tiles[&WEST].improvement.is_none());
}

#[test]
fn the_last_charge_finishes_the_job_before_another_builder_can_take_it() {
    let (mut g, mut ai, uid, _) = fixture();
    g.units.get_mut(&uid).unwrap().charges = 1;
    assert!(ai.builder_takes_nearby_work(&mut g, 0, uid, PLAN, EAST, &HashSet::new()));
    assert!(!g.units.contains_key(&uid));
    assert!(!ai.builder_targets.contains_key(&uid));
    let second = g.spawn_test_unit("builder", 0, HOME);
    assert!(!ai.builder_takes_nearby_work(&mut g, 0, second, PLAN, EAST, &HashSet::new()));
    assert_eq!(g.units[&second].pos, HOME);
}

#[test]
fn a_route_that_still_works_keeps_the_original_job() {
    let (mut g, mut ai, uid, raider) = fixture();
    g.remove_unit(raider);
    assert!(ai.advanced_builder_step(&mut g, 0, uid, PLAN));
    assert_eq!(g.units[&uid].pos, EAST);
    assert_eq!(ai.builder_targets[&uid], EAST);
}

fn stalled_job() -> (Game, AdvancedAi, u32, Pos) {
    let (mut g, mut ai, uid, raider) = fixture();
    g.remove_unit(raider);
    let site = (7, 5);
    let city = g.player_city_ids(0)[0];
    g.map.tiles.get_mut(&site).unwrap().owner_city = Some(city);
    if !g.cities[&city].owned_tiles.contains(&site) {
        g.cities.get_mut(&city).unwrap().owned_tiles.push(site);
    }
    ai.builder_targets.insert(uid, site);
    for turn in 60..63 {
        g.turn = turn;
        for _ in 0..3 {
            ai.reconcile_commitments(&mut g, 0);
            assert!(!ai.builder_job_has_stalled(&g, uid, site));
        }
    }
    g.turn = 63;
    (g, ai, uid, site)
}

#[test]
fn a_job_with_no_progress_gives_way_to_nearby_work_before_another_step() {
    let (mut g, mut ai, uid, site) = stalled_job();
    assert!(ai.builder_job_has_stalled(&g, uid, site));
    let mut off = ai.clone();
    off.disable_builders_work_through_raiders();
    let mut reference = g.clone();
    assert!(off.advanced_builder_step(&mut reference, 0, uid, PLAN));
    assert_eq!(off.builder_targets.get(&uid), Some(&site));
    assert!(ai.advanced_builder_step(&mut g, 0, uid, PLAN));
    assert_eq!(g.map.tiles[&WEST].improvement, Some(crate::name!("farm")));
    assert_eq!(g.units[&uid].pos, WEST);
}

#[test]
fn a_stalled_walk_does_not_spend_a_charge_on_unworked_wheat() {
    let (mut g, mut ai, uid, site) = stalled_job();
    let city = g.player_city_ids(0)[0];
    g.map.tiles.get_mut(&WEST).unwrap().resource = Some(crate::name!("wheat"));
    Arc::make_mut(&mut g.observed_city_worked_tiles).insert(city, vec![HOME]);
    let charges = g.units[&uid].charges;
    assert!(ai.builder_job_has_stalled(&g, uid, site));
    assert!(!ai.builder_takes_nearby_work(&mut g, 0, uid, PLAN, site, &HashSet::new()));
    assert_eq!(g.units[&uid].charges, charges);
    assert_eq!(g.units[&uid].pos, HOME);
}

#[test]
fn a_detour_must_leave_movement_to_work_the_tile() {
    let (mut g, mut ai, uid, site) = stalled_job();
    g.players[0].techs.insert(crate::name!("mining"));
    g.map.tiles.get_mut(&WEST).unwrap().hills = true;
    assert!(g.can_move(uid, WEST));
    assert!(g.step_cost_for(uid, HOME, WEST) >= g.units[&uid].moves_left);
    assert!(!ai.builder_takes_nearby_work(&mut g, 0, uid, PLAN, site, &HashSet::new()));
    assert_eq!(g.units[&uid].pos, HOME);
    assert!(ai.advanced_builder_step(&mut g, 0, uid, PLAN));
    assert_eq!(ai.builder_targets.get(&uid), Some(&site));
}

#[test]
fn the_live_war_reach_policy_also_breaks_a_stalled_march() {
    let (mut g, mut ai, uid, site) = stalled_job();
    ai.disable_builder_barbarian_safety();
    ai.enable_builders_dodge_the_war_reach();
    assert!(ai.builder_reach_safety_on());
    assert!(ai.builder_job_has_stalled(&g, uid, site));
    assert!(ai.advanced_builder_step(&mut g, 0, uid, PLAN));
    assert_eq!(g.map.tiles[&WEST].improvement, Some(crate::name!("farm")));
    assert_eq!(g.units[&uid].pos, WEST);
}

#[test]
fn same_turn_replans_new_jobs_progress_and_stale_records_do_not_count() {
    let (mut g, ai, uid, site) = stalled_job();
    assert!(!ai.builder_job_has_stalled(&g, uid, (7, 4)));
    g.turn = 64;
    assert!(!ai.builder_job_has_stalled(&g, uid, site));
    g.turn = 63;
    g.apply(
        0,
        &Action::Move {
            unit: uid,
            to: EAST,
        },
    )
    .unwrap();
    assert!(!ai.builder_job_has_stalled(&g, uid, site));
}

#[test]
fn a_stalled_job_can_still_move_if_nothing_nearby_is_available() {
    let (mut g, mut ai, uid, site) = stalled_job();
    g.map.tiles.get_mut(&WEST).unwrap().improvement = Some(crate::name!("farm"));
    assert!(ai.advanced_builder_step(&mut g, 0, uid, PLAN));
    assert_eq!(ai.builder_targets[&uid], site);
    assert_ne!(g.units[&uid].pos, HOME);
}

#[test]
fn no_detour_onto_a_reserved_tile_or_with_a_partial_move() {
    let (mut g, mut ai, uid, _) = fixture();
    assert!(!ai.builder_takes_nearby_work(&mut g, 0, uid, PLAN, EAST, &HashSet::from([WEST])));
    g.units.get_mut(&uid).unwrap().moves_left = 1.0;
    assert!(!ai.builder_takes_nearby_work(&mut g, 0, uid, PLAN, EAST, &HashSet::new()));
    assert_eq!(g.units[&uid].pos, HOME);
    assert_eq!(ai.builder_targets[&uid], EAST);
}

#[test]
fn a_second_raider_or_a_war_keeps_the_hold() {
    let (mut g, mut ai, uid, _) = fixture();
    let second = g.spawn_test_unit("warrior", 1, (3, 5));
    assert!(g.threat_reach(second).contains(&WEST));
    assert!(!ai.builder_takes_nearby_work(&mut g, 0, uid, PLAN, EAST, &HashSet::new()));
    g.remove_unit(second);
    g.players[1].is_barbarian = false;
    g.barb_pid = None;
    assert!(!ai.builder_takes_nearby_work(&mut g, 0, uid, PLAN, EAST, &HashSet::new()));
    assert_eq!(g.units[&uid].pos, HOME);
}

#[test]
fn plain_idle_ground_is_left_alone_but_a_resource_can_be_connected() {
    let (mut g, mut ai, uid, _) = fixture();
    let city = g.player_city_ids(0)[0];
    Arc::make_mut(&mut g.observed_city_worked_tiles).insert(city, Vec::new());
    assert!(!ai.builder_takes_nearby_work(&mut g, 0, uid, PLAN, EAST, &HashSet::new()));
    g.map.tiles.get_mut(&WEST).unwrap().resource = Some(crate::name!("wheat"));
    assert!(ai.builder_takes_nearby_work(&mut g, 0, uid, PLAN, EAST, &HashSet::new()));
    assert_eq!(g.units[&uid].pos, WEST);
}
