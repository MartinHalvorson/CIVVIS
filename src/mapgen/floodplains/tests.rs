use super::*;
use crate::setup::CIV6_MAP_SIZES;

/// A river that runs east for `columns` plots between two rows of flat
/// Grassland, named from its source in the west. Its plots, from the source:
/// north 0, south 0, south 1, north 1, south 2, north 2 and so on.
fn river_east(columns: i32) -> (WorldMap, BTreeSet<Pos>, Vec<RiverEdge>) {
    let mut wm = WorldMap::new(40, 16);
    for tile in wm.tiles.values_mut() {
        tile.terrain = "grassland".into();
    }
    let mut course = Vec::new();
    for column in 0..columns {
        course.push(canonical_river_edge(north(column), south(column)));
        course.push(canonical_river_edge(north(column), south(column + 1)));
    }
    for (a, b) in &course {
        wm.set_river_edge(*a, *b, true);
    }
    let land = wm.tiles.keys().copied().collect();
    (wm, land, course)
}

fn north(column: i32) -> Pos {
    (10 + column, 8)
}

fn south(column: i32) -> Pos {
    (10 + column, 7)
}

fn flooded(wm: &WorldMap) -> BTreeSet<Pos> {
    let wet = |tile: &Tile| {
        tile.feature
            .is_some_and(|feature| feature.as_str().ends_with("floodplains"))
    };
    let tiles = wm.tiles.iter();
    tiles
        .filter(|(_, tile)| wet(tile))
        .map(|(p, _)| *p)
        .collect()
}

#[cfg(any())]
fn a_floodplain_is_the_ten_plots_nearest_the_mouth() {
    // Five columns are eleven plots. The one left dry is the plot north of
    // the source, which the river meets first of all.
    let (mut wm, land, course) = river_east(5);
    add_floodplains(&mut wm, &land, &[course]);
    let wet = flooded(&wm);
    assert_eq!(wet.len(), MOST_PLOTS);
    assert!(!wet.contains(&north(0)) && wet.contains(&south(0)));
}

#[cfg(any())]
fn three_plots_in_a_row_do_not_flood_and_the_next_four_do() {
    let (mut wm, land, course) = river_east(6);
    // From the mouth: south 6, north 5, south 5, then the hill at north 4.
    wm.tiles.get_mut(&north(4)).unwrap().hills = true;
    // South 4, north 3, south 3, north 2 lie between the hill and a Mountain.
    wm.tiles.get_mut(&south(2)).unwrap().terrain = "mountain".into();
    add_floodplains(&mut wm, &land, &[course]);
    let expected = BTreeSet::from([south(4), north(3), south(3), north(2)]);
    assert_eq!(flooded(&wm), expected);
}

#[cfg(any())]
fn a_river_floods_one_stretch_and_no_other() {
    let (mut wm, land, course) = river_east(8);
    wm.tiles.get_mut(&north(5)).unwrap().hills = true;
    add_floodplains(&mut wm, &land, &[course]);
    let expected = BTreeSet::from([south(8), north(7), south(7), north(6), south(6)]);
    assert_eq!(flooded(&wm), expected);
}

#[cfg(any())]
fn cold_ground_and_a_short_river_do_not_flood() {
    let (mut wm, land, course) = river_east(1);
    add_floodplains(&mut wm, &land, &[course]);
    assert!(flooded(&wm).is_empty(), "three plots");

    let (mut wm, land, course) = river_east(6);
    for tile in wm.tiles.values_mut() {
        tile.terrain = "tundra".into();
    }
    add_floodplains(&mut wm, &land, &[course]);
    assert!(flooded(&wm).is_empty());
}

#[cfg(any())]
fn each_plot_floods_by_its_own_terrain() {
    let (mut wm, land, course) = river_east(2);
    wm.tiles.get_mut(&north(1)).unwrap().terrain = "desert".into();
    wm.tiles.get_mut(&south(1)).unwrap().terrain = "plains".into();
    add_floodplains(&mut wm, &land, &[course]);
    let feature = |pos: Pos| wm.tiles[&pos].feature.unwrap().as_str().to_string();
    assert_eq!(feature(north(1)), "floodplains");
    assert_eq!(feature(south(1)), "plains_floodplains");
    assert_eq!(feature(south(2)), "grassland_floodplains");
}

/// The main river's floodplain is part of the tributary's stretch, so two
/// plots of its own are enough beside two that are flooded already.
#[cfg(any())]
fn a_tributary_counts_the_ground_its_river_flooded() {
    let (mut wm, land, course) = river_east(4);
    // It comes down from the north and joins between north 2 and north 3.
    let (above, further) = ((12, 9), (12, 10));
    let tributary = vec![
        canonical_river_edge(above, further),
        canonical_river_edge(above, (13, 9)),
        canonical_river_edge(above, north(3)),
        canonical_river_edge(north(2), north(3)),
    ];
    for (a, b) in &tributary {
        wm.set_river_edge(*a, *b, true);
    }
    // Its banks from the mouth: north 2, north 3, (13, 9), above, further.
    wm.tiles.get_mut(&further).unwrap().hills = true;
    add_floodplains(&mut wm, &land, &[course, tributary]);
    let wet = flooded(&wm);
    assert!(wet.contains(&above) && wet.contains(&(13, 9)));
    assert!(!wet.contains(&further));
}

/// Of the flat ground on a river, 48% of the Grassland, 39% of the Plains and
/// 46% of the Desert was floodplain when 80 recorded games first saw it.
#[cfg(any())]
fn generated_rivers_flood_about_as_much_as_recorded_ones() {
    let rules = Rules::embedded();
    let size = &CIV6_MAP_SIZES[2];
    let (mut wet, mut flat) = (0, 0);
    for seed in 0..6 {
        let (world, _) = generate_with_script(
            &rules,
            size.width,
            size.height,
            size.default_players,
            size.default_city_states,
            size.natural_wonders,
            size.continents,
            MapScript::Continents,
            MapTopology::Flat,
            MapPoles::Poles,
            &mut Rng::new(61_000 + seed),
        );
        for pos in flooded(&world) {
            assert!(world.tiles[&pos].has_river(), "{pos:?} floods off a river");
        }
        wet += flooded(&world).len();
        let on_a_river = |tile: &&Tile| {
            tile.has_river() && !tile.hills && floodplain_of(&tile.terrain).is_some()
        };
        flat += world.tiles.values().filter(on_a_river).count();
    }
    let share = wet as f64 / flat as f64;
    assert!(
        (0.30..=0.60).contains(&share),
        "{wet} of {flat} plots flood"
    );
}
