//! The shortcuts of the dry march against the search that they stand for.
use super::*;
use crate::game::PlannedRoute;

/// A small world of islands: `wet` tiles in ten are coast, and player 1 holds a town.
fn islands(seed: u64, wet: u64) -> Game {
    let mut g = Game::new_full(2, 24, 16, seed, 40, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.map.clear_rivers();
    let mut draw = crate::rng::Rng::new(seed);
    for tile in g.map.tiles.values_mut() {
        let coast = draw.next_u64() % 10 < wet;
        tile.terrain = if coast {
            crate::name!("coast")
        } else {
            crate::name!("plains")
        };
        tile.feature = None;
        tile.resource = None;
        tile.improvement = None;
        tile.hills = false;
    }
    g.players[0].techs.insert(crate::name!("shipbuilding"));
    let town = dry_tiles(&g)[20];
    g.found_city_for(1, town, None);
    g
}

fn dry_tiles(g: &Game) -> Vec<Pos> {
    let tiles = g.map.tiles.iter();
    let dry = tiles.filter(|(pos, tile)| !g.rules.is_water(tile) && g.city_at(**pos).is_none());
    dry.map(|(pos, _)| *pos).collect()
}

#[test]
fn the_shortcuts_answer_as_the_search_does() {
    let (mut overseas, mut near, mut dry, mut wet) = (0, 0, 0, 0);
    for seed in 0..12 {
        let mut g = islands(seed, 3 + seed % 3);
        let tiles = dry_tiles(&g);
        for (at, &start) in tiles.iter().enumerate().step_by(17) {
            let uid = g.spawn_unit("warrior", 0, start);
            for &target in tiles.iter().skip(at % 7).step_by(23) {
                for range in [0, 2] {
                    if g.wdist(start, target) <= range {
                        continue;
                    }
                    let searched = g.search_dry(uid, start, target, range, 64);
                    assert_eq!(g.route_step_dry(uid, target, range, 64), searched);
                    if g.landmass_reaches(start, target, range) {
                        near += 1;
                    } else {
                        assert_eq!(searched, None, "seed {seed}: {start:?} to {target:?}");
                        overseas += 1;
                    }
                    let Some(ordinary) = g.route_distance(uid, target, range) else {
                        continue;
                    };
                    if g.dry_steps_of_last_road(uid, target, range) == Some(ordinary) {
                        let (_, steps) = searched.expect("the ordinary road itself");
                        assert!(steps <= ordinary, "seed {seed}: {start:?} to {target:?}");
                        dry += 1;
                    } else {
                        wet += 1;
                    }
                }
            }
            g.remove_unit(uid);
        }
    }
    assert!(
        overseas > 100 && near > 100 && dry > 100 && wet > 100,
        "overseas {overseas}, near {near}, dry {dry}, wet {wet}"
    );
}

/// Only a road that the dry search could walk step by step counts, from where the unit stands.
#[test]
fn a_road_with_a_wet_tile_or_a_leap_is_not_dry() {
    let mut g = islands(7, 0);
    let start = *(g.map.tiles.keys())
        .find(|pos| g.wdisk(**pos, 4).len() == 61 && g.wdist(**pos, dry_tiles(&g)[20]) > 6)
        .unwrap();
    let uid = g.spawn_unit("warrior", 0, start);
    let row = |steps: i32| crate::hex::canon((start.0 + steps, start.1), g.map.width);
    let road: Vec<Pos> = (-1..=4).map(row).collect();
    let target = road[5];
    let steps_of = |g: &Game, path: Vec<Pos>| {
        g.routing.borrow_mut().paths = vec![PlannedRoute {
            unit: uid,
            target,
            range: 0,
            access_key: 0,
            path,
        }];
        g.dry_steps_of_last_road(uid, target, 0)
    };
    assert_eq!(steps_of(&g, road.clone()), Some(4));
    assert_eq!(
        steps_of(&g, road[2..].to_vec()),
        None,
        "not where it stands"
    );
    let leap = [&road[..3], &road[4..]].concat();
    assert_eq!(steps_of(&g, leap), None);
    g.map.tiles.get_mut(&road[3]).unwrap().terrain = crate::name!("coast");
    assert_eq!(steps_of(&g, road), None);
}
