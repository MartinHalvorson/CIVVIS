//! Exercise the recovery job through ordinary Builder planning and host reads.

use super::*;
use std::sync::Arc;

const HOME: Pos = (5, 5);
const FARM: Pos = (6, 5);
const PLAN: GrandStrategy = GrandStrategy::Expansion;

fn fixture() -> (Game, AdvancedAi, u32, u32) {
    let mut g = Game::new_full(2, 24, 16, 91_515, 150, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.resource = None;
        tile.feature = None;
        tile.improvement = None;
    }
    let city = g.found_city_for(0, HOME, None);
    for pos in g.cities[&city].owned_tiles.clone() {
        if pos != HOME {
            g.map.tiles.get_mut(&pos).unwrap().improvement = Some(crate::name!("farm"));
        }
    }
    g.map.tiles.get_mut(&FARM).unwrap().pillaged = true;
    Arc::make_mut(&mut g.observed_city_worked_tiles).insert(city, vec![FARM]);
    let uid = g.spawn_test_unit("builder", 0, HOME);
    g.units.get_mut(&uid).unwrap().charges = 1;
    let mut ai = AdvancedAi::new();
    ai.enable_builders_work_through_raiders();
    (g, ai, uid, city)
}

#[test]
fn an_idle_builder_walks_and_repairs_without_spending_its_last_charge() {
    let (mut g, mut ai, uid, _) = fixture();
    let mut off = ai.clone();
    off.disable_builders_work_through_raiders();
    assert!(!off.advanced_builder_step(&mut g.clone(), 0, uid, PLAN));
    assert!(ai.advanced_builder_step(&mut g, 0, uid, PLAN));
    assert_eq!(g.units[&uid].pos, FARM);
    assert_eq!(g.units[&uid].charges, 1);
    assert_eq!(g.units[&uid].moves_left, 0.0);
    assert!(!g.map.tiles[&FARM].pillaged);
    assert!(!ai.builder_targets.contains_key(&uid));
}
