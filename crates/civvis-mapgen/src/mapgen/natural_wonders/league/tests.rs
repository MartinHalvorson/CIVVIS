//! Use the actual CPL overlay, including the ordinary anchor filters.

use super::*;
use crate::setup::BaseRuleset;

fn board(terrain: &str) -> (WorldMap, Pos) {
    let mut map = WorldMap::new(20, 20);
    for tile in map.tiles.values_mut() {
        tile.terrain = terrain.into();
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    (map, crate::hex::offset_to_axial(9, 9))
}

fn allowed(map: &WorldMap, at: Pos, name: &str) -> bool {
    let rules = Rules::base(BaseRuleset::CplPractice);
    let spec = &rules.features[name];
    let wonder = Wonder {
        name,
        spec,
        beside: wonder_terrain_mask(&spec.placement.adjacent_terrain),
        not_beside: wonder_terrain_mask(&spec.placement.not_adjacent_terrain),
    };
    wonder_anchor(
        map,
        &wonder,
        at,
        &survey_wonder_sites(map),
        &BTreeMap::new(),
    )
}

#[test]
fn barringer_distinguishes_grass_and_plains_hills() {
    let (mut map, at) = board("desert");
    let side = map.step(at, EAST).unwrap();
    assert!(allowed(&map, at, "barringer_crater"));
    map.tiles.get_mut(&side).unwrap().terrain = "plains".into();
    assert!(!allowed(&map, at, "barringer_crater"));
    map.tiles.get_mut(&side).unwrap().hills = true;
    assert!(allowed(&map, at, "barringer_crater"));
    map.tiles.get_mut(&side).unwrap().terrain = "grassland".into();
    assert!(!allowed(&map, at, "barringer_crater"));
}

#[test]
fn gibraltar_needs_two_specific_sea_neighbors() {
    let (mut map, at) = board("plains");
    let sw = map.step(at, SOUTH_WEST).unwrap();
    let se = map.step(at, SOUTH_EAST).unwrap();
    map.tiles.get_mut(&sw).unwrap().terrain = "coast".into();
    map.tiles.get_mut(&se).unwrap().terrain = "lake".into();
    assert!(!allowed(&map, at, "gibraltar"));
    map.tiles.get_mut(&se).unwrap().terrain = "ocean".into();
    assert!(allowed(&map, at, "gibraltar"));
}

#[test]
fn two_northern_river_edges_supply_the_waterfall() {
    let (mut map, at) = board("grassland");
    let river = |map: &mut WorldMap, direction| {
        let to = map.step(at, direction).unwrap();
        assert!(map.set_river_edge(at, to, true));
    };
    assert!(!allowed(&map, at, "motlatse_canyon"));
    river(&mut map, NORTH_EAST);
    assert!(allowed(&map, at, "motlatse_canyon"));
    assert!(!allowed(&map, at, "mosi_oa_tunya"));
    river(&mut map, NORTH_WEST);
    assert!(allowed(&map, at, "mosi_oa_tunya"));
    map.tiles.get_mut(&at).unwrap().hills = true;
    assert!(!allowed(&map, at, "mosi_oa_tunya"));
    map.tiles.get_mut(&at).unwrap().hills = false;
    river(&mut map, WEST);
    assert!(!allowed(&map, at, "mosi_oa_tunya"));
}

#[test]
fn lencois_needs_both_desert_and_coast() {
    let (mut map, at) = board("desert");
    assert!(!allowed(&map, at, "lencois_maranhenses"));
    let east = map.step(at, EAST).unwrap();
    map.tiles.get_mut(&east).unwrap().terrain = "coast".into();
    assert!(allowed(&map, at, "lencois_maranhenses"));
    for neighbor in map.neighbors(at) {
        map.tiles.get_mut(&neighbor).unwrap().terrain = "coast".into();
    }
    assert!(!allowed(&map, at, "lencois_maranhenses"));
}
