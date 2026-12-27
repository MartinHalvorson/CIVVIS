//! What the passes ported from the game's map utilities promise: sea ice,
//! coastal lowlands and resources, on a flat map and on a globe.

use super::*;
use crate::setup::{MapPoles, MapScript, MapTopology, CIV6_MAP_SIZES};

const FLAT: MapTopology = MapTopology::Flat;
const GLOBE: MapTopology = MapTopology::Planet;

/// A Standard world of the given type, with the seats and wonders the game
/// gives that size.
fn standard_world(script: MapScript, topology: MapTopology, seed: u64) -> WorldMap {
    let rules = Rules::embedded();
    let size = CIV6_MAP_SIZES
        .iter()
        .find(|size| size.id == "standard")
        .unwrap();
    let (width, height) = size.dimensions(topology);
    let mut rng = Rng::new(seed);
    generate_with_script(
        &rules,
        width,
        height,
        size.default_players,
        size.default_city_states,
        size.natural_wonders,
        size.continents,
        script,
        topology,
        MapPoles::Poles,
        &mut rng,
    )
    .0
}

fn class_of(rules: &Rules, resource: Name) -> &str {
    rules.resources[&resource].class.as_str()
}

fn is_ice(tile: &crate::world::Tile) -> bool {
    tile.feature.as_deref() == Some("ice")
}

/// `ResourceGenerator.lua` draws its luxuries down one shuffled list, four to
/// a continent, and takes each type off the list as it is dealt. So a land
/// luxury grows on one continent and nowhere else.
#[test]
fn a_land_luxury_grows_on_one_continent() {
    let rules = Rules::embedded();
    for topology in [FLAT, GLOBE] {
        for seed in 0..3 {
            let world = standard_world(MapScript::Continents, topology, 91_000 + seed);
            let mut homes: BTreeMap<Name, BTreeSet<usize>> = BTreeMap::new();
            for tile in world.tiles.values() {
                let (Some(resource), Some(continent)) = (tile.resource, tile.continent) else {
                    continue;
                };
                if class_of(&rules, resource) == "luxury" {
                    homes.entry(resource).or_default().insert(continent);
                }
            }
            assert!(
                homes.len() >= 4,
                "{topology:?} seed {seed}: only {} land luxuries on the map",
                homes.len()
            );
            for (luxury, continents) in homes {
                assert_eq!(
                    continents.len(),
                    1,
                    "{topology:?} seed {seed}: {luxury} grows on {continents:?}"
                );
            }
        }
    }
}

/// Strategics are shared out by continent: each gets every type it has the
/// ground for, never fewer than one, and the class as a whole takes its
/// declared slice of the land (thirty percent of 21.7 percent of it).
#[test]
fn every_strategic_is_on_the_map_in_its_declared_share() {
    let rules = Rules::embedded();
    for topology in [FLAT, GLOBE] {
        for seed in 0..3 {
            let world = standard_world(MapScript::Continents, topology, 92_000 + seed);
            let land = world
                .tiles
                .values()
                .filter(|tile| !rules.is_water(tile))
                .count();
            let mut placed: BTreeMap<Name, usize> = BTreeMap::new();
            for tile in world.tiles.values().filter(|tile| !rules.is_water(tile)) {
                if let Some(resource) = tile.resource {
                    if class_of(&rules, resource) == "strategic" {
                        *placed.entry(resource).or_default() += 1;
                    }
                }
            }
            for (name, spec) in rules.resources.iter() {
                if spec.class == "strategic" && spec.frequency > 0 {
                    assert!(
                        placed.contains_key(name),
                        "{topology:?} seed {seed}: no {name} anywhere"
                    );
                }
            }
            let total: usize = placed.values().sum();
            let declared = land as f64 * 0.30 * 0.217;
            assert!(
                (total as f64) > declared * 0.6 && (total as f64) < declared * 1.4,
                "{topology:?} seed {seed}: {total} strategic deposits on {land} land \
                 tiles, against a declared {declared:.0}"
            );
        }
    }
}

