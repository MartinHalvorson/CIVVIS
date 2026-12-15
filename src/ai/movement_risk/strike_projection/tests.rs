//! Compare the movement forecast with an eager union, including empty raw reach.

use super::*;
use crate::ai::movement_risk::tests::board;

#[cfg(any())]
fn a_distant_read_does_not_flood_and_a_nearby_miss_does() {
    let (mut g, pos) = board();
    let enemy = g.spawn_test_unit("warrior", 1, pos);
    // On open plains a two-move Warrior covers the entire two-ring
    // bound. Give the second step a real terrain cost so there is a
    // miss inside the bound even when no spare outer ring is cached.
    let miss = g
        .wdisk(pos, 2)
        .into_iter()
        .find(|p| g.wdist(*p, pos) == 2)
        .unwrap();
    g.map.tiles.get_mut(&miss).unwrap().hills = true;
    let distant = g
        .wdisk(pos, 5)
        .into_iter()
        .find(|p| g.wdist(*p, pos) == 5)
        .unwrap();
    let ai = BasicAi::new();
    let projections = MovementReachCache::default().project(&ai, &g, 0);
    let row = &projections.0[0];
    assert_eq!(row.id, enemy);
    assert!(!row.covers(&g, 0, distant));
    let raw = row.raw.as_ref().unwrap();
    assert!(row.covers(&g, 0, *raw.iter().next().unwrap()));
    assert!(row.combined.get().is_none());
    let (center, radius) = row.bounds.unwrap();
    assert!(g.wdist(center, miss) <= radius);
    assert!(!raw.contains(&miss));
    let _ = row.covers(&g, 0, miss);
    assert!(row.combined.get().is_some());
}

#[cfg(any())]
fn every_tile_matches_the_eager_union_with_blockers_terrain_and_a_locked_enemy() {
    let (mut g, pos) = board();
    let army = g.nbrs(pos);
    let melee = g.spawn_test_unit("swordsman", 1, army[0]);
    let ranged = g.spawn_test_unit("archer", 1, army[2]);
    let locked = g.spawn_test_unit("warrior", 1, army[4]);
    g.spawn_test_unit("warrior", 0, pos);
    g.units.get_mut(&locked).unwrap().zoc_stopped = true;
    g.map.tiles.get_mut(&army[3]).unwrap().hills = true;
    let ai = BasicAi::new();
    let mut cache = MovementReachCache::default();
    let mut table = cache.project(&ai, &g, 0);
    assert_eq!(table.0.len(), 3);
    assert!(g.attack_reach(locked).is_empty());
    let expected: Vec<_> = [melee, ranged, locked]
        .into_iter()
        .map(|id| {
            let mut positions = g.attack_reach(id);
            positions.extend(crate::ai::advanced::movement_strike_reach(&g, 0, id));
            (id, positions)
        })
        .collect();
    assert!(!expected[2].1.is_empty());
    // Ask far away first so an early local query cannot hide a bad bound.
    let mut tiles: Vec<_> = g.map.tiles.keys().copied().collect();
    tiles.sort_by_key(|p| std::cmp::Reverse(g.wdist(pos, *p)));
    for tile in tiles {
        let eager: Vec<_> = expected
            .iter()
            .filter_map(|(id, reach)| reach.contains(&tile).then_some(*id))
            .collect();
        assert_eq!(
            table.attackers(&g, 0, tile).collect::<Vec<_>>(),
            eager,
            "{tile:?}"
        );
    }
    table.retain(|id| id != ranged);
    assert!(!table.includes(ranged));
    assert!(cache.project(&ai, &g, 0).includes(ranged));
}

#[cfg(any())]
fn pending_projections_follow_relocations_and_globe_seams() {
    let (mut g, _) = board();
    g.map = crate::world::WorldMap::globe(5);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
    }
    let tiles: Vec<_> = g.map.tiles.keys().copied().collect();
    let origin = tiles[0];
    let other = *tiles.iter().max_by_key(|p| g.wdist(**p, origin)).unwrap();
    let enemy = g.spawn_test_unit("horseman", 1, origin);
    let plane = g.spawn_test_unit("biplane", 1, g.nbrs(origin)[0]);
    let ai = BasicAi::new();
    let mut cache = MovementReachCache::default();
    let pending = cache.project(&ai, &g, 0);
    assert!(pending.0[0].combined.get().is_none());
    assert!(pending.0[1].combined.get().is_some());
    for center in [other, origin] {
        g.relocate(enemy, center);
        let table = cache.project(&ai, &g, 0);
        assert!(!Rc::ptr_eq(&pending.0[0], &table.0[0]));
        for (row, id) in table.0.iter().zip([enemy, plane]) {
            assert_eq!(row.id, id);
            let mut expected = g.attack_reach(id);
            expected.extend(crate::ai::advanced::movement_strike_reach(&g, 0, id));
            // Exercise every rejection before the first possible fill.
            if let Some((pos, radius)) = row.bounds {
                assert!(expected
                    .iter()
                    .all(|&p| g.wdist_capped(pos, p, radius) <= radius));
            }
            for &p in &tiles {
                assert_eq!(row.covers(&g, 0, p), expected.contains(&p), "{id} at {p:?}");
            }
        }
    }
}

#[cfg(any())]
fn the_evaluator_that_ignores_own_moves_takes_a_complete_snapshot() {
    let (mut g, pos) = board();
    g.spawn_test_unit("warrior", 1, pos);
    let mut ai = BasicAi::new();
    let mut cache = MovementReachCache::default();
    assert!(cache.project(&ai, &g, 0).0[0].combined.get().is_none());
    ai.enable_envelope_cache_across_own_moves();
    assert!(cache.project(&ai, &g, 0).0[0].combined.get().is_some());
}
