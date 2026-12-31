use super::*;
use crate::world::WorldMap;

fn measured(g: &Game, cid: u32, range: i32) -> Vec<Pos> {
    let city = &g.cities[&cid];
    (city.owned_tiles.iter().copied())
        .filter(|&pos| pos != city.pos && g.wdist(city.pos, pos) <= range)
        .collect()
}

/// A city of 5 rings on a globe, and its number.
fn on_a_globe(frequency: i32) -> (Game, u32) {
    let mut g = Game::new_full(2, 24, 18, 9_143_271, 120, 0, false);
    for uid in g.units.keys().copied().collect::<Vec<_>>() {
        g.remove_unit(uid);
    }
    g.clear_mirror_cities();
    g.map = WorldMap::globe(frequency);
    for tile in g.map.tiles.values_mut() {
        tile.terrain = crate::name!("grassland");
    }
    let at = g.map.tiles.keys().copied().nth(200).unwrap();
    let cid = g.place_city(0, at, None);
    let land = g.wdisk(at, 5);
    g.cities.get_mut(&cid).unwrap().owned_tiles = land;
    g.board_written();
    (g, cid)
}

#[test]
fn the_kept_list_is_the_measured_one() {
    let (mut g, cid) = on_a_globe(6);
    let reach = |g: &Game, range| g.tiles_in_reach(&g.cities[&cid], range).unwrap().to_vec();
    for range in [3, 4, 3] {
        assert_eq!(reach(&g, range), measured(&g, cid, range), "range {range}");
    }
    assert!(reach(&g, 3).len() < reach(&g, 5).len());
    // As many tiles as before, one of them another.
    let near = measured(&g, cid, 1)[0];
    let far = *measured(&g, cid, 5)
        .iter()
        .find(|pos| g.wdist(near, **pos) > 4)
        .unwrap();
    let tiles = &mut g.cities.get_mut(&cid).unwrap().owned_tiles;
    let at = tiles.iter().position(|pos| *pos == near).unwrap();
    tiles[at] = far;
    assert!(!reach(&g, 3).contains(&near));
    assert_eq!(reach(&g, 3), measured(&g, cid, 3));
    // The same numbers on a globe of another size.
    let (larger, same) = on_a_globe(8);
    assert_eq!(same, cid);
    assert_eq!(reach(&larger, 3), measured(&larger, cid, 3));
    // A flat map measures.
    let mut flat = Game::new(2, 24, 16, 132_010, 200, 0);
    let cid = flat.found_city_for(0, (6, 8), None);
    assert!(flat.tiles_in_reach(&flat.cities[&cid], 3).is_none());
}
