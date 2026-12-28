//! Natural Wonders against `NaturalWonderGenerator.lua` and the 210 live maps
//! read for it.

use super::*;
use crate::setup::{MapPoles, MapTopology, CIV6_MAP_SIZES};

fn world(rules: &Rules, size: &str, script: MapScript, seed: u64) -> WorldMap {
    let size = CIV6_MAP_SIZES.iter().find(|row| row.id == size).unwrap();
    let mut rng = Rng::new(seed);
    generate_with_script(
        rules,
        size.width,
        size.height,
        2,
        0,
        size.natural_wonders,
        size.continents,
        script,
        MapTopology::Flat,
        MapPoles::Poles,
        &mut rng,
    )
    .0
}

fn footprints(rules: &Rules, wm: &WorldMap) -> BTreeMap<Name, BTreeSet<Pos>> {
    let mut found: BTreeMap<Name, BTreeSet<Pos>> = BTreeMap::new();
    for (position, tile) in wm.tiles.iter() {
        if let Some(feature) = tile.feature {
            if rules.features[feature].natural_wonder {
                found.entry(feature).or_default().insert(*position);
            }
        }
    }
    found
}

/// A flat board of one terrain, wide enough that its edges stay out of play.
fn board(terrain: &str) -> WorldMap {
    let mut wm = WorldMap::new(20, 20);
    for tile in wm.tiles.values_mut() {
        tile.terrain = terrain.into();
        tile.feature = None;
        tile.resource = None;
        tile.hills = false;
    }
    wm
}

fn centre() -> Pos {
    crate::hex::offset_to_axial(9, 9)
}

/// What a wonder may stand beside, what it leaves of the ground under it, and
/// how far it keeps from the next one, over whole rolled worlds.
#[test]
fn a_rolled_wonder_keeps_every_rule_of_the_script() {
    let rules = Rules::embedded();
    let mut seen = 0;
    for (script, seeds) in [
        (MapScript::Continents, 0..8),
        (MapScript::Pangaea, 8..14),
        (MapScript::Islands, 14..18),
    ] {
        for seed in seeds {
            let wm = world(&rules, "small", script, 9_438_000 + seed);
            let found = footprints(&rules, &wm);
            let ice: Vec<Pos> = (wm.tiles.iter())
                .filter(|(_, tile)| tile.feature.as_deref() == Some("ice"))
                .map(|(position, _)| *position)
                .collect();
            for (name, tiles) in &found {
                seen += 1;
                let spec = &rules.features[*name];
                let placement = &spec.placement;
                assert_eq!(tiles.len(), placement.tiles.max(1), "{name} is not whole");
                for position in tiles {
                    let tile = &wm.tiles[position];
                    let at = format!("{name} at {position:?}, seed {seed}");
                    assert!(!tile.hills && tile.terrain != "mountain", "{at}: not flat");
                    assert!(tile.resource.is_none(), "{at}: a resource");
                    assert!(!(placement.no_river && tile.has_river()), "{at}: a river");
                    assert_eq!(tile.terrain == "lake", spec.lake, "{at}: {}", tile.terrain);
                    if !placement.avoid_feature.is_empty() {
                        let nearest = ice.iter().map(|ice| wm.distance(*ice, *position)).min();
                        assert!(
                            nearest.is_none_or(|gap| gap > 13),
                            "{at}: {nearest:?} from Ice"
                        );
                    }
                    for beside in wm.neighbors(*position) {
                        let other = &wm.tiles[&beside];
                        if other.feature == Some(*name) || other.feature.as_deref() == Some("ice") {
                            continue;
                        }
                        assert!(
                            !(spec.lake && other.terrain == "lake"),
                            "{at}: beside a lake"
                        );
                        assert!(
                            !placement.not_adjacent_terrain.contains(&other.terrain),
                            "{at}: beside {}",
                            other.terrain
                        );
                    }
                }
                for (other, theirs) in &found {
                    if other != name {
                        for (a, b) in tiles
                            .iter()
                            .flat_map(|a| theirs.iter().map(move |b| (a, b)))
                        {
                            let gap = wm.distance(*a, *b);
                            assert!(gap >= 8, "{name} and {other} are {gap} apart, seed {seed}");
                        }
                    }
                }
            }
        }
    }
    assert!(seen > 40, "only {seen} wonders over eighteen worlds");
}

