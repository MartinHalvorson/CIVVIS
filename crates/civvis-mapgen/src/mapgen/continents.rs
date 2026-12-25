//! Dividing the land into continents, as `TerrainBuilder.StampContinents` does.
//!
//! The function is compiled, and was read in the game's library
//! (docs/FIDELITY.md, "How land becomes continents"). It works on areas, land
//! joined without crossing water or a mountain. The large areas share the
//! continents out by size, and are split among their own. Whatever is left
//! joins the nearest continent.

use super::*;
use crate::world::Topology;

/// The label of every tile that has one, by tile index.
type Labels = Vec<Option<usize>>;

/// Labels every tile of `land` with one of about `wanted` continents.
pub(super) fn assign_continents(wm: &mut WorldMap, land: &BTreeSet<Pos>, wanted: usize) {
    if land.is_empty() || wanted == 0 {
        return;
    }
    let mountain = crate::name!("mountain");
    let lake = crate::name!("lake");
    let dry: Vec<bool> = wm.tiles.keys().map(|at| land.contains(at)).collect();
    let mut open: Vec<bool> = dry.clone();
    for (open, tile) in open.iter_mut().zip(wm.tiles.values()) {
        *open &= tile.terrain != mountain;
    }
    let mut areas = areas(wm, &open);
    if areas.is_empty() {
        areas.push((0..dry.len()).filter(|slot| dry[*slot]).collect());
    }

    let sizes: Vec<usize> = areas.iter().map(Vec::len).collect();
    let shares = shares(&sizes, land.len(), wanted);
    let mut labels: Labels = vec![None; dry.len()];
    let mut stamped = 0;
    for (area, share) in areas.iter().zip(&shares) {
        for (slot, part) in split(wm, area, *share, &dry) {
            labels[slot] = Some(stamped + part);
        }
        stamped = labels.iter().flatten().max().map_or(0, |last| last + 1);
    }

    // An island is one continent's as a whole: whichever is nearest to its
    // middle. A tile's place on a globe is no point of a plane, so an island
    // there has no middle and goes tile by tile with what is left.
    if matches!(wm.topology, Topology::Cylinder | Topology::Rectangle) {
        let nearest = spread(wm, labels.clone());
        for island in &areas[shares.len()..] {
            let label = middle(wm, island).and_then(|slot| nearest[slot]);
            for slot in island {
                labels[*slot] = label;
            }
        }
    }

    // Mountains and lakes.
    let nearest = spread(wm, labels);
    for (slot, tile) in wm.tiles.values_mut().enumerate() {
        tile.continent = (dry[slot] || tile.terrain == lake)
            .then_some(nearest[slot])
            .flatten();
    }
}

/// How many continents each of the largest areas gets, for areas of these
/// sizes, the largest first. An area needs more than a third of an even share
/// of the land to get any. The rest are dealt one at a time to the area with
/// the most tiles for each it has.
fn shares(sizes: &[usize], land: usize, wanted: usize) -> Vec<usize> {
    let mut least = land / wanted / 3;
    if sizes.iter().all(|size| *size < least) {
        least = sizes.get(wanted - 1).copied().unwrap_or(0);
    }
    let large = sizes.iter().filter(|size| **size > least).count();
    let mut shares = vec![1; large.clamp(1, wanted)];
    for _ in shares.len()..wanted {
        let mut most = 0;
        for area in 1..shares.len() {
            if sizes[area] * shares[most] > sizes[most] * shares[area] {
                most = area;
            }
        }
        shares[most] += 1;
    }
    shares
}

/// The areas of the map, the largest first, each in tile order.
fn areas(wm: &WorldMap, open: &[bool]) -> Vec<Vec<usize>> {
    let mut met = vec![false; open.len()];
    let mut areas = Vec::new();
    for start in 0..open.len() {
        if !open[start] || met[start] {
            continue;
        }
        met[start] = true;
        let mut area = vec![start];
        let mut next = 0;
        while next < area.len() {
            for near in wm.neighbor_indices(area[next]).as_slice() {
                let near = *near as usize;
                if open[near] && !met[near] {
                    met[near] = true;
                    area.push(near);
                }
            }
            next += 1;
        }
        area.sort_unstable();
        areas.push(area);
    }
    areas.sort_by_key_shared(|area| std::cmp::Reverse(area.len()));
    areas
}

