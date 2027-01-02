//! A player's sight must agree with looking from each unit separately.

use super::*;

fn together(game: &Game, ids: &[u32]) -> SharedSight {
    let stamp = game.map_vision_geometry_stamp();
    let grid = &game.map.tiles;
    let tiles = grid.values().as_slice();
    let mut heights = HeightField::for_map(stamp, tiles.len());
    game.rebase_ray_cache(stamp);
    let sight = game.sight_of_units(0, ids, game.seat_sight(0).as_ref(), &mut heights);
    let mut fresh = TileBits::with_capacity(tiles.len());
    for &uid in ids {
        game.union_unit_with_cache(
            &mut fresh,
            &mut heights,
            stamp,
            uid,
            &game.units[&uid],
            UnitVisionTable::get(&game.rules),
            VisibilityNames::get(),
            grid,
            tiles,
            true,
            &mut None,
        );
    }
    assert_eq!(sight.bits().words(), fresh.words());
    sight
}

#[test]
fn five_units_six_and_back_with_a_promotion_and_a_patrol() {
    let mut game = Game::new_full(2, 36, 22, 91760, 40, 0, false);
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
    }
    let mut ids: Vec<_> = (0..5)
        .map(|i| game.spawn_test_unit("scout", 0, (3 + i, 5)))
        .collect();
    let small = together(&game, &ids);
    let plane = game.spawn_test_unit("biplane", 0, (19, 5));
    ids.push(plane);
    let large = together(&game, &ids);
    assert!(small.bits() != large.bits());
    assert!(Arc::ptr_eq(large.bits(), together(&game, &ids).bits()));
    game.units.get_mut(&plane).unwrap().air_patrol_pos = Some((12, 14));
    let moved = together(&game, &ids);
    assert!(large.bits() != moved.bits());
    game.units
        .get_mut(&ids[0])
        .unwrap()
        .promotions
        .insert(crate::name!("spyglass"));
    assert!(moved.bits() != together(&game, &ids).bits());
    ids.pop();
    assert!(small.bits() != together(&game, &ids).bits());
}

#[test]
fn matching_hashes_still_compare_whole_lists_and_every_group() {
    let mut lists = Lists::default();
    let mut seat = Seat::default();
    let mut check = |stamp, tiles, offset, second, expected| {
        lists.all.clear();
        for uid in 0..17 {
            let column = match uid {
                0 => offset,
                1 => second,
                _ => uid as i32,
            };
            lists.all.push(UnitVisionSig {
                uid,
                origin: (column, 0),
                kind_id: 0,
                promo_packed: 0,
            });
        }
        let key = Key {
            stamp,
            tiles,
            hash: 0,
        };
        let mut read = 0;
        let sight = lists.union(&mut seat, key, Some(&[0; BUCKETS]), |bits, sig| {
            read += 1;
            let index = sig.origin.0 as usize;
            bits.insert(index);
            (index / 64, index / 64 + 1)
        });
        let mut want = TileBits::with_capacity(tiles);
        want.insert(second as usize);
        for index in 2..17 {
            want.insert(index);
        }
        want.insert(offset as usize);
        assert!(sight.bits().as_ref() == &want);
        assert_eq!(read, expected);
        assert!(lists.scratch.words().iter().all(|&word| word == 0));
    };
    check(1, 256, 42, 1, 17);
    check(1, 256, 42, 1, 0);
    // Only units 0 and 16 share a group.
    for offset in 120..145 {
        check(1, 256, offset, 1, 2);
    }
    check(2, 256, 144, 1, 17);
    check(2, 257, 144, 1, 17);
    // A sparse word number must survive a cache hit even past u16::MAX.
    let high = (i32::from(u16::MAX) + 1) * 64;
    check(3, high as usize + 1, high, 1, 17);
    check(3, high as usize + 1, high, 18, 1);
}
