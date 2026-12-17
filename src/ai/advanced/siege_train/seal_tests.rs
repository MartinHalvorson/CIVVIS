//! `siege-budget-projects-the-seal`: a city whose ring is sealed does not
//! heal (`Game::city_under_siege`), so on the siege's entry reads a train
//! with the melee bodies to seal the ring prices the city at no heal. Live
//! Immortal Jenne (civvis-20261013T184508Z) held turns 111-117 with seven to
//! nine units at 23.7-65.0 turns, its ring 0/6 sealed.

use super::tests::{at_distance, ring_of, walled_city};
use super::*;

/// `walled_city` on flat dry grassland with no river near, at war.
fn open_ground() -> (Game, u32) {
    let (mut g, cid) = walled_city();
    let city = g.cities[&cid].pos;
    for pos in g.wdisk(city, 4) {
        if let Some(tile) = g.map.tiles.get_mut(&pos) {
            if pos != city {
                tile.terrain = crate::name!("grassland");
                tile.feature = None;
                tile.hills = false;
            }
            tile.river_edges = [false; 6];
        }
    }
    g.at_war.insert((0, 1));
    (g, cid)
}

/// `open_ground` with no wall pool and a City Center of 45, so one
/// Crossbowman's shot (23 after the district penalty) falls short of the
/// open ring's heal of 20 and the shipped budget reads it infinite.
fn open_city() -> (Game, u32) {
    let (mut g, cid) = open_ground();
    g.cities.get_mut(&cid).unwrap().wall_hp = 0;
    std::sync::Arc::make_mut(&mut g.observed_city_max_wall_hp).insert(cid, 0);
    std::sync::Arc::make_mut(&mut g.observed_city_strength).insert(cid, 45.0);
    std::sync::Arc::make_mut(&mut g.observed_city_ranged_strength).insert(cid, 40.0);
    (g, cid)
}

fn budget_reader(gene: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    ai.enable_siege_budget_counts_what_fires();
    ai.enable_siege_positive_damage_budget();
    if gene {}
    ai
}

/// `count` Men-at-Arms three tiles out, off the ring.
fn melee(g: &mut Game, cid: u32, count: usize) -> Vec<u32> {
    let spots = at_distance(g, cid, 3);
    (0..count)
        .map(|i| g.spawn_unit("man_at_arms", 0, spots[i * 3]))
        .collect()
}

#[test]
fn a_walled_target_with_a_breaker_prices_its_city_phase_at_no_heal() {
    let (mut g, cid) = open_ground();
    assert!(g.cities[&cid].wall_hp > 0, "fixture: walls stand");
    let mut force: Vec<u32> = at_distance(&g, cid, 2)
        .into_iter()
        .take(2)
        .map(|pos| g.spawn_unit("catapult", 0, pos))
        .collect();
    force.extend(melee(&mut g, cid, 2));
    let (shipped, _) = budget_reader(false)
        .conversion_siege_entry_budget(&g, 0, cid, &force, 5)
        .unwrap();
    let (turns, _) = budget_reader(true)
        .conversion_siege_entry_budget(&g, 0, cid, &force, 5)
        .unwrap();
    assert!(turns.is_finite(), "{turns}");
    assert!(
        turns < shipped,
        "the city phase loses its heal: {turns} against {shipped}"
    );
}