/// An area divided into `share` parts, as each tile with the number of its
/// part. The first part grows from the tile farthest from the edge of the
/// area, each other from the one farthest from the edge and from every part
/// before it. They grow at the same pace.
fn split(wm: &WorldMap, area: &[usize], share: usize, dry: &[bool]) -> Vec<(usize, usize)> {
    if share < 2 {
        return area.iter().map(|slot| (*slot, 0)).collect();
    }
    let mut inside = vec![false; dry.len()];
    for slot in area {
        inside[*slot] = true;
    }
    // Land that the area all but surrounds counts as part of it: a mountain.
    let around = |slot: usize| {
        let near = wm.neighbor_indices(slot);
        let near = near.as_slice().iter();
        near.filter(|near| area.binary_search(&(**near as usize)).is_ok())
            .count()
    };
    for slot in 0..dry.len() {
        if dry[slot] && !inside[slot] && around(slot) > 4 {
            inside[slot] = true;
        }
    }
    let area: Vec<usize> = (0..inside.len()).filter(|slot| inside[*slot]).collect();
    let on_the_edge = |slot: &usize| {
        let near = wm.neighbor_indices(*slot);
        near.as_slice().iter().any(|near| !inside[*near as usize])
    };
    let edge: Vec<usize> = area.iter().copied().filter(on_the_edge).collect();

    let mut middles: Vec<usize> = Vec::new();
    while middles.len() < share {
        let mut met: Vec<bool> = inside.iter().map(|inside| !inside).collect();
        let mut reached: Vec<usize> = edge.iter().chain(&middles).copied().collect();
        for slot in &reached {
            met[*slot] = true;
        }
        let mut next = 0;
        while next < reached.len() {
            for near in wm.neighbor_indices(reached[next]).as_slice() {
                let near = *near as usize;
                if !met[near] {
                    met[near] = true;
                    reached.push(near);
                }
            }
            next += 1;
        }
        // An area without an edge is the whole world.
        let farthest = reached.last().copied().unwrap_or(area[0]);
        if middles.contains(&farthest) {
            break;
        }
        middles.push(farthest);
    }

    let mut parts: Vec<(usize, usize)> = middles.iter().copied().zip(0..).collect();
    let mut left = inside;
    for (slot, _) in &parts {
        left[*slot] = false;
    }
    let mut next = 0;
    while next < parts.len() {
        let (slot, part) = parts[next];
        for near in wm.neighbor_indices(slot).as_slice() {
            let near = *near as usize;
            if std::mem::take(&mut left[near]) {
                parts.push((near, part));
            }
        }
        next += 1;
    }
    parts
}

/// The tile at the middle of an island: the mean of its tiles' coordinates.
fn middle(wm: &WorldMap, island: &[usize]) -> Option<usize> {
    let tiles = wm.tiles.values().as_slice();
    let sum = island.iter().fold((0, 0), |(q, r), slot| {
        let (tile_q, tile_r) = tiles[*slot].pos;
        (q + tile_q, r + tile_r)
    });
    let count = i32::try_from(island.len()).ok()?;
    wm.tiles.index_of((sum.0 / count, sum.1 / count))
}

/// Every label spread over the unlabelled tiles, land or water, one tile a
/// step.
fn spread(wm: &WorldMap, mut labels: Labels) -> Labels {
    let mut reached: Vec<usize> = (0..labels.len())
        .filter(|slot| labels[*slot].is_some())
        .collect();
    reached.sort_by_key_shared(|slot| labels[*slot]);
    let mut next = 0;
    while next < reached.len() {
        let label = labels[reached[next]];
        for near in wm.neighbor_indices(reached[next]).as_slice() {
            let near = *near as usize;
            if labels[near].is_none() {
                labels[near] = label;
                reached.push(near);
            }
        }
        next += 1;
    }
    labels
}

#[cfg(test)]
#[path = "continents_tests.rs"]
mod tests;