/// A world with no ground for any wonder ends with none. The script never
/// makes room for one.
#[test]
fn a_wonder_that_fits_nowhere_is_not_placed() {
    let rules = Rules::embedded();
    let snow = place_natural_wonders(
        board("snow"),
        BTreeMap::new(),
        &rules,
        5,
        MapScript::Continents,
        &[],
        &mut Rng::new(1),
    );
    let found = footprints(&rules, &snow);
    // Only Eyjafjallajokull stands on Snow.
    assert_eq!(found.len(), 1, "{:?}", found.keys().collect::<Vec<_>>());
    assert!(found.contains_key(&crate::name!("eyjafjallajokull")));
    assert!(snow.tiles.values().all(|tile| tile.terrain == "snow"));

    // An exclusion is binding even when no other wonder has a site.
    let without = place_natural_wonders(
        board("snow"),
        BTreeMap::new(),
        &rules,
        5,
        MapScript::Continents,
        &["eyjafjallajokull"],
        &mut Rng::new(1),
    );
    assert!(footprints(&rules, &without).is_empty());
}

/// `ResetTerrain`: Everest stands on flat ground of its Mountains' climate.
#[test]
fn a_mountain_wonder_stands_on_flat_ground_of_the_same_climate() {
    let rules = Rules::embedded();
    let mut wm = board("plains");
    let anchor = centre();
    let peaks = [
        anchor,
        wm.step(anchor, NORTH_EAST).unwrap(),
        wm.step(anchor, EAST).unwrap(),
    ];
    let mut under = BTreeMap::new();
    for peak in peaks {
        wm.tiles.get_mut(&peak).unwrap().terrain = crate::name!("mountain");
        under.insert(peak, crate::name!("tundra"));
    }
    let name = "mount_everest";
    let wonder = Wonder {
        name,
        spec: &rules.features[name],
        beside: 0,
        not_beside: 0,
    };
    let lies = legal_footprint(&wm, &wonder.spec.placement, anchor, |position| {
        wonder_ground(
            &wonder.spec.placement,
            &wm.tiles[&position],
            under.get(&position),
        )
    })
    .expect("three Mountains in a triangle hold Everest");
    assert_eq!(lies.iter().collect::<BTreeSet<_>>(), peaks.iter().collect());
    lay_wonder(&mut wm, &under, &wonder, &lies);
    for peak in peaks {
        let tile = &wm.tiles[&peak];
        assert_eq!(tile.terrain, "tundra");
        assert!(!tile.hills);
        assert!(!rules.is_passable(tile), "Everest is no less impassable");
    }
}

/// The layouts the script writes out by heading, on a flat map.
#[test]
fn a_scripted_wonder_lies_the_way_its_script_says() {
    let rules = Rules::embedded();
    let wm = board("plains");
    let anchor = centre();
    let ways = |name: &str| {
        let placement = &rules.features[name].placement;
        wonder_footprints(&wm, placement, anchor, placement.tiles)
    };
    let at = |headings: &[usize]| -> Vec<Pos> {
        std::iter::once(anchor)
            .chain(headings.iter().map(|h| wm.step(anchor, *h).unwrap()))
            .collect()
    };
    for name in ["yosemite", "torres_del_paine", "eyjafjallajokull"] {
        assert_eq!(ways(name), [at(&[EAST])], "{name} runs west to east");
    }
    assert_eq!(ways("paititi"), [at(&[SOUTH_EAST, SOUTH_WEST])]);
    // The rest open north-east when they can.
    assert_eq!(ways("dead_sea")[0], at(&[NORTH_EAST]));
    assert_eq!(ways("gobustan")[0], at(&[NORTH_EAST, EAST]));
}

