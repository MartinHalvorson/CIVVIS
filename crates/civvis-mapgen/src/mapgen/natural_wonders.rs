//! Natural Wonders: drawing the roster and planting each one where the shipped
//! script would.
//!
//! `place_natural_wonders` follows `NaturalWonderGenerator.lua`. It lists the
//! hexes where each wonder fits whole, gives every wonder with such a hex one
//! roll, and plants the highest rolls as far from each other as it can. The
//! helpers read which ground a wonder takes (`wonder_ground`, `wonder_anchor`),
//! how it lies on it (`wonder_footprints`, `legal_footprint`) and, on a map of
//! Earth, where it really is (`EARTH_WONDERS`, `earth_footprint`).
//!
//! `mapgen.rs` imports everything here; items the rest of `mapgen` uses are
//! `pub(super)`.

use super::*;
use crate::rules::{FeaturePlacement, FeatureSpec, WonderShape};
use crate::shared_sort::SharedSort;
use crate::world::Tile;

mod league;

#[cfg(test)]
mod tests;

/// One Natural Wonder of the roster, with its ring rules as bit masks.
struct Wonder<'a> {
    name: &'a str,
    spec: &'a FeatureSpec,
    beside: u32,
    not_beside: u32,
}

/// Plant the map's Natural Wonders, and hand the map back.
///
/// The script never makes room for a wonder: one that fits nowhere gets no
/// roll, one whose last site another wonder has taken is passed over for the
/// next, and a map can end with fewer than its size allows. So a wonder that
/// needs rare ground is rare. Zhangye Danxia, which wants three Mountains in
/// a line away from the sea, was in 4 of 210 live games and the Galapagos in
/// 21.
pub(super) fn place_natural_wonders(
    mut wm: WorldMap,
    mountain_terrain: BTreeMap<Pos, Name>,
    rules: &Rules,
    num_natural_wonders: usize,
    script: MapScript,
    excluded: &[&str],
    rng: &mut Rng,
) -> WorldMap {
    if num_natural_wonders == 0 {
        return wm;
    }
    // --- `__FindValidLocs`: every hex where each wonder fits whole, read
    // before any of them is down.
    let survey = survey_wonder_sites(&wm);
    let roster: Vec<Wonder> = rules
        .features
        .iter()
        .filter(|(_, spec)| spec.natural_wonder)
        .map(|(name, spec)| Wonder {
            name: name.as_str(),
            spec,
            beside: wonder_terrain_mask(&spec.placement.adjacent_terrain),
            not_beside: wonder_terrain_mask(&spec.placement.not_adjacent_terrain),
        })
        .collect();
    let stands = |wm: &WorldMap, wonder: &Wonder, position: Pos| {
        wonder_anchor(wm, wonder, position, &survey, &mountain_terrain)
    };
    let positions: Vec<Pos> = wm.tiles.keys().copied().collect();
    let sites: Vec<Vec<Pos>> = roster
        .iter()
        .map(|wonder| {
            let placement = &wonder.spec.placement;
            positions
                .iter()
                .copied()
                .filter(|anchor| {
                    legal_footprint(&wm, placement, *anchor, |p| stands(&wm, wonder, p)).is_some()
                })
                .collect()
        })
        .collect();

    // --- one roll of 0-99 for each wonder with a site, highest first. On a
    // map of Earth every wonder has its own address and they all roll.
    let on_earth = script.is_fixed_geography();
    let mut draw: Vec<(usize, usize)> = (0..roster.len())
        .filter(|index| on_earth || !sites[*index].is_empty())
        .map(|index| (rng.below(100), index))
        .collect();
    draw.sort_by_shared(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));

    // --- `__PlaceWonders`.
    let mut anchors: Vec<Pos> = Vec::new();
    let mut taken: Vec<Pos> = Vec::new();
    for (_, index) in draw {
        if anchors.len() >= num_natural_wonders {
            break;
        }
        let wonder = &roster[index];
        let mut footprint = None;
        if on_earth {
            footprint = earth_footprint(&wm, rules, wonder, &taken);
        }
        if footprint.is_none() {
            // `__ScorePlots`: a hundred points a hex up to ten hexes from the
            // nearest wonder, one a hex beyond, and up to 99 at random.
            let best = sites[index]
                .iter()
                .map(|site| {
                    let nearest = anchors.iter().map(|other| wm.distance(*site, *other)).min();
                    let spread = match nearest {
                        Some(distance @ ..=10) => distance * 100,
                        Some(distance) => 1000 + (distance - 10),
                        None => 0,
                    };
                    (spread + rng.below(100) as i32, *site)
                })
                .reduce(|best, next| if next.0 > best.0 { next } else { best });
            // The best site is tried and no other.
            let clear = |position: Pos| {
                taken
                    .iter()
                    .all(|other| wm.distance(*other, position) >= MIN_WONDER_DISTANCE)
            };
            footprint = best
                .and_then(|(_, anchor)| {
                    legal_footprint(&wm, &wonder.spec.placement, anchor, |position| {
                        clear(position) && stands(&wm, wonder, position)
                    })
                })
                .filter(|footprint| footprint.iter().all(|position| clear(*position)));
        }
        let Some(footprint) = footprint else {
            continue;
        };
        // Keep the normal site rolls, even for an excluded wonder. When
        // its sites are already taken the entire seed stays unchanged.
        // Otherwise let the next eligible wonder fill this slot.
        if excluded.contains(&wonder.name) {
            continue;
        }
        anchors.push(footprint[0]);
        taken.extend(&footprint);
        lay_wonder(&mut wm, &mountain_terrain, wonder, &footprint);
    }
    wm
}

