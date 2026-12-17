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
fn a_route_that_still_works_keeps_the_original_job() {
    let (mut g, mut ai, uid, raider) = fixture();
    g.remove_unit(raider);
    assert!(ai.advanced_builder_step(&mut g, 0, uid, PLAN));
    assert_eq!(g.units[&uid].pos, EAST);
    assert_eq!(ai.builder_targets[&uid], EAST);
}