/// `PLACEMENT_CLIFFS_DOVER` and `PLACEMENT_GIANTS_CAUSEWAY` read the sea
/// around the first hex to find the second, and the script cuts cliffs along
/// what they lay.
#[test]
fn the_shore_names_the_second_hex_of_dover_and_the_causeway() {
    let rules = Rules::embedded();
    let anchor = centre();
    let lies = |name: &str, sea: &[usize]| {
        let mut wm = board("plains");
        for heading in sea {
            let position = wm.step(anchor, *heading).unwrap();
            wm.tiles.get_mut(&position).unwrap().terrain = crate::name!("coast");
        }
        let second = legal_footprint(&wm, &rules.features[name].placement, anchor, |p| {
            !is_water(&wm.tiles[&p])
        })
        .map(|footprint| footprint[1]);
        second.map(|second| wm.direction_to(anchor, second).unwrap())
    };
    let dover = "cliffs_of_dover";
    assert_eq!(lies(dover, &[WEST, SOUTH_WEST]), Some(SOUTH_EAST));
    assert_eq!(lies(dover, &[SOUTH_WEST, SOUTH_EAST]), Some(EAST));
    assert_eq!(lies(dover, &[SOUTH_EAST, EAST]), Some(NORTH_EAST));
    // The first case that fits decides, even where its second hex is sea.
    assert_eq!(lies(dover, &[WEST, SOUTH_WEST, SOUTH_EAST]), None);
    assert_eq!(lies(dover, &[NORTH_WEST, NORTH_EAST]), None);
    let causeway = "giants_causeway";
    assert_eq!(lies(causeway, &[NORTH_EAST, EAST]), Some(EAST));
    assert_eq!(lies(causeway, &[WEST, SOUTH_WEST]), Some(SOUTH_WEST));
    assert_eq!(lies(causeway, &[]), None);
}

/// `SetNaturalCliff`: no landing on the Cliffs of Dover.
#[test]
fn a_scripted_wonder_gets_cliffs_along_its_shore() {
    let rules = Rules::embedded();
    let anchor = centre();
    let mut wm = board("plains");
    let shore = [SOUTH_WEST, SOUTH_EAST].map(|heading| wm.step(anchor, heading).unwrap());
    for position in shore {
        wm.tiles.get_mut(&position).unwrap().terrain = crate::name!("coast");
    }
    let name = "cliffs_of_dover";
    let wonder = Wonder {
        name,
        spec: &rules.features[name],
        beside: 0,
        not_beside: 0,
    };
    let second = wm.step(anchor, EAST).unwrap();
    lay_wonder(&mut wm, &BTreeMap::new(), &wonder, &[anchor, second]);
    for position in shore {
        assert!(wm.has_cliff_edge(anchor, position));
    }
    let inland = wm.step(anchor, WEST).unwrap();
    assert!(!wm.has_cliff_edge(anchor, inland));
}

/// `Features.AddsFreshWater` and `Features.Lake`. Every one of the 384 dry
/// land hexes seen beside the first four in live games has fresh water, and
/// 273 of 290 beside the two salt lakes have none (the rest touch other water).
#[test]
fn four_wonders_and_no_salt_lake_water_the_land_beside_them() {
    let rules = Rules::embedded();
    let wet: BTreeSet<&str> = rules
        .features
        .iter()
        .filter(|(_, spec)| spec.fresh_water)
        .map(|(name, _)| name.as_str())
        .collect();
    let named = [
        "oasis",
        "crater_lake",
        "ik_kil",
        "pamukkale",
        "fountain_of_youth",
    ];
    assert_eq!(wet, named.into_iter().collect());
    let mut tile = Tile::new((0, 0));
    tile.terrain = crate::name!("lake");
    assert!(rules.is_fresh_water_source(&tile));
    for (name, waters) in [
        ("crater_lake", true),
        ("dead_sea", false),
        ("lake_retba", false),
    ] {
        assert!(rules.features[name].lake);
        tile.feature = Some(name.into());
        assert_eq!(rules.is_fresh_water_source(&tile), waters, "{name}");
    }
    tile.terrain = crate::name!("plains");
    tile.feature = Some("ik_kil".into());
    assert!(rules.is_fresh_water_source(&tile));
    tile.feature = Some("uluru".into());
    assert!(!rules.is_fresh_water_source(&tile));
}

/// The game does not count coast under Sea Ice as coast.
#[test]
fn a_frozen_shore_is_no_coast_to_a_wonder() {
    let anchor = centre();
    let mut wm = board("tundra");
    let shore = wm.step(anchor, WEST).unwrap();
    wm.tiles.get_mut(&shore).unwrap().terrain = crate::name!("coast");
    let index = wm.tiles.index_of(anchor).unwrap();
    let coast = wonder_terrain_bit("coast");
    assert_ne!(survey_wonder_sites(&wm)[index].terrains & coast, 0);
    wm.tiles.get_mut(&shore).unwrap().feature = Some(crate::name!("ice"));
    assert_eq!(survey_wonder_sites(&wm)[index].terrains & coast, 0);
}