/// `__RemoveOtherDuplicateResources`: a bonus resource with two of its own
/// kind beside it is taken off the map.
#[test]
fn a_bonus_resource_never_stands_between_two_of_its_own_kind() {
    let rules = Rules::embedded();
    for topology in [FLAT, GLOBE] {
        let world = standard_world(MapScript::Continents, topology, 93_000);
        let mut bonus = 0;
        for (pos, tile) in &world.tiles {
            let Some(resource) = tile.resource else {
                continue;
            };
            if class_of(&rules, resource) != "bonus" {
                continue;
            }
            bonus += 1;
            let same = world
                .neighbors(*pos)
                .into_iter()
                .filter(|neighbor| world.tiles[neighbor].resource == Some(resource))
                .count();
            assert!(
                same < 2,
                "{topology:?}: {resource} at {pos:?} has {same} of its kind beside it"
            );
        }
        assert!(bonus > 100, "{topology:?}: only {bonus} bonus resources");
    }
}

/// `AddIceToMap` seeds the first and last rows and grows every later layer
/// on water already touching ice. So a flat map's ice is two sheets, each
/// joined to its own edge of the map, and none of it is on land.
#[test]
fn sea_ice_grows_in_from_the_two_edge_rows() {
    let world = standard_world(MapScript::Continents, FLAT, 94_000);
    let ice: BTreeSet<Pos> = world
        .tiles
        .iter()
        .filter(|(_, tile)| is_ice(tile))
        .map(|(pos, _)| *pos)
        .collect();
    let share = ice.len() as f64 / world.tiles.len() as f64;
    assert!(
        (0.08..0.30).contains(&share),
        "{:.1}% of the map is ice",
        share * 100.0
    );
    for pos in &ice {
        assert!(
            matches!(world.tiles[pos].terrain.as_str(), "coast" | "ocean"),
            "ice on {}",
            world.tiles[pos].terrain
        );
    }
    let last_row = world.height - 1;
    for sheet in connected_components(&world, &ice) {
        assert!(
            sheet.iter().any(|pos| {
                let row = hex::axial_to_offset(pos.0, pos.1).1;
                row == 0 || row == last_row
            }),
            "a sheet of {} ice tiles touches neither edge row",
            sheet.len()
        );
    }
}

/// On a globe the edge rows are the two polar caps, so the ice is two caps
/// and the water between them is open.
#[test]
fn a_globes_sea_ice_is_two_polar_caps() {
    let world = standard_world(MapScript::Continents, GLOBE, 94_100);
    let (mut north, mut south) = (0, 0);
    for (pos, tile) in &world.tiles {
        if !is_ice(tile) {
            continue;
        }
        let (_, latitude) = world.lon_lat(*pos);
        assert!(
            latitude.abs() > 45.0,
            "ice at latitude {latitude:.0}, in the temperate sea"
        );
        if latitude > 0.0 {
            north += 1;
        } else {
            south += 1;
        }
    }
    assert!(
        north > 20 && south > 20,
        "caps of {north} and {south} tiles"
    );
}

/// `CoastalLowlands.lua` marks the lowest 45 percent of the shore it scores,
/// in three even bands, and never a hill, a mountain or a wonder.
#[test]
fn the_low_shore_is_marked_in_three_even_bands() {
    let rules = Rules::embedded();
    for topology in [FLAT, GLOBE] {
        let world = standard_world(MapScript::Continents, topology, 95_000);
        let mut bands = [0usize; 4];
        for (pos, tile) in &world.tiles {
            if tile.coastal_lowland == 0 {
                continue;
            }
            bands[usize::from(tile.coastal_lowland)] += 1;
            assert!(
                !rules.is_water(tile) && !tile.hills && tile.terrain != "mountain",
                "{topology:?}: lowland on {} (hills {})",
                tile.terrain,
                tile.hills
            );
            assert!(
                world.neighbors(*pos).into_iter().any(|neighbor| matches!(
                    world.tiles[&neighbor].terrain.as_str(),
                    "coast" | "ocean"
                )),
                "{topology:?}: lowland at {pos:?} is not on the sea"
            );
        }
        let marked = &bands[1..];
        let (least, most) = (
            marked.iter().copied().min().unwrap(),
            marked.iter().copied().max().unwrap(),
        );
        assert!(least > 10, "{topology:?}: bands of {marked:?}");
        assert!(most - least <= 1, "{topology:?}: bands of {marked:?}");
    }
}

