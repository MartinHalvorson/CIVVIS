use super::*;

/// Flat open ground without a unit on it, around a cylinder or on a globe.
fn open_ground(globe: bool) -> Game {
    let mut game = Game::new_full(2, 24, 18, 70_431, 40, 0, false);
    for id in game.units.keys().copied().collect::<Vec<_>>() {
        game.remove_unit(id);
    }
    if globe {
        game.map = crate::world::WorldMap::globe(9);
    }
    for tile in game.map.tiles.values_mut() {
        tile.terrain = crate::name!("plains");
        tile.feature = None;
        tile.hills = false;
    }
    game
}

/// What the units of `pid` see together, as it is kept, and checked against their rays cast
/// afresh.
fn seen_together(game: &Game, pid: usize) -> Arc<TileBits> {
    let mut heights = game.height_field();
    let mut seen = TileBits::with_capacity(game.map.tiles.len());
    game.union_player_units_vision(&mut seen, &mut heights, pid);
    let mut fresh = TileBits::with_capacity(game.map.tiles.len());
    for unit in game.units.values().filter(|unit| unit.owner == pid) {
        let (radius, height) = (game.unit_sight(unit.id), game.see_from_level(unit.pos));
        let rays = game.visible_tiles_from(&mut heights, unit.pos, radius, height, false, false);
        for (into, word) in fresh.words_mut().iter_mut().zip(rays.words()) {
            *into |= word;
        }
    }
    assert!(
        seen == fresh,
        "the units of {pid} see otherwise than by their own rays"
    );
    let kept = game.vision.borrow();
    let (_, _, sight) = kept.unit_unions[pid]
        .as_ref()
        .expect("what they see is kept");
    assert!(**sight.bits() == seen);
    Arc::clone(sight.bits())
}

/// A tile in the middle, those within two tiles of it, and the farthest from it.
fn places(game: &Game) -> (Pos, Vec<Pos>, Pos) {
    let all: Vec<Pos> = game.map.tiles.keys().copied().collect();
    let middle = all[all.len() / 2];
    let near = (all.iter().copied())
        .filter(|at| game.wdist(middle, *at) <= 2)
        .collect();
    let far = (all.iter().copied())
        .max_by_key(|at| game.wdist(middle, *at))
        .unwrap();
    assert!(game.wdist(middle, far) > 2 + 2 + RAY_KEEP_MARGIN);
    (middle, near, far)
}

#[test]
fn units_far_from_changed_ground_see_together_what_they_saw() {
    // A few units are kept as one sight, more of them in buckets too.
    for (globe, units) in [(false, 3), (false, 9), (true, 3), (true, 9)] {
        let mut game = open_ground(globe);
        let (middle, near, far) = places(&game);
        for at in &near[..units] {
            game.spawn_unit("warrior", 0, *at);
        }
        let first = seen_together(&game, 0);
        game.map.tiles.get_mut(&far).unwrap().hills = true;
        let after_far = seen_together(&game, 0);
        assert!(
            Arc::ptr_eq(&first, &after_far),
            "globe {globe}, {units} units: hills across the world cost them their sight"
        );
        game.map.tiles.get_mut(&middle).unwrap().terrain = crate::name!("mountain");
        let after_near = seen_together(&game, 0);
        assert!(
            !Arc::ptr_eq(&first, &after_near),
            "globe {globe}, {units} units: a mountain in their midst left it"
        );
    }
}

#[test]
fn a_city_founded_far_away_leaves_a_few_units_their_sight_and_one_under_them_does_not() {
    for globe in [false, true] {
        let mut game = open_ground(globe);
        let (middle, near, far) = places(&game);
        for at in near.iter().filter(|at| **at != middle).take(3) {
            game.spawn_unit("warrior", 0, *at);
        }
        game.spawn_unit("warrior", 0, middle);
        // Hills around the middle hide what is behind them from who stands low.
        for at in game.map.neighbors(middle) {
            game.map.tiles.get_mut(&at).unwrap().hills = true;
        }
        let first = seen_together(&game, 0);
        game.found_city_for(1, far, Some("Far".to_string()));
        assert!(Arc::ptr_eq(&first, &seen_together(&game, 0)));
        game.found_city_for(0, middle, Some("Near".to_string()));
        assert_eq!(game.see_from_level(middle), 1);
        assert!(!Arc::ptr_eq(&first, &seen_together(&game, 0)));
    }
}

/// Ground, cities, districts and units change at random all over the map. Every kept sight is
/// compared with rays cast afresh, here and by the debug checks where it is carried over.
#[test]
fn whatever_changes_units_see_together_what_their_own_rays_reach() {
    for globe in [false, true] {
        let mut game = open_ground(globe);
        let all: Vec<Pos> = game.map.tiles.keys().copied().collect();
        let mut bits = 0x2545_F491_4F6C_DD1D_u64;
        let mut draw = move |below: usize| {
            bits ^= bits << 13;
            bits ^= bits >> 7;
            bits ^= bits << 17;
            (bits >> 8) as usize % below
        };
        let mut units: Vec<u32> = Vec::new();
        for index in 0..15 {
            units.push(game.spawn_unit("warrior", usize::from(index >= 11), all[draw(all.len())]));
        }
        let mut kept = 0;
        let mut before = [seen_together(&game, 0), seen_together(&game, 1)];
        for step in 0..400 {
            let at = all[draw(all.len())];
            match step % 16 {
                15 => {
                    let index = draw(units.len());
                    let owner = game.units[&units[index]].owner;
                    game.remove_unit(units[index]);
                    units[index] = game.spawn_unit("warrior", owner, at);
                }
                7 if game.city_at(at).is_none() && game.cities.len() < 8 => {
                    game.found_city_for(step / 16 % 2, at, Some(format!("City {step}")));
                }
                11 if game.city_at(at).is_none() && !game.cities.is_empty() => {
                    let city = *game.cities.keys().next().unwrap();
                    let tile = game.map.tiles.get_mut(&at).unwrap();
                    tile.district = Some(crate::name!("encampment"));
                    tile.owner_city = Some(city);
                }
                _ => {
                    let tile = game.map.tiles.get_mut(&at).unwrap();
                    match draw(4) {
                        0 => tile.hills = !tile.hills,
                        1 => tile.feature = Some(crate::name!("forest")),
                        2 => tile.feature = None,
                        _ => {
                            let high = tile.terrain == crate::name!("mountain");
                            let low = crate::name!("plains");
                            tile.terrain = if high { low } else { crate::name!("mountain") };
                        }
                    }
                }
            }
            let now = [seen_together(&game, 0), seen_together(&game, 1)];
            kept += usize::from(Arc::ptr_eq(&now[1], &before[1]));
            before = now;
        }
        assert!(
            kept > 100,
            "globe {globe}: four units kept their sight {kept} times of 400"
        );
    }
}