/// One more than `Features.MinDistanceNW`, which is 8 on every Natural Wonder
/// and is asked to be passed: no hex of one lies closer than this to a hex of
/// another. (In 650 recorded games 15 pairs are 9 apart and none is nearer.)
pub(super) const MIN_WONDER_DISTANCE: i32 = 9;

fn is_sea(tile: &Tile) -> bool {
    matches!(tile.terrain.as_str(), "coast" | "ocean")
}

fn is_water(tile: &Tile) -> bool {
    is_sea(tile) || tile.terrain == "lake"
}

/// Put a wonder on its hexes.
///
/// The script calls `ResetTerrain` on every one of them, which turns Hills and
/// Mountains into the flat ground of the same climate: Everest stands on flat
/// Grassland that happens to be impassable. All 1,022 wonder hexes seen in 210
/// live games are flat ground or water. A wonder the script lays out itself
/// also gets a cliff on each shore.
fn lay_wonder(
    wm: &mut WorldMap,
    mountain_terrain: &BTreeMap<Pos, Name>,
    wonder: &Wonder,
    footprint: &[Pos],
) {
    let placement = &wonder.spec.placement;
    let mountain = crate::name!("mountain");
    // The climates the wonder's rule names, Mountains by what is under them.
    // Only a wonder brought to its address on Earth can stand on another.
    let climates: Vec<Name> = placement
        .terrain
        .iter()
        .filter(|terrain| **terrain != mountain)
        .chain(&placement.mountain_terrain)
        .copied()
        .collect();
    for position in footprint {
        let tile = wm.tiles.get_mut(position).unwrap();
        if !is_water(tile) {
            let ground = if tile.terrain == mountain {
                mountain_terrain.get(position).copied()
            } else {
                Some(tile.terrain)
            };
            tile.terrain = if wonder.spec.lake {
                crate::name!("lake")
            } else {
                ground
                    .filter(|ground| climates.contains(ground))
                    .unwrap_or(climates[0])
            };
            tile.hills = false;
        }
        tile.feature = Some(wonder.name.into());
        tile.resource = None;
        tile.improvement = None;
    }
    if !placement.shape.is_custom() {
        return;
    }
    for position in footprint {
        if is_water(&wm.tiles[position]) {
            continue;
        }
        for neighbor in wm.neighbors(*position) {
            if wm.get(neighbor).is_some_and(is_water) {
                wm.set_cliff_edge(*position, neighbor, true);
            }
        }
    }
}

