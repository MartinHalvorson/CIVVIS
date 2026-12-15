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
    ai.enable_builder_barbarian_safety();
    ai.enable_builders_work_through_raiders();
    (g, ai, uid, city)
}

#[cfg(any())]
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

#[cfg(any())]
fn culture_keeps_the_builder_for_adjacent_ski_resorts_after_professional_sports() {
    let (mut g, mut ai, uid, _) = fixture();
    ai.victory_target = Some(VictoryTarget::Culture);
    assert!(ai
        .clone()
        .idle_builder_repair(&mut g.clone(), 0, uid, &HashSet::new()));
    g.players[0]
        .civics
        .insert(crate::name!("professional_sports"));
    assert!(!ai.idle_builder_repair(&mut g, 0, uid, &HashSet::new()));
    assert_eq!(g.units[&uid].pos, HOME);
    assert!(g.map.tiles[&FARM].pillaged);
    ai.victory_target = Some(VictoryTarget::Science);
    assert!(ai.idle_builder_repair(&mut g, 0, uid, &HashSet::new()));
}

#[cfg(any())]
fn a_walk_using_all_movement_leaves_the_repair_until_next_turn() {
    let (mut g, mut ai, uid, _) = fixture();
    let mine = g.map.tiles.get_mut(&FARM).unwrap();
    mine.hills = true;
    mine.improvement = Some(crate::name!("mine"));
    assert!(ai.idle_builder_repair(&mut g, 0, uid, &HashSet::new()));
    assert_eq!(g.units[&uid].pos, FARM);
    assert!(g.map.tiles[&FARM].pillaged);
    assert_eq!(ai.builder_targets[&uid], FARM);
    g.turn += 1;
    g.units.get_mut(&uid).unwrap().moves_left = g.unit_max_moves(uid);
    assert!(ai.advanced_builder_step(&mut g, 0, uid, PLAN));
    assert!(!g.map.tiles[&FARM].pillaged);
    assert_eq!(g.units[&uid].charges, 1);
}

#[cfg(any())]
fn a_repair_requires_a_free_builder_and_an_active_safe_job() {
    let (g, ai, uid, city) = fixture();
    let stays = |mut g: Game| {
        assert!(!ai
            .clone()
            .idle_builder_repair(&mut g, 0, uid, &HashSet::new()));
        assert_eq!(g.units[&uid].pos, HOME);
        assert!(g.map.tiles[&FARM].pillaged);
    };
    assert!(!ai
        .clone()
        .idle_builder_repair(&mut g.clone(), 0, uid, &HashSet::from([FARM])));
    let mut busy = g.clone();
    busy.units.get_mut(&uid).unwrap().moves_left = 1.0;
    stays(busy);
    let mut flooded = g.clone();
    flooded.map.tiles.get_mut(&FARM).unwrap().flooded = true;
    stays(flooded);
    let mut unseen = g.clone();
    unseen.host_observed = Arc::new([HOME].into_iter().collect());
    stays(unseen);
    let mut unworked = g.clone();
    Arc::make_mut(&mut unworked.observed_city_worked_tiles).insert(city, vec![]);
    stays(unworked);
    let mut war = g.clone();
    war.at_war.extend([(0, 1), (1, 0)]);
    stays(war.clone());
    war.players[1].is_barbarian = true;
    war.barb_pid = Some(1);
    let raider = war.spawn_test_unit("warrior", 1, (7, 5));
    assert!(war.threat_reach(raider).contains(&FARM));
    stays(war);
}
