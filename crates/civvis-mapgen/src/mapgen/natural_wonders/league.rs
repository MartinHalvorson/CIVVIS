//! Additional constraints from Better Balanced Maps' natural wonders.
//!
//! The resolved Feature_NotAdjacentTerrains table can reject a flat tile
//! while permitting a hill of the same biome. The common site mask only
//! knows the biome. Apply the exact test after the cheaper shared checks.

use super::*;

#[cfg(test)]
mod tests;

fn matches_type(terrain: &str, tile: &Tile, under: Option<&Name>) -> bool {
    if let Some(biome) = terrain.strip_suffix("_mountain") {
        tile.terrain == "mountain" && under.is_none_or(|base| base.as_str() == biome)
    } else if let Some(biome) = terrain.strip_suffix("_hills") {
        tile.hills && tile.terrain.as_str() == biome
    } else {
        !tile.hills && tile.terrain.as_str() == terrain
    }
}

pub(super) fn fits(
    wm: &WorldMap,
    wonder: &Wonder,
    position: Pos,
    site: &WonderSite,
    mountains: &BTreeMap<Pos, Name>,
) -> bool {
    let p = &wonder.spec.placement;
    if p.requires_coast && site.terrains & wonder_terrain_bit("coast") == 0 {
        return false;
    }
    if p.requires_river && !wm.tiles[&position].has_river() {
        return false;
    }
    if !p.not_adjacent_types.is_empty()
        && wm.neighbors(position).into_iter().any(|at| {
            let other = &wm.tiles[&at];
            let under = if other.terrain == "mountain" {
                mountains.get(&at)
            } else {
                None
            };
            p.not_adjacent_types
                .iter()
                .any(|kind| matches_type(kind.as_str(), other, under))
        })
    {
        return false;
    }
    // BBM 1.40.1 BBS_NaturalWonderGenerator.lua:340–375. Firaxis WOfRiver
    // describes the river on the tile's east side. The NW and NE neighbors
    // therefore supply the two northern river edges of the waterfall.
    match wonder.name {
        "gibraltar" => [SOUTH_WEST, SOUTH_EAST].into_iter().all(|dir| {
            wm.step(position, dir)
                .and_then(|at| wm.get(at))
                .is_some_and(is_sea)
        }),
        "mosi_oa_tunya" => {
            let river = |dir| {
                wm.step(position, dir)
                    .is_some_and(|at| wm.has_river_edge(position, at))
            };
            !wm.tiles[&position].hills
                && river(NORTH_WEST)
                && river(NORTH_EAST)
                && !river(EAST)
                && !river(WEST)
        }
        _ => true,
    }
}
