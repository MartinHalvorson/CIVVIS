use crate::game::Game;
use crate::sphere::Solid;
use crate::world::{Topology, WorldMap};

/// On every kind of map, with little ground open and with much, the areas have the very numbers
/// that a flood from each area's first tile gives them.
#[test]
fn one_pass_numbers_areas_as_a_flood_does() {
    let mut g = Game::new_full(2, 10, 8, 1, 40, 0, false);
    let mut maps = vec![
        WorldMap::new(13, 9),
        WorldMap::new(2, 4),
        WorldMap::arena(8, 7),
        WorldMap::arena(1, 5),
    ];
    maps.push(WorldMap::mobius(9, 7));
    maps.push(WorldMap::solid(Solid::Tetrahedron, 6));
    maps.extend([2, 6, 8].map(WorldMap::globe));
    let mut bits = 0x9E37_79B9_7F4A_7C15_u64;
    let mut areas_met = 0;
    for map in maps {
        g.map = map;
        let beside = g.map.cached_neighbor_indices().unwrap().to_vec();
        for (index, near) in beside.iter().enumerate() {
            for &other in near.as_slice() {
                let back = beside[other as usize].as_slice();
                assert!(back.contains(&(index as u32)), "{index} and {other}");
            }
        }
        for open_of_16 in 0..=16 {
            for _ in 0..12 {
                let open: Vec<u8> = (0..beside.len())
                    .map(|_| {
                        bits ^= bits << 13;
                        bits ^= bits >> 7;
                        bits ^= bits << 17;
                        u8::from((bits >> 20) % 16 < open_of_16)
                    })
                    .collect();
                let flood = g.label_routing_zones_bfs(&open);
                assert_eq!(super::numbered(&open, &beside), flood, "{open_of_16} of 16");
                areas_met = areas_met.max(flood.into_iter().max().unwrap());
            }
        }
    }
    assert!(areas_met > 50, "{areas_met} areas at most");
}

/// A globe is the map that has no faster way of its own.
#[test]
fn a_globe_takes_the_one_pass() {
    let mut g = Game::new_full(2, 10, 8, 1, 40, 0, false);
    g.map = WorldMap::globe(6);
    assert!(g.map.sphere().is_some() && g.map.topology != Topology::Rectangle);
    let beside = g.map.cached_neighbor_indices().unwrap().to_vec();
    let open: Vec<u8> = (0..beside.len()).map(|i| u8::from(i % 3 != 0)).collect();
    assert_eq!(
        g.label_routing_zones(&open),
        super::numbered(&open, &beside)
    );
}
