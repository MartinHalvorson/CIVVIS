//! How land becomes continents.

use super::*;

fn block(columns: std::ops::Range<i32>, rows: std::ops::Range<i32>) -> BTreeSet<Pos> {
    rows.flat_map(|row| columns.clone().map(move |column| (column, row)))
        .map(|(column, row)| hex::offset_to_axial(column, row))
        .collect()
}

/// A sea with this land in it.
fn world(land: &BTreeSet<Pos>) -> WorldMap {
    let mut world = WorldMap::new(40, 20);
    for tile in world.tiles.values_mut() {
        let dry = land.contains(&tile.pos);
        tile.terrain = Name::new(if dry { "plains" } else { "ocean" });
    }
    world
}

fn continents(world: &WorldMap, land: &BTreeSet<Pos>) -> BTreeSet<Option<usize>> {
    land.iter().map(|at| world.tiles[at].continent).collect()
}

/// A Standard map of 2,000 land tiles asks for four continents: a landmass
/// needs more than 166 tiles to have one of its own.
#[test]
fn continents_are_shared_out_by_size() {
    for (sizes, land, wanted, expected) in [
        (&[1_000, 700, 200, 100][..], 2_000, 4, &[2, 1, 1][..]),
        (&[1_667, 167, 166], 2_000, 4, &[3, 1]),
        (&[1_900, 100], 2_000, 4, &[4]),
        (&[500, 480, 460, 440, 120], 2_000, 4, &[1, 1, 1, 1]),
        (&[400, 400, 400, 400, 400], 2_000, 4, &[1, 1, 1, 1]),
        // Nothing is large enough: the fourth largest is the measure.
        (&[90, 80, 70, 60, 50], 2_000, 4, &[2, 1, 1]),
        (&[90], 2_000, 4, &[4]),
    ] {
        let mut sizes = sizes.to_vec();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        assert_eq!(shares(&sizes, land, wanted), expected, "{sizes:?}");
    }
}

#[test]
fn landmasses_are_divided_among_their_own_and_islands_join_them() {
    let (west, east) = (block(3..13, 4..16), block(26..36, 4..16));
    let island = block(16..18, 8..10);
    let land: BTreeSet<Pos> = west.iter().chain(&east).chain(&island).copied().collect();
    let mut world = world(&land);
    assign_continents(&mut world, &land, 4);
    let (west, east) = (continents(&world, &west), continents(&world, &east));
    let island = continents(&world, &island);
    assert_eq!((west.len(), east.len(), island.len()), (2, 2, 1));
    assert!(west.is_disjoint(&east));
    assert!(island.is_subset(&west), "{island:?} beside {west:?}");
    assert!(!continents(&world, &land).contains(&None));
    let wet = world
        .tiles
        .values()
        .filter(|tile| !land.contains(&tile.pos));
    assert_eq!(wet.filter(|tile| tile.continent.is_some()).count(), 0);
}

/// Two halves of one landmass with a range of mountains between them are two
/// areas, and each mountain belongs to the nearer.
#[test]
fn a_range_of_mountains_parts_two_areas() {
    let land = block(4..25, 4..16);
    let mut world = world(&land);
    let range = block(14..15, 4..16);
    for at in &range {
        world.tiles.get_mut(at).unwrap().terrain = Name::new("mountain");
    }
    assign_continents(&mut world, &land, 2);
    let (west, east) = (block(4..14, 4..16), block(15..25, 4..16));
    let (west, east) = (continents(&world, &west), continents(&world, &east));
    assert_eq!((west.len(), east.len()), (1, 1));
    assert_ne!(west, east);
    assert!(!continents(&world, &range).contains(&None));
}

/// The parts of a strip grow from its middle and from its ends, not from a
/// tile drawn at random: worlds alike are divided alike.
#[test]
fn parts_grow_from_the_tiles_farthest_from_the_edge() {
    let land = block(2..32, 4..15);
    let mut world = world(&land);
    assign_continents(&mut world, &land, 3);
    let mut sizes = BTreeMap::new();
    for at in &land {
        *sizes.entry(world.tiles[at].continent).or_insert(0) += 1;
    }
    assert_eq!(sizes.len(), 3, "{sizes:?}");
    // Each part is one piece.
    for continent in sizes.keys() {
        let mine = |at: &&Pos| world.tiles[at].continent == *continent;
        let part: BTreeSet<Pos> = land.iter().filter(mine).copied().collect();
        assert_eq!(connected_components(&world, &part).len(), 1);
    }
}

#[test]
fn a_world_without_a_sea_is_divided_too() {
    let land = block(0..40, 0..20);
    let mut world = world(&land);
    assign_continents(&mut world, &land, 4);
    assert_eq!(continents(&world, &land).len(), 4);
}

/// `Map.FindSecondContinent`: a strait has two continents in reach and is
/// itself on no seam.
#[test]
fn only_land_lies_on_a_seam() {
    let (west, east) = (block(5..15, 4..16), block(17..27, 4..16));
    let land: BTreeSet<Pos> = west.union(&east).copied().collect();
    let mut world = world(&land);
    assign_continents(&mut world, &land, 2);
    let seams = continent_seams(&world);
    assert!(!seams.is_empty());
    for at in world.tiles.keys() {
        assert_eq!(
            seams.get(at).copied(),
            second_continent_distance(&world, *at)
        );
        assert!(land.contains(at) || !seams.contains_key(at), "{at:?}");
    }
}