/// A stock globe is its script's map read as a Mercator chart: the chart
/// stops short of the poles, as every such map does, and the caps beyond it
/// are the open sea the script keeps along its top and bottom rows.
#[test]
fn a_stock_globes_polar_caps_are_open_sea() {
    let rules = Rules::embedded();
    for script in [
        MapScript::Continents,
        MapScript::Pangaea,
        MapScript::SmallContinents,
        MapScript::Islands,
        MapScript::SevenSeas,
        MapScript::ContinentsIslands,
        MapScript::Primordial,
    ] {
        let world = standard_world(script, GLOBE, 96_000);
        for (pos, tile) in &world.tiles {
            let (_, latitude) = world.lon_lat(*pos);
            assert!(
                latitude.abs() < 72.0 || rules.is_water(tile),
                "{script:?}: {} at latitude {latitude:.0}",
                tile.terrain
            );
        }
    }
}

/// `DoRiver` never steps against the direction a river first set out in, and
/// turns a sixth of a turn at a time. So a river on open, level ground keeps
/// making way: read segment by segment, it never doubles back on its first
/// heading, and it ends at the sea.
#[test]
fn a_river_never_runs_against_the_way_it_set_out() {
    let mut wm = WorldMap::new(40, 30);
    let mut land = Vec::new();
    for row in 3..27 {
        for col in 4..36 {
            let pos = hex::offset_to_axial(col, row);
            wm.tiles.get_mut(&pos).unwrap().terrain = crate::name!("plains");
            land.push(pos);
        }
    }
    let is_water = |pos: Pos| {
        wm.tiles
            .get(&pos)
            .is_none_or(|tile| tile.terrain == "ocean")
    };
    // The block lies clear of the seam, so a tile's place on the page is its
    // axial coordinates laid out as hexes.
    let place = |pos: Pos| {
        (
            f64::from(pos.0) + f64::from(pos.1) / 2.0,
            f64::from(pos.1) * 0.866_025_403_784_438_6,
        )
    };
    let middle = |edge: RiverEdge| {
        let (a, b) = (place(edge.0), place(edge.1));
        ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
    };
    let values = river_values(&wm);
    let nothing_laid = BTreeSet::new();
    let mut walked = 0;
    for seed in 0..200 {
        let mut rng = Rng::new(97_000 + seed);
        let source = hex::offset_to_axial(12 + (seed % 16) as i32, 10 + (seed % 9) as i32);
        let start = inland_corner(&wm, source, &is_water, &mut rng).unwrap();
        let course = trace_river(&wm, start, &values, &nothing_laid, &is_water, &mut rng);
        assert!(
            course.len() >= 3,
            "seed {seed}: a {}-segment river",
            course.len()
        );
        let last = course[course.len() - 1];
        let mouth = shared_neighbors(&wm, last.0, last.1);
        assert!(
            mouth.into_iter().any(is_water),
            "seed {seed}: the river stops short of the sea"
        );
        // The first segment runs square to the line between its two banks,
        // toward the second segment.
        let (a, b) = (place(course[0].0), place(course[0].1));
        let (first, second) = (middle(course[0]), middle(course[1]));
        let mut heading = (b.1 - a.1, a.0 - b.0);
        if heading.0 * (second.0 - first.0) + heading.1 * (second.1 - first.1) < 0.0 {
            heading = (-heading.0, -heading.1);
        }
        for pair in course.windows(2) {
            let (from, to) = (middle(pair[0]), middle(pair[1]));
            let way = heading.0 * (to.0 - from.0) + heading.1 * (to.1 - from.1);
            assert!(
                way > -1e-6,
                "seed {seed}: the river doubles back by {way:.2}"
            );
        }
        walked += course.len();
    }
    assert!(walked > 2_000, "only {walked} segments walked");
}

fn sheet_of(terrain: &str) -> WorldMap {
    let mut wm = WorldMap::new(44, 26);
    for tile in wm.tiles.values_mut() {
        tile.terrain = Name::new(terrain);
        tile.hills = false;
        tile.feature = None;
        tile.resource = None;
    }
    wm
}

