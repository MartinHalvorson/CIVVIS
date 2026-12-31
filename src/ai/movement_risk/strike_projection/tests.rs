//! Compare the movement forecast with an eager union, including empty raw reach.

use super::*;
use crate::ai::movement_risk::tests::board;

#[test]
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

#[test]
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
    // A row that was told the strike reach answers alike and floods nothing.
    for row in table.0.iter() {
        let strikes = crate::ai::advanced::movement_strike_reach(&g, 0, row.id);
        let told = Projection {
            id: row.id,
            raw: row.raw.clone(),
            bounds: row.bounds,
            strikes: OnceCell::from(Arc::from(strikes)),
            combined: OnceCell::new(),
        };
        for tile in g.map.tiles.keys() {
            assert_eq!(
                told.covers(&g, 0, *tile),
                (expected.iter()).any(|(id, reach)| *id == row.id && reach.contains(tile)),
                "{tile:?}"
            );
        }
        assert!(told.combined.get().is_none());
        let whole: Vec<Pos> = told.complete(&g, 0).iter().copied().collect();
        assert!((expected.iter())
            .any(|(id, reach)| *id == row.id && reach.iter().all(|tile| whole.contains(tile))));
    }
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

#[test]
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

#[test]
fn the_evaluator_that_ignores_own_moves_takes_a_complete_snapshot() {
    let (mut g, pos) = board();
    g.spawn_test_unit("warrior", 1, pos);
    let mut ai = BasicAi::new();
    let mut cache = MovementReachCache::default();
    assert!(cache.project(&ai, &g, 0).0[0].combined.get().is_none());
    ai.enable_envelope_cache_across_own_moves();
    assert!(cache.project(&ai, &g, 0).0[0].combined.get().is_some());
}

#[test]
fn a_blocker_changes_the_next_turn_reach_of_a_locked_enemy() {
    let (mut g, pos) = board();
    let enemy = g.spawn_test_unit("scout", 1, pos);
    g.units.get_mut(&enemy).unwrap().zoc_stopped = true;
    g.units.get_mut(&enemy).unwrap().moves_left = 0.0;
    let clear = (pos.0 + 3, pos.1 - 3);
    let guard = g.spawn_test_unit("scout", 0, clear);
    let ai = BasicAi::new();
    let mut cache = MovementReachCache::default();
    let open = cache.project(&ai, &g, 0);
    let target = (pos.0 + 3, pos.1);
    assert!(g.attack_reach(enemy).is_empty());
    assert!(open.0[0].covers(&g, 0, target));
    assert!(Rc::ptr_eq(&open.0, &cache.project(&ai, &g, 0).0));

    g.relocate(guard, (pos.0 + 2, pos.1));
    let expected = crate::ai::advanced::movement_strike_reach(&g, 0, enemy);
    assert!(!expected.contains(&target));
    assert!(g.attack_reach(enemy).is_empty());
    let blocked = cache.project(&ai, &g, 0);
    assert!(!blocked.0[0].covers(&g, 0, target));
    assert!(Rc::ptr_eq(&blocked.0, &cache.project(&ai, &g, 0).0));

    g.relocate(guard, clear);
    assert!(cache.project(&ai, &g, 0).0[0].covers(&g, 0, target));
}
