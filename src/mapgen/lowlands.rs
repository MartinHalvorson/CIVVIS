//! Coastal lowlands, marked the way `CoastalLowlands.lua` marks them
//! (Gathering Storm).
//!
//! Flat coastal land is scored by how readily the sea would take it: marsh
//! first, then ground with a river, with marsh or floodplains beside it and
//! with more sea round it, and last the ground that backs onto hills. The
//! best-scoring `CLIMATE_CHANGE_PERCENT_COASTAL_LOWLANDS` of it is lowland,
//! and that list is cut in three: the first third floods at one metre, the
//! next at two and the rest at three.
//!
//! `Primordial.lua` carries its own copy of the three functions, which counts
//! a lake's shore as coast, leans toward it, and marks half as much again.

use super::rows::Rows;
use crate::rules::Rules;
use crate::shared_sort::SharedSort;
use crate::world::{Tile, WorldMap};
use crate::Pos;

/// `GlobalParameters.CLIMATE_CHANGE_PERCENT_COASTAL_LOWLANDS`
/// (`Expansion2_GlobalParameters.xml`).
const LOWLAND_PERCENT: usize = 45;

fn is_sea(tile: &Tile) -> bool {
    matches!(tile.terrain.as_str(), "coast" | "ocean")
}

fn is_floodplains(tile: &Tile) -> bool {
    matches!(
        tile.feature.as_deref(),
        Some("floodplains" | "grassland_floodplains" | "plains_floodplains")
    )
}

fn is_natural_wonder(rules: &Rules, tile: &Tile) -> bool {
    tile.feature
        .as_ref()
        .and_then(|feature| rules.features.get(feature))
        .is_some_and(|feature| feature.natural_wonder)
}

/// `ScoreCoastalLowlandTiles`, for one tile. Zero is a tile left out.
fn score(wm: &WorldMap, rules: &Rules, pos: Pos) -> i32 {
    let tile = &wm.tiles[&pos];
    let neighbors: Vec<&Tile> = wm
        .neighbors(pos)
        .into_iter()
        .filter_map(|neighbor| wm.tiles.get(&neighbor))
        .collect();
    // `IsValidCoastalLowland`: flat land on the sea that is no wonder.
    let land = !rules.is_water(tile) && tile.terrain != "mountain";
    if !land
        || tile.hills
        || is_natural_wonder(rules, tile)
        || !neighbors.iter().any(|neighbor| is_sea(neighbor))
    {
        return 0;
    }
    let beside_volcano = neighbors
        .iter()
        .any(|neighbor| neighbor.feature.as_deref() == Some("volcano"));
    let beside_lake = neighbors.iter().any(|neighbor| neighbor.terrain == "lake");
    if beside_volcano || beside_lake || is_floodplains(tile) {
        return 0;
    }
    if tile.feature.as_deref() == Some("marsh") {
        return 1000;
    }
    let mut score = 500;
    if tile.has_river() {
        score += 200;
    }
    for neighbor in neighbors {
        if neighbor.feature.as_deref() == Some("marsh") || is_floodplains(neighbor) {
            score += 50;
        }
        if neighbor.hills || neighbor.terrain == "mountain" {
            score -= 50;
        }
        if rules.is_water(neighbor) {
            // A wonder in the water (the Dead Sea) rules the shore out.
            if is_natural_wonder(rules, neighbor) {
                return 0;
            }
            score += 50;
        }
    }
    score
}

/// `ScoreCoastalLowlandTiles` as `Primordial.lua` has it.
fn primordial_score(wm: &WorldMap, rules: &Rules, pos: Pos) -> i32 {
    let tile = &wm.tiles[&pos];
    let neighbors: Vec<&Tile> = wm
        .neighbors(pos)
        .into_iter()
        .filter_map(|neighbor| wm.tiles.get(&neighbor))
        .collect();
    let beside_lake = neighbors.iter().any(|neighbor| neighbor.terrain == "lake");
    let land = !rules.is_water(tile) && tile.terrain != "mountain";
    if !land
        || tile.hills
        || is_natural_wonder(rules, tile)
        || !(beside_lake || neighbors.iter().any(|neighbor| is_sea(neighbor)))
    {
        return 0;
    }
    let ruled_out = |neighbor: &&Tile| {
        neighbor.feature.as_deref() == Some("volcano") || is_natural_wonder(rules, neighbor)
    };
    if neighbors.iter().any(ruled_out) || is_floodplains(tile) {
        return 0;
    }
    // The marsh is put back to the base score, a lake's shore or not.
    let mut score = if beside_lake && tile.feature.as_deref() != Some("marsh") {
        750
    } else {
        500
    };
    if tile.has_river() {
        score += 200;
    }
    for neighbor in neighbors {
        if neighbor.feature.as_deref() == Some("marsh") || is_floodplains(neighbor) {
            score += 50;
        }
        if neighbor.terrain == "mountain" {
            score -= 50;
        } else if neighbor.hills {
            score -= 25;
        }
        if rules.is_water(neighbor) {
            score += 50;
        }
    }
    score
}

/// `MarkCoastalLowlands`, or `Primordial.lua`'s own.
pub(super) fn mark_coastal_lowlands(
    wm: &mut WorldMap,
    rules: &Rules,
    rows: Rows,
    primordial: bool,
) {
    let percent = if primordial {
        // `math.ceil(numDesiredCoastalLowlandsPercentage * 1.5)`
        (LOWLAND_PERCENT * 3).div_ceil(2)
    } else {
        LOWLAND_PERCENT
    };
    let score = |pos| {
        if primordial {
            primordial_score(wm, rules, pos)
        } else {
            score(wm, rules, pos)
        }
    };
    let mut scored: Vec<(i32, Pos)> = rows
        .south_to_north(wm)
        .into_iter()
        .map(|pos| (score(pos), pos))
        .filter(|(score, _)| *score > 0)
        .collect();
    let marked = scored.len() * percent / 100;
    scored.sort_by_key_shared(|(score, _)| std::cmp::Reverse(*score));
    for (index, (_, pos)) in scored.into_iter().take(marked).enumerate() {
        // `tileIdx` counts from one and is held against a fraction.
        let rank = 3 * (index + 1);
        wm.tiles.get_mut(&pos).unwrap().coastal_lowland = if rank <= marked {
            1
        } else if rank <= 2 * marked {
            2
        } else {
            3
        };
    }
}