/// `CanHaveResource`. In 650 recorded games lakes hold Fish, Crabs, Pearls,
/// Amber and Oil and never Whales, 1,503 of 1,533 Ambers at sea have land
/// beside them, and nothing but an Antiquity Site stands beside Torres del
/// Paine.
#[test]
fn a_lake_takes_what_the_coast_takes_but_whales() {
    let rules = Rules::embedded();
    let at = hex::offset_to_axial(20, 12);
    let grows =
        |wm: &WorldMap, resource: &str| resources::can_have(wm, &rules, at, Name::new(resource));
    let mut lake = sheet_of("grassland");
    lake.tiles.get_mut(&at).unwrap().terrain = "lake".into();
    for (resource, fits) in [
        ("fish", true),
        ("crabs", true),
        ("pearls", true),
        ("amber", true),
        ("oil", true),
        ("whales", false),
        ("wheat", false),
    ] {
        assert_eq!(grows(&lake, resource), fits, "{resource} in a lake");
    }
    let open_sea = sheet_of("coast");
    assert!(grows(&open_sea, "whales") && grows(&open_sea, "fish"));
    assert!(!grows(&open_sea, "amber"), "Amber lies along a shore");

    let mut land = sheet_of("grassland");
    assert!(grows(&land, "cattle"));
    let beside = land.neighbors(at).into_iter().next().unwrap();
    land.tiles.get_mut(&beside).unwrap().feature = Some("torres_del_paine".into());
    assert!(
        !grows(&land, "cattle"),
        "nothing grows beside Torres del Paine"
    );
}

/// `Features.NoRiver`, by `CanHaveFeature`: in 650 recorded games none of 718
/// Oases and 13,003 Reefs has a river on a plot beside it.
#[test]
fn an_oasis_keeps_a_plot_away_from_any_river() {
    let at = hex::offset_to_axial(20, 12);
    let mut wm = sheet_of("desert");
    assert!(oasis_site_is_valid(&wm, at));
    let near = wm.neighbors(at).into_iter().next().unwrap();
    let far = wm
        .neighbors(near)
        .into_iter()
        .find(|plot| wm.distance(at, *plot) == 2)
        .unwrap();
    wm.set_river_edge(near, far, true);
    assert!(!wm.tiles[&at].has_river());
    assert!(!oasis_site_is_valid(&wm, at));
}

/// The shore of a pond is not coastal land, so the pond may grow. The shore of
/// a lake the pass has just made is.
#[test]
fn an_old_pond_may_grow_and_two_new_lakes_stay_apart() {
    let pond = hex::offset_to_axial(20, 12);
    let mut grown = 0;
    for seed in 0..40 {
        let mut wm = sheet_of("grassland");
        wm.tiles.get_mut(&pond).unwrap().terrain = "coast".into();
        let mut land: BTreeSet<Pos> = wm.tiles.keys().copied().collect();
        land.remove(&pond);
        add_lakes(&mut wm, &mut land, 0, &BTreeSet::new(), &mut Rng::new(seed));
        let water = |plot: &Pos| wm.tiles[plot].terrain == "coast";
        let shore = wm.neighbors(pond);
        grown += usize::from(shore.iter().any(water));
        for plot in wm.tiles.keys().filter(|plot| water(plot) && **plot != pond) {
            let joined = wm
                .neighbors(*plot)
                .into_iter()
                .filter(|beside| water(beside) && *beside != pond)
                .count();
            assert_eq!(joined, 0, "seed {seed}: two new lakes touch at {plot:?}");
        }
    }
    // Six plots of shore at one in forty.
    assert!((1..=16).contains(&grown), "the pond grew in {grown} of 40");
}

/// `return pFallback` hands a start over as it lies. No plot of a Tilted Axis
/// map passes every test, so there a start keeps what grows under it.
#[test]
fn a_start_that_is_only_the_best_of_a_poor_region_keeps_its_resource() {
    let rules = Rules::embedded();
    let size = &CIV6_MAP_SIZES[2];
    let under_starts = |script: MapScript| {
        (0..8)
            .flat_map(|seed| {
                let (wm, spawns) = generate_with_script(
                    &rules,
                    size.width,
                    size.height,
                    size.default_players,
                    size.default_city_states,
                    size.natural_wonders,
                    size.continents,
                    script,
                    MapTopology::Flat,
                    MapPoles::default(),
                    &mut Rng::new(52_000 + seed),
                );
                let majors = spawns[..size.default_players].to_vec();
                majors
                    .into_iter()
                    .filter_map(move |start| wm.tiles[&start].resource)
            })
            .count()
    };
    let (tilted, continents) = (
        under_starts(MapScript::TiltedAxis),
        under_starts(MapScript::Continents),
    );
    assert!(tilted >= 2, "{tilted} of 48 Tilted Axis starts");
    assert!(continents <= 2, "{continents} of 48 Continents starts");
}