/// The wonder's hexes at its real address on a map of Earth.
///
/// There a Natural Wonder is not placed, it is found, so the search starts at
/// the hex nearest its address and stays within `EARTH_WONDER_REACH` of it, up
/// to four times that. The ring rules are not asked: Uluru's own ground is
/// already desert, and where the grid and the rule disagree the grid is the
/// one that is real. The wonder still lands in its own element, off a river
/// where its rule says so, and never on top of another wonder. It may grow
/// through Woods, because Earth's own forests are already down.
///
/// Size gives way before address does. Bohol is one hex on most of these
/// worlds and the Chocolate Hills cover four; a smaller wonder in the right
/// place is a truer map than a whole one elsewhere.
fn earth_footprint(
    wm: &WorldMap,
    rules: &Rules,
    wonder: &Wonder,
    taken: &[Pos],
) -> Option<Vec<Pos>> {
    let (longitude, latitude) = earth_wonder_site(wonder.name)?;
    let placement = &wonder.spec.placement;
    let footprint = placement.tiles.max(1);
    let wants_water = placement
        .terrain
        .iter()
        .all(|terrain| matches!(terrain.as_str(), "coast" | "ocean"));
    let unclaimed = |tile: &Tile| {
        tile.resource.is_none()
            && tile
                .feature
                .and_then(|feature| rules.features.get(feature))
                .is_none_or(|feature| !feature.natural_wonder)
    };
    let is_open = |tile: &Tile| {
        is_sea(tile) == wants_water && unclaimed(tile) && !(placement.no_river && tile.has_river())
    };
    let toward = earth_direction(longitude, latitude);
    let home = nearest_tile(wm, longitude, latitude);
    let mut by_distance: Vec<Pos> = wm
        .tiles
        .iter()
        .filter(|(position, tile)| {
            is_open(tile)
                && home.is_none_or(|home| wm.distance(home, **position) <= 4 * EARTH_WONDER_REACH)
        })
        .map(|(position, _)| *position)
        .collect();
    by_distance.sort_by_shared(|a, b| {
        dot(wm.direction(*b), toward)
            .partial_cmp(&dot(wm.direction(*a), toward))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for reach in [1, 2, 4].map(|step| step * EARTH_WONDER_REACH) {
        for size in (1..=footprint).rev() {
            let water_tiles = placement.water_tiles.min(size - 1);
            let fits = |cluster: &Vec<Pos>| {
                cluster.iter().enumerate().all(|(slot, position)| {
                    let tile = &wm.tiles[position];
                    if taken.contains(position) {
                        false
                    } else if slot >= size - water_tiles {
                        tile.terrain == "coast" && unclaimed(tile)
                    } else {
                        is_open(tile)
                    }
                }) && (placement.shape != WonderShape::CoastalTriangle
                    || size != footprint
                    || coastal_triangle_is_valid(wm, cluster))
            };
            for anchor in &by_distance {
                if home.is_some_and(|home| wm.distance(home, *anchor) > reach) {
                    continue;
                }
                let found = wonder_footprints(wm, placement, *anchor, size)
                    .into_iter()
                    .find(fits);
                if found.is_some() {
                    return found;
                }
            }
        }
    }
    None
}

/// Where every natural wonder in the roster actually is, in
/// `(longitude, latitude)` degrees, for the one map script that can put them
/// there. A true-start Earth still draws only its map size's allowance from
/// the same roll every other script uses, so *which* wonders a game gets is
/// still rolled — but each one it gets is where it belongs, not on the first
/// patch of the right ground the search happened to find.
///
/// Three of these are places only in the sense that the story puts them
/// somewhere: the Bermuda Triangle is the vertex off Bermuda itself, the
/// Fountain of Youth is where Ponce de Leon was said to have looked for it,
/// and Paititi is the stretch of Amazon headwater the legend places it in.
pub(super) const EARTH_WONDERS: [(&str, f64, f64); 34] = [
    ("great_barrier_reef", 146.8, -18.3),
    ("crater_lake", -122.11, 42.94),
    ("pantanal", -56.8, -17.5),
    ("uluru", 131.04, -25.34),
    ("yosemite", -119.54, 37.75),
    ("dead_sea", 35.5, 31.5),
    ("mount_everest", 86.93, 27.99),
    ("pamukkale", 29.12, 37.92),
    ("torres_del_paine", -73.0, -50.98),
    ("eye_of_the_sahara", -11.4, 21.12),
    ("zhangye_danxia", 100.13, 38.92),
    ("ha_long_bay", 107.05, 20.9),
    ("cliffs_of_dover", 1.35, 51.13),
    ("giants_causeway", -6.51, 55.24),
    ("galapagos_islands", -90.4, -0.6),
    ("matterhorn", 7.66, 45.98),
    ("kilimanjaro", 37.35, -3.07),
    ("piopiotahi", 167.92, -44.62),
    ("ik_kil", -88.57, 20.68),
    ("gobustan", 49.4, 40.1),
    ("ubsunur_hollow", 92.8, 50.3),
    ("mato_tipila", -104.72, 44.59),
    ("delicate_arch", -109.5, 38.74),
    ("chocolate_hills", 124.14, 9.92),
    ("vesuvius", 14.43, 40.82),
    ("lake_retba", -17.23, 14.84),
    ("bermuda_triangle", -65.0, 27.0),
    ("eyjafjallajokull", -19.62, 63.63),
    ("fountain_of_youth", -81.31, 29.9),
    ("lysefjord", 6.2, 59.0),
    ("paititi", -71.0, -12.5),
    ("mount_roraima", -60.76, 5.14),
    ("tsingy_de_bemaraha", 44.75, -18.7),
    ("sahara_el_beyda", 27.8, 27.2),
];

/// How far from a wonder's true address the search walks before it will
/// consider a smaller wonder, and — at four times this — before it gives up on
/// the address entirely.
///
/// A wonder whose own hex is taken should move to the next hill along, and
/// past that it is better off smaller than elsewhere. The outer ring exists
/// for the one case where even a single hex will not do: the Giant's Causeway
/// may not stand on a river, and the two islands it belongs to are small
/// enough that a seed can put a river across every coastal hex of them.
pub(super) const EARTH_WONDER_REACH: i32 = 3;

/// Where a natural wonder is on Earth, if it is one of the ones that is.
fn earth_wonder_site(wonder: &str) -> Option<(f64, f64)> {
    EARTH_WONDERS
        .iter()
        .find(|(name, _, _)| *name == wonder)
        .map(|(_, longitude, latitude)| (*longitude, *latitude))
}

/// Base terrains a Natural Wonder placement rule can name, in bit order.
/// `mountain` covers every coloured `TERRAIN_*_MOUNTAIN` variant.
const WONDER_TERRAIN_BITS: [&str; 9] = [
    "grassland",
    "plains",
    "desert",
    "tundra",
    "snow",
    "coast",
    "ocean",
    "mountain",
    "lake",
];

fn wonder_terrain_bit(terrain: &str) -> u32 {
    match WONDER_TERRAIN_BITS.iter().position(|name| *name == terrain) {
        Some(index) => 1 << index,
        None => 0,
    }
}

fn wonder_terrain_mask(terrains: &[Name]) -> u32 {
    terrains
        .iter()
        .fold(0, |mask, terrain| mask | wonder_terrain_bit(terrain))
}

/// What a placement rule needs to know about the ring around a hex, read once
/// per hex rather than once per hex per wonder. Thirty-four rosters' worth of
/// neighbour walks is the difference between a scan that costs nothing and one
/// that shows up in a map-generation profile.
#[derive(Clone, Copy)]
pub(super) struct WonderSite {
    /// Bit per neighbouring base terrain, indexed by `WONDER_TERRAIN_BITS`.
    /// Coast under Sea Ice is left out: the game does not count it as coast.
    /// Crater Lake, the Pantanal and Eyjafjallajokull may not stand on the
    /// coast, and live games show all three beside it.
    pub(super) terrains: u32,
    /// Whether any neighbour carries a feature at all (`NoAdjacentFeatures`).
    any_feature: bool,
    /// Hexes of open water between this hex and the nearest land, for the
    /// wonders that ship `MinDistanceLand` / `MaxDistanceLand`. Land is 0.
    pub(super) land_distance: i32,
    /// Hexes to the nearest Sea Ice, for `Feature_NotNearFeatures`.
    ice_distance: i32,
}

/// How far a wonder of `Feature_NotNearFeatures` stays from Sea Ice, which is
/// all those rows name: no Ice within this many hexes. It is the map's plots
/// times `AVOID_FEATURE_MAX_MULTIPLIER` (0.004, which the game rounds down to
/// 1/256), and `AVOID_FEATURE_MAX_THRESHOLD` (24) at most: 4 on a Duel map, 13
/// on a Small one, 17 on a Standard one.
fn hexes_kept_from_ice(wm: &WorldMap) -> i32 {
    (wm.tiles.len() / 256).min(24) as i32
}

/// Read the ring around every hex once, so the roster-wide eligibility scan
/// below is a handful of integer tests per wonder per hex.
fn survey_wonder_sites(wm: &WorldMap) -> Vec<WonderSite> {
    let ice = crate::name!("ice");
    let positions: Vec<Pos> = wm.tiles.keys().copied().collect();
    let mut survey = Vec::with_capacity(positions.len());
    let mut shore: VecDeque<usize> = VecDeque::new();
    let mut pack: VecDeque<usize> = VecDeque::new();
    for (index, (position, tile)) in wm.tiles.iter().enumerate() {
        let mut terrains = 0;
        let mut any_feature = false;
        for neighbor in wm.neighbors(*position) {
            let Some(other) = wm.tiles.get(&neighbor) else {
                continue;
            };
            if other.feature != Some(ice) {
                terrains |= wonder_terrain_bit(&other.terrain);
            }
            any_feature |= other.feature.is_some();
        }
        let land = !is_sea(tile);
        if land {
            shore.push_back(index);
        }
        let frozen = tile.feature == Some(ice);
        if frozen {
            pack.push_back(index);
        }
        survey.push(WonderSite {
            terrains,
            any_feature,
            land_distance: if land { 0 } else { i32::MAX },
            ice_distance: if frozen { 0 } else { i32::MAX },
        });
    }
    // One multi-source breadth-first walk out from the coastline gives every
    // water hex its distance to land, which is what the offshore wonders are
    // placed by: the Great Barrier Reef hugs the shore, the Galapagos do not.
    // Another from the Sea Ice says how far off the pack each hex is.
    walk_out(wm, &positions, shore, &mut survey, |site| {
        &mut site.land_distance
    });
    walk_out(wm, &positions, pack, &mut survey, |site| {
        &mut site.ice_distance
    });
    survey
}

/// Fill in one of the survey's distances, outward from the hexes where it is 0.
fn walk_out(
    wm: &WorldMap,
    positions: &[Pos],
    mut frontier: VecDeque<usize>,
    survey: &mut [WonderSite],
    distance: impl Fn(&mut WonderSite) -> &mut i32,
) {
    while let Some(index) = frontier.pop_front() {
        let next = *distance(&mut survey[index]) + 1;
        for neighbor in wm.neighbors(positions[index]) {
            let Some(neighbor_index) = wm.tiles.index_of(neighbor) else {
                continue;
            };
            let known = distance(&mut survey[neighbor_index]);
            if *known > next {
                *known = next;
                frontier.push_back(neighbor_index);
            }
        }
    }
}

/// Whether this hex is ground the wonder can stand on, ignoring its
/// surroundings. Every hex of a multi-hex wonder has to pass this.
pub(super) fn wonder_ground(
    placement: &FeaturePlacement,
    tile: &Tile,
    mountain_terrain: Option<&Name>,
) -> bool {
    if tile.feature.is_some() || tile.resource.is_some() {
        return false;
    }
    if !placement
        .terrain
        .iter()
        .any(|terrain| terrain == &tile.terrain)
    {
        return false;
    }
    if placement.hills.is_some_and(|hills| hills != tile.hills) {
        return false;
    }
    if tile.terrain == "mountain"
        && !placement.mountain_terrain.is_empty()
        && mountain_terrain.is_none_or(|terrain| !placement.mountain_terrain.contains(terrain))
    {
        return false;
    }
    !(placement.no_river && tile.has_river())
}

/// Whether the wonder can be anchored here: the ground test plus everything
/// its rule says about the ring around it.
fn wonder_anchor(
    wm: &WorldMap,
    wonder: &Wonder,
    position: Pos,
    survey: &[WonderSite],
    mountain_terrain: &BTreeMap<Pos, Name>,
) -> bool {
    let placement = &wonder.spec.placement;
    let Some(index) = wm.tiles.index_of(position) else {
        return false;
    };
    let (Some(tile), Some(site)) = (wm.tiles.get(&position), survey.get(index)) else {
        return false;
    };
    // A wonder that is a lake may take over one, whatever ground its rule names,
    // but never stands beside one: so only a lake of a single hex will do.
    let lake = wonder.spec.lake;
    if lake && site.terrains & wonder_terrain_bit("lake") != 0 {
        return false;
    }
    let takes_a_lake = lake && tile.terrain == "lake" && tile.feature.is_none();
    if !(takes_a_lake || wonder_ground(placement, tile, mountain_terrain.get(&position)))
        || (placement.no_river && !clear_of_rivers(wm, position))
    {
        return false;
    }
    if !placement.adjacent_terrain.is_empty() && site.terrains & wonder.beside == 0 {
        return false;
    }
    if site.terrains & wonder.not_beside != 0 {
        return false;
    }
    if placement.no_adjacent_features && site.any_feature {
        return false;
    }
    if let Some([near, far]) = placement.land_distance {
        if site.land_distance < near || site.land_distance > far {
            return false;
        }
    }
    if !placement.avoid_feature.is_empty() && site.ice_distance <= hexes_kept_from_ice(wm) {
        return false;
    }
    if (!placement.not_adjacent_types.is_empty()
        || placement.requires_river
        || placement.requires_coast)
        && !league::fits(wm, wonder, position, site, mountain_terrain)
    {
        return false;
    }
    placement.adjacent_feature.is_empty()
        || wm.neighbors(position).into_iter().any(|neighbor| {
            let feature = wm.tiles.get(&neighbor).and_then(|tile| tile.feature);
            feature.is_some_and(|feature| placement.adjacent_feature.contains(&feature))
        })
}

/// Hex headings on a flat map, as `WorldMap::step` counts them.
const EAST: usize = 0;
const SOUTH_EAST: usize = 1;
const SOUTH_WEST: usize = 2;
const WEST: usize = 3;
const NORTH_WEST: usize = 4;
const NORTH_EAST: usize = 5;

/// How many headings a hex has. A flat map's outer rows still have six, two of
/// them off the map; a globe has twelve pentagons.
fn heading_count(wm: &WorldMap, position: Pos) -> usize {
    if wm.sphere().is_some() {
        wm.neighbors(position).len()
    } else {
        6
    }
}

/// The headings a footprint is tried in, first choice first.
///
/// The scripted layouts name their own order. For the rest the engine's order
/// was read off live games, where most pairs run north-east and most triangles
/// and rhombuses open that way: north-east first, then clockwise. A globe has
/// no side that faces the camera, so there every layout may take any heading.
fn headings(wm: &WorldMap, shape: WonderShape, anchor: Pos) -> Vec<usize> {
    if wm.sphere().is_some() {
        return (0..heading_count(wm, anchor)).collect();
    }
    match shape {
        WonderShape::EastWest => vec![EAST],
        // With the hex clockwise from it, south-west.
        WonderShape::PointingUp => vec![SOUTH_EAST],
        WonderShape::Shore => vec![SOUTH_EAST, EAST, NORTH_EAST],
        WonderShape::Causeway => vec![SOUTH_WEST, SOUTH_EAST, WEST, EAST, NORTH_WEST, NORTH_EAST],
        // Each with the hex clockwise from it.
        WonderShape::CoastalTriangle => {
            vec![SOUTH_EAST, EAST, SOUTH_WEST, WEST, NORTH_EAST, NORTH_WEST]
        }
        _ => vec![NORTH_EAST, EAST, SOUTH_EAST, SOUTH_WEST, WEST, NORTH_WEST],
    }
}

/// Continue through `next` in the same direction as the edge from `from`.
/// Wonder sites never use the twelve pentagons, but returning `None` for an
/// odd-degree tile keeps the geometry honest if a custom water map exposes
/// one.
fn straight_wonder_step(wm: &WorldMap, from: Pos, next: Pos) -> Option<Pos> {
    let back = wm.direction_to(next, from)?;
    let degree = heading_count(wm, next);
    (degree > 0 && degree.is_multiple_of(2))
        .then(|| wm.step(next, back + degree / 2))
        .flatten()
}

/// Every way a wonder's shipped footprint can lie with `anchor` as its first
/// tile, in the order they are tried. The shape, not a greedy growth walk,
/// decides all remaining tiles.
pub(super) fn wonder_footprints(
    wm: &WorldMap,
    placement: &FeaturePlacement,
    anchor: Pos,
    target: usize,
) -> Vec<Vec<Pos>> {
    let shape = if target == placement.tiles.max(1) {
        placement.shape
    } else {
        // A map of Earth may shrink a landmark before moving it away from its
        // real address. A smaller remnant keeps the compact stock silhouette.
        match target {
            0 | 1 => WonderShape::Single,
            2 => WonderShape::Adjacent,
            3 => WonderShape::Triangle,
            _ => WonderShape::Diamond,
        }
    };
    let degree = heading_count(wm, anchor);
    let mut footprints = Vec::new();
    let mut push = |candidate: Vec<Pos>| {
        if candidate.len() == target
            && candidate
                .iter()
                .all(|position| wm.tiles.contains_key(position))
            && candidate.iter().copied().collect::<BTreeSet<_>>().len() == target
            && !footprints.contains(&candidate)
        {
            footprints.push(candidate);
        }
    };

    if shape == WonderShape::Single {
        push(vec![anchor]);
        return footprints;
    }
    for heading in headings(wm, shape, anchor) {
        let Some(first) = wm.step(anchor, heading) else {
            continue;
        };
        match shape {
            WonderShape::Single => unreachable!(),
            WonderShape::Adjacent
            | WonderShape::EastWest
            | WonderShape::Shore
            | WonderShape::Causeway => push(vec![anchor, first]),
            WonderShape::Triangle | WonderShape::PointingUp | WonderShape::CoastalTriangle => {
                let Some(second) = wm.step(anchor, heading + 1) else {
                    continue;
                };
                if wm.direction_to(first, second).is_some() {
                    push(vec![anchor, first, second]);
                }
            }
            WonderShape::Diamond => {
                let Some(second) = wm.step(anchor, heading + 1) else {
                    continue;
                };
                if wm.direction_to(first, second).is_none() {
                    continue;
                }
                for corner in wm.neighbors(first) {
                    if corner != anchor && wm.direction_to(second, corner).is_some() {
                        push(vec![anchor, first, second, corner]);
                    }
                }
            }
            WonderShape::Straight => {
                if let Some(second) = straight_wonder_step(wm, anchor, first) {
                    push(vec![anchor, first, second]);
                }
            }
            WonderShape::Roraima => {
                let Some(second) = straight_wonder_step(wm, anchor, first) else {
                    continue;
                };
                let Some(side) = wm.step(anchor, (heading + degree - 1) % degree.max(1)) else {
                    continue;
                };
                if wm.direction_to(first, side).is_some() {
                    push(vec![anchor, first, second, side]);
                }
            }
        }
    }
    footprints
}

/// The hexes a wonder would cover from this anchor, or `None` where it does
/// not fit whole (`CanHaveFeature`, `CustomGetMultiTileFeaturePlotList`).
/// `stands` answers for one hex.
fn legal_footprint(
    wm: &WorldMap,
    placement: &FeaturePlacement,
    anchor: Pos,
    stands: impl Fn(Pos) -> bool,
) -> Option<Vec<Pos>> {
    if !stands(anchor) {
        return None;
    }
    let sea = |position: Pos| wm.get(position).is_some_and(is_sea);
    let mut footprints =
        wonder_footprints(wm, placement, anchor, placement.tiles.max(1)).into_iter();
    match placement.shape {
        // The first pair of neighbours the wonder can stand on decides, even
        // when it has no water in front of it and another pair would.
        WonderShape::CoastalTriangle => footprints
            .find(|footprint| footprint.iter().all(|position| stands(*position)))
            .filter(|footprint| coastal_triangle_is_valid(wm, footprint)),
        // The second hex is whatever sea the headland touches.
        WonderShape::Causeway => footprints.find(|footprint| sea(footprint[1])),
        // The first two hexes of sea side by side, looking from the west round
        // by the south to the east, name the second hex. The script asks the
        // south-western one only whether it is water, so a lake will do there.
        WonderShape::Shore if wm.sphere().is_none() => {
            let at = |heading: usize| wm.step(anchor, heading);
            let along = if at(WEST).is_some_and(sea)
                && at(SOUTH_WEST).is_some_and(|p| wm.get(p).is_some_and(is_water))
            {
                SOUTH_EAST
            } else if at(SOUTH_WEST).is_some_and(sea) && at(SOUTH_EAST).is_some_and(sea) {
                EAST
            } else if at(SOUTH_EAST).is_some_and(sea) && at(EAST).is_some_and(sea) {
                NORTH_EAST
            } else {
                return None;
            };
            at(along)
                .filter(|second| stands(*second))
                .map(|second| vec![anchor, second])
        }
        _ => footprints.find(|footprint| footprint.iter().all(|position| stands(*position))),
    }
}

/// Firaxis's `PLACEMENT_PIOPIOTAHI` layout: a land triangle backed by land
/// with a three-hex water frontage. Lysefjord reuses the same placement.
pub(super) fn coastal_triangle_is_valid(wm: &WorldMap, footprint: &[Pos]) -> bool {
    let &[anchor, first, second] = footprint else {
        return false;
    };
    // All six hexes around the anchor are land, none of them off the map.
    if wm.neighbors(anchor).len() < 6
        || wm
            .neighbors(anchor)
            .into_iter()
            .any(|position| wm.get(position).is_none_or(is_water))
    {
        return false;
    }
    let (Some(first_front), Some(second_front)) = (
        straight_wonder_step(wm, anchor, first),
        straight_wonder_step(wm, anchor, second),
    ) else {
        return false;
    };
    let Some(middle_front) = wm
        .neighbors(first)
        .into_iter()
        .find(|position| *position != anchor && wm.direction_to(second, *position).is_some())
    else {
        return false;
    };
    [first_front, middle_front, second_front]
        .into_iter()
        .all(|position| wm.get(position).is_some_and(is_water))
}
