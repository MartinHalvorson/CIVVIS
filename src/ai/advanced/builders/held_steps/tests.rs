//! Same Builder, same board. Only the host's earlier refusal changes.

use super::*;
use std::sync::Arc;

const HOME: Pos = (5, 5);
const EAST: Pos = (6, 5);
const WEST: Pos = (4, 5);
const PLAN: GrandStrategy = GrandStrategy::Expansion;
const ID: i64 = 3_801_092;

fn scenario() -> (Game, AdvancedAi, u32) {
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
    Arc::make_mut(&mut g.observed_city_worked_tiles).insert(city, vec![EAST, WEST]);
    g.host_observed = Arc::new([HOME, EAST, WEST].into());
    g.players[0].techs.insert(crate::name!("irrigation"));
    let uid = g.spawn_test_unit("builder", 0, HOME);
    let mut ai = AdvancedAi::new();
    ai.enable_builders_work_through_raiders();
    ai.builder_targets.insert(uid, EAST);
    (g, ai, uid)
}

fn hold(ai: &mut AdvancedAi, g: &Game, uid: u32, native: i64, pos: Pos) {
    ai.observe_held_builder_steps(
        g,
        &BTreeMap::from([(uid, ID)]),
        &BTreeSet::from([(native, crate::hex::axial_to_offset(pos.0, pos.1))]),
    );
}

#[cfg(any())]
fn the_held_builder_takes_the_other_worked_tile() {
    let (mut g, mut ai, uid) = scenario();
    let mut control = g.clone();
    assert!(ai.clone().advanced_builder_step(&mut control, 0, uid, PLAN));
    assert_eq!(control.units[&uid].pos, EAST);
    let charges = g.units[&uid].charges;
    hold(&mut ai, &g, uid, ID, EAST);
    assert!(ai.advanced_builder_step(&mut g, 0, uid, PLAN));
    assert_eq!(g.units[&uid].pos, WEST);
    assert_eq!(g.units[&uid].charges, charges - 1);
    assert_eq!(g.map.tiles[&WEST].improvement.as_deref(), Some("farm"));
}

#[cfg(any())]
fn unrelated_receipts_and_the_next_frame_have_no_effect() {
    let (g, mut ai, uid) = scenario();
    let held = |ai: &mut AdvancedAi| {
        ai.work_after_held_step(&mut g.clone(), 0, uid, PLAN, &FastSet::default())
    };
    hold(&mut ai, &g, uid, ID + 1, EAST);
    assert!(!held(&mut ai));
    hold(&mut ai, &g, uid, ID, EAST);
    assert!(held(&mut ai.clone()));
    ai.observe_held_builder_steps(&g, &BTreeMap::new(), &BTreeSet::new());
    assert!(!held(&mut ai));
}

#[cfg(any())]
fn the_retry_respects_reservations_visibility_movement_and_danger() {
    let (mut g, mut ai, uid) = scenario();
    hold(&mut ai, &g, uid, ID, EAST);
    assert!(!ai.work_after_held_step(&mut g, 0, uid, PLAN, &FastSet::from_iter([WEST])));
    let mut fog = g.clone();
    Arc::make_mut(&mut fog.host_observed).remove(&WEST);
    assert!(!ai.work_after_held_step(&mut fog, 0, uid, PLAN, &FastSet::default()));
    let mut partial = g.clone();
    partial.units.get_mut(&uid).unwrap().moves_left = 1.0;
    assert!(!ai.work_after_held_step(&mut partial, 0, uid, PLAN, &FastSet::default()));
    g.players[1].is_barbarian = true;
    g.barb_pid = Some(1);
    g.at_war.extend([(0, 1), (1, 0)]);
    let raider = g.spawn_test_unit("warrior", 1, (3, 5));
    assert!(g.threat_reach(raider).contains(&WEST));
    assert!(!ai.work_after_held_step(&mut g, 0, uid, PLAN, &FastSet::default()));
    assert_eq!(g.units[&uid].pos, HOME);
}

