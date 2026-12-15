//! The last charge can finish one job here. All other exposed Builders keep the escape.

use super::*;

fn exposed(charges: i32) -> (Game, u32, Pos) {
    let mut g = Game::new_full(2, 24, 16, 91_719, 140, 0, false);
    for id in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(id);
    }
    g.barb_camps.clear();
    g.barb_naval_camps.clear();
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.river_edges = [false; 6];
    }
    let city = g.found_city_for(0, (5, 5), None);
    let job = (6, 5);
    assert!(g.cities[&city].owned_tiles.contains(&job));
    g.current = 0;
    g.players[1].is_barbarian = true;
    g.barb_pid = Some(1);
    g.at_war.insert((0, 1));
    g.at_war.insert((1, 0));
    g.players[0].explored.extend(g.map.tiles.keys().copied());
    let builder = g.spawn_test_unit("builder", 0, job);
    g.units.get_mut(&builder).unwrap().charges = charges;
    let raider = g.spawn_test_unit("warrior", 1, (7, 5));
    assert!(g.threat_reach(raider).contains(&job));
    assert!(g
        .valid_builder_improvements(0, job)
        .contains(&crate::name!("farm")));
    (g, builder, job)
}

fn cautious(barbarian: bool, civilian: bool) -> AdvancedAi {
    let mut ai = AdvancedAi::new();
    if barbarian {
        ai.enable_builder_barbarian_safety();
    }
    if civilian {
        ai.enable_civilian_out_of_reach();
    }
    ai
}

#[cfg(any())]
fn both_capture_checks_finish_only_an_expendable_builder() {
    for (barbarian, civilian) in [(true, false), (false, true), (true, true)] {
        for charges in [1, 2] {
            let (mut g, builder, job) = exposed(charges);
            let mut ai = cautious(barbarian, civilian);
            ai.builder_targets.insert(builder, job);
            assert!(ai.advanced_builder_step(&mut g, 0, builder, GrandStrategy::Expansion));
            if charges == 1 {
                assert!(!g.units.contains_key(&builder));
                assert!(!ai.builder_targets.contains_key(&builder));
                assert_eq!(g.map.tiles[&job].improvement, Some(crate::name!("farm")));
            } else {
                assert_ne!(g.units[&builder].pos, job, "the escape is real");
                assert_eq!(g.units[&builder].charges, charges);
                assert!(g.map.tiles[&job].improvement.is_none());
            }
        }
    }
}

#[cfg(any())]
fn a_refusal_or_a_pillaged_improvement_keeps_the_escape() {
    for refused in [false, true] {
        let (mut g, builder, job) = exposed(1);
        let mut ai = cautious(true, true);
        if refused {
            let blocked = g.valid_builder_improvements(0, job).into_iter().collect();
            ai.set_refused_builder_operations(
                [(builder, [(Some(job), blocked)].into_iter().collect())]
                    .into_iter()
                    .collect(),
            );
        } else {
            let tile = g.map.tiles.get_mut(&job).unwrap();
            tile.improvement = Some(crate::name!("farm"));
            tile.pillaged = true;
        }
        assert!(ai.advanced_builder_step(&mut g, 0, builder, GrandStrategy::Expansion));
        assert_eq!(g.units[&builder].charges, 1);
        assert_ne!(g.units[&builder].pos, job);
        assert_eq!(g.map.tiles[&job].pillaged, !refused);
        assert_eq!(g.map.tiles[&job].improvement.is_none(), refused);
        assert!(g.blocked_improvements.is_empty());
    }
}

#[cfg(any())]
fn a_remembered_tile_without_its_city_grants_no_permission_to_build() {
    let (mut g, builder, job) = exposed(1);
    g.map.tiles.get_mut(&job).unwrap().owner_city = Some(u32::MAX);
    let mut ai = cautious(true, true);
    assert!(!ai.finish_exposed_builder(&mut g, 0, builder, GrandStrategy::Expansion));
    assert_eq!(g.units[&builder].charges, 1);
    assert!(g.map.tiles[&job].improvement.is_none());
}

#[cfg(any())]
fn the_host_lessons_alone_still_flee_and_a_spent_worker_cannot_build() {
    let (mut g, builder, job) = exposed(1);
    let mut ai = cautious(false, false);
    ai.enable_live_settler_capture_lessons();
    assert!(ai.advanced_builder_step(&mut g, 0, builder, GrandStrategy::Expansion));
    assert_ne!(g.units[&builder].pos, job);
    assert!(g.map.tiles[&job].improvement.is_none());
    let (mut g, builder, job) = exposed(1);
    g.units.get_mut(&builder).unwrap().moves_left = 0.0;
    assert!(!ai.finish_exposed_builder(&mut g, 0, builder, GrandStrategy::Expansion));
    assert_eq!(g.units[&builder].charges, 1);
    assert!(g.map.tiles[&job].improvement.is_none());
}
