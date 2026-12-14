//! Check both reads against the original walk, including folds that
//! give two directions the same destination on very narrow maps.
use super::*;

fn walking_direction(map: &WorldMap, a: Pos, b: Pos) -> Option<usize> {
    if let Some(sphere) = map.sphere() {
        return sphere.direction_to(a, b);
    }
    hex::neighbors(a).into_iter().position(|n| map.fold(n) == b)
}

#[test]
fn edge_queries_agree_with_folding_every_direction() {
    for mut map in [
        WorldMap::new(1, 5),
        WorldMap::new(2, 6),
        WorldMap::new(11, 6),
        WorldMap::arena(8, 7),
        WorldMap::mobius(2, 5),
        WorldMap::mobius(9, 7),
        WorldMap::globe(2),
    ] {
        let mut points: Vec<_> = map.tiles.keys().copied().collect();
        if map.sphere().is_none() {
            for col in [-2, 0, 1, map.width - 1, map.width + 1] {
                for row in [-1, 0, 3, map.height] {
                    points.push(hex::offset_to_axial(col, row));
                }
            }
        }
        for (i, tile) in map.tiles.values_mut().enumerate() {
            tile.terrain = if i.is_multiple_of(2) {
                "plains"
            } else {
                "coast"
            }
            .into();
            tile.river_edges = std::array::from_fn(|dir| i % 4 == dir);
            tile.cliff_edges = std::array::from_fn(|dir| !(i + dir).is_multiple_of(3));
            if i.is_multiple_of(5) {
                tile.river_edges = [false; 6];
                tile.cliff_edges = [false; 6];
            }
        }
        for &a in &points {
            for &b in &points {
                let there = walking_direction(&map, a, b);
                let back = walking_direction(&map, b, a);
                assert_eq!(map.direction_to(a, b), there, "{a:?} to {b:?}");
                let river = there.is_some_and(|d| map.get(a).is_some_and(|t| t.river_edges[d]));
                assert_eq!(map.has_river_edge(a, b), river, "{a:?} to {b:?}");
                if let Some(origin) = map.get(a) {
                    assert_eq!(map.has_river_edge_from(origin, b), river, "{a:?} to {b:?}");
                }
                let cliff = match (there, back, map.get(a), map.get(b)) {
                    (Some(i), Some(j), Some(x), Some(y)) => {
                        WorldMap::is_cliff_shore(x, y) && x.cliff_edges[i] && y.cliff_edges[j]
                    }
                    _ => false,
                };
                assert_eq!(map.has_cliff_edge(a, b), cliff, "{a:?} to {b:?}");
            }
        }
    }
}

#[test]
fn a_one_sided_observation_only_supplies_the_outgoing_river() {
    let mut map = WorldMap::new(7, 5);
    let a = hex::offset_to_axial(6, 2);
    let b = hex::offset_to_axial(0, 2);
    let there = walking_direction(&map, a, b).unwrap();
    let tile = map.tiles.get_mut(&a).unwrap();
    tile.terrain = "plains".into();
    tile.riverside = false;
    tile.river_edges[there] = true;
    tile.cliff_edges[there] = true;
    map.tiles.get_mut(&b).unwrap().riverside = true;
    assert!(map.has_river_edge(a, b));
    assert!(!map.has_river_edge(b, a));
    assert!(!map.has_cliff_edge(a, b));
    assert!(!map.has_cliff_edge(b, a));
    assert!(map.set_cliff_edge(a, b, true));
    assert!(map.has_cliff_edge(b, a));
    assert!(map.set_river_edge(a, b, false));
    assert!(!map.has_river_edge(a, b));
}