/// Whether `name` may have a hex at `position`.
fn may_stand(rules: &Rules, wm: &WorldMap, name: &str, position: Pos) -> bool {
    let spec = &rules.features[name];
    let wonder = Wonder {
        name,
        spec,
        beside: wonder_terrain_mask(&spec.placement.adjacent_terrain),
        not_beside: wonder_terrain_mask(&spec.placement.not_adjacent_terrain),
    };
    wonder_anchor(
        wm,
        &wonder,
        position,
        &survey_wonder_sites(wm),
        &BTreeMap::new(),
    )
}

/// Crater Lake, the Dead Sea and Lake Retba keep off every lake: none of 225
/// logged hexes has one beside it. A lake of a single hex may become Crater
/// Lake itself, as 2 of 58 had.
#[test]
fn a_lake_wonder_takes_over_a_small_lake_and_stands_beside_none() {
    let rules = Rules::embedded();
    let anchor = centre();
    let mut wm = board("plains");
    assert!(may_stand(&rules, &wm, "crater_lake", anchor));
    wm.tiles.get_mut(&anchor).unwrap().terrain = crate::name!("lake");
    assert!(may_stand(&rules, &wm, "crater_lake", anchor));
    assert!(!may_stand(&rules, &wm, "pantanal", anchor));
    for beside in wm.neighbors(anchor) {
        assert!(!may_stand(&rules, &wm, "crater_lake", beside));
        assert!(!may_stand(&rules, &wm, "lake_retba", beside));
        assert!(may_stand(&rules, &wm, "pantanal", beside));
    }
    let beside = wm.step(anchor, EAST).unwrap();
    wm.tiles.get_mut(&beside).unwrap().terrain = crate::name!("lake");
    assert!(!may_stand(&rules, &wm, "crater_lake", anchor));
}

/// The distance is the map's plots over 256 and 24 at most, and the first hex
/// that will do is one further. Of 315 logged hexes on Small maps the nearest
/// is 14 from Ice, and of 108 on Duel maps 5.
#[test]
fn a_sea_wonder_keeps_its_distance_from_ice() {
    let rules = Rules::embedded();
    for (width, height, kept) in [
        (44, 26, 4),
        (60, 38, 8),
        (74, 46, 13),
        (84, 54, 17),
        (96, 60, 22),
        (106, 66, 24),
    ] {
        let mut wm = WorldMap::new(width, height);
        assert_eq!(hexes_kept_from_ice(&wm), kept, "{width} by {height}");
        for tile in wm.tiles.values_mut() {
            tile.terrain = crate::name!("ocean");
            tile.feature = None;
            tile.resource = None;
        }
        let row = height / 2;
        let ice = crate::hex::offset_to_axial(2, row);
        wm.tiles.get_mut(&ice).unwrap().feature = Some(crate::name!("ice"));
        for (gap, may) in [(1, false), (kept, false), (kept + 1, true)] {
            let position = crate::hex::offset_to_axial(2 + gap, row);
            let at = format!("{gap} from Ice, {width} by {height}");
            assert_eq!(wm.distance(ice, position), gap, "{at}");
            assert_eq!(
                may_stand(&rules, &wm, "bermuda_triangle", position),
                may,
                "{at}"
            );
        }
    }
}

/// Print how often each wonder is drawn. `cargo test -- --ignored --nocapture`.
#[test]
#[ignore = "a census, not a check"]
fn natural_wonder_census() {
    let rules = Rules::embedded();
    for (size, script, maps) in [
        ("small", MapScript::Continents, 60),
        ("standard", MapScript::Pangaea, 30),
        ("duel", MapScript::Continents, 100),
    ] {
        let mut drawn: BTreeMap<Name, usize> = BTreeMap::new();
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        for seed in 0..maps {
            let found = footprints(&rules, &world(&rules, size, script, 7_000 + seed));
            *counts.entry(found.len()).or_default() += 1;
            for name in found.keys() {
                *drawn.entry(*name).or_default() += 1;
            }
        }
        println!("{size} {script:?}: wonders a world {counts:?}");
        println!("  {drawn:?}");
    }
}