#[cfg(any())]
fn held_builder_redirects_during_distant_major_war_and_avoids_nearby_enemy() {
    let (mut g, mut ai, uid) = scenario();
    g.at_war.extend([(0, 1), (1, 0)]);
    hold(&mut ai, &g, uid, ID, EAST);

    // Frozen rivals keep the legacy major-war bailout.
    let mut frozen_g = g.clone();
    let mut frozen = ai.clone();
    frozen.rival_rules_frozen = true;
    assert!(!frozen.work_after_held_step(&mut frozen_g, 0, uid, PLAN, &FastSet::default()));

    // With no major-war soldier threatening WEST, live planning redirects there.
    let mut safe_g = g.clone();
    assert!(ai
        .clone()
        .work_after_held_step(&mut safe_g, 0, uid, PLAN, &FastSet::default()));
    assert_eq!(safe_g.units[&uid].pos, WEST);

    // A visible major-war soldier within reach of WEST still blocks the redirect.
    let mut danger_g = g.clone();
    danger_g.spawn_test_unit("warrior", 1, (3, 5));
    assert!(!ai.work_after_held_step(&mut danger_g, 0, uid, PLAN, &FastSet::default()));
    assert_eq!(danger_g.units[&uid].pos, HOME);
}

#[cfg(any())]
fn held_builder_falls_back_to_safe_unworked_tile_when_no_worked_tile_is_free() {
    let (mut g, mut ai, uid) = scenario();
    let city = g.city_at(HOME).unwrap();
    // Only EAST is worked; WEST is owned and observed but unworked.
    Arc::make_mut(&mut g.observed_city_worked_tiles).insert(city, vec![EAST]);
    hold(&mut ai, &g, uid, ID, EAST);

    let mut frozen = ai.clone();
    frozen.rival_rules_frozen = true;
    assert!(!frozen.work_after_held_step(&mut g.clone(), 0, uid, PLAN, &FastSet::default()));

    assert!(ai.work_after_held_step(&mut g, 0, uid, PLAN, &FastSet::default()));
    assert_eq!(g.units[&uid].pos, WEST);
}

#[cfg(any())]
fn a_held_builder_can_repair_the_other_farm_without_spending_a_charge() {
    let (mut g, mut ai, uid) = scenario();
    let farm = g.map.tiles.get_mut(&WEST).unwrap();
    farm.improvement = Some(crate::name!("farm"));
    farm.pillaged = true;
    assert_eq!(g.repairable_improvement_owner(WEST), Some(0));
    let charges = g.units[&uid].charges;
    let retry = |ai: &mut AdvancedAi, game: &mut Game| {
        ai.work_after_held_step(game, 0, uid, PLAN, &FastSet::default())
    };
    assert!(!retry(&mut ai, &mut g));
    hold(&mut ai, &g, uid, ID, EAST);
    let mut frozen = ai.clone();
    frozen.rival_rules_frozen = true;
    assert!(!retry(&mut frozen, &mut g.clone()));
    let mut both_held = ai.clone();
    both_held
        .held_builder_steps
        .get_mut(&uid)
        .unwrap()
        .1
        .insert(WEST);
    assert!(!retry(&mut both_held, &mut g.clone()));
    let mut flooded = g.clone();
    flooded.map.tiles.get_mut(&WEST).unwrap().flooded = true;
    assert!(!retry(&mut ai, &mut flooded));
    let mut refused = g.clone();
    Arc::make_mut(&mut refused.blocked_improvements)
        .entry(WEST)
        .or_default()
        .insert(crate::name!("repair"));
    assert!(!retry(&mut ai, &mut refused));
    let mut unseen = g.clone();
    Arc::make_mut(&mut unseen.host_observed).remove(&WEST);
    assert!(!retry(&mut ai, &mut unseen));
    assert!(!ai.work_after_held_step(&mut g, 0, uid, PLAN, &FastSet::from_iter([WEST])));
    let mut danger = g.clone();
    danger.at_war.extend([(0, 1), (1, 0)]);
    danger.spawn_test_unit("warrior", 1, (3, 5));
    assert!(!retry(&mut ai, &mut danger));
    assert!(retry(&mut ai, &mut g));
    assert_eq!(g.units[&uid].pos, WEST);
    assert_eq!(g.units[&uid].charges, charges);
    assert!(!g.map.tiles[&WEST].pillaged);
    assert!(!ai.builder_targets.contains_key(&uid));
}
