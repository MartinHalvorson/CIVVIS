//! Rivers: tracing them down the land, and the edges they run along.
//!
//! River edges (`canonical_river_edge`, `connected_river_edges`), the value
//! each plot offers a river, walking one (`trace_river`), whether an edge
//! reaches an outlet, `generate_rivers`, and removing rivers that run along
//! a water boundary.
//!
//! The walk and its four passes are `RiversLakes.lua`'s `DoRiver` and
//! `AddRivers`. A flat stock world runs them exactly
//! ([`rivers_by_the_script`]). The script names a river's direction by compass
//! point, which a globe does not have, so on any other world a direction is
//! counted in turns ([`generate_rivers`]): every step of a river on a hex grid
//! turns a sixth of a turn left or right, and the count of them is the
//! heading.

use super::*;

pub(super) fn canonical_river_edge(a: Pos, b: Pos) -> RiverEdge {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

/// The other shared edges touching either endpoint of a hex edge. For two
/// adjacent hexes A/B, each endpoint also touches one common neighbor C; the
/// four possible continuations are A/C and B/C at those two vertices.
///
/// Generation itself walks corners rather than edges (see [`river_steps`]);
/// this is how the assertions read a finished river network back.
#[cfg(test)]
pub(super) fn connected_river_edges(wm: &WorldMap, edge: RiverEdge) -> Vec<RiverEdge> {
    let (a, b) = edge;
    let b_neighbors: BTreeSet<Pos> = wm.neighbors(b).into_iter().collect();
    let mut connected = BTreeSet::new();
    for common in wm
        .neighbors(a)
        .into_iter()
        .filter(|p| *p != b && wm.tiles.contains_key(p) && b_neighbors.contains(p))
    {
        connected.insert(canonical_river_edge(a, common));
        connected.insert(canonical_river_edge(b, common));
    }
    connected.remove(&edge);
    connected.into_iter().collect()
}

/// Civ VI's `GetRiverValueAtPlot`, less its roll: a tile's own elevation
/// weighted twenty to one against its six surroundings, deserts drawing the
/// flow toward them and the map edge pushing it away. A river runs to the
/// lowest value it can see. The script adds a random 0 to 9 every time it
/// looks a plot up, and so does [`trace_river`].
///
/// The script also sends a river toward a cliff or a Natural Wonder. Neither
/// is on the map yet when a stock script lays its rivers, so neither is read.
pub(super) fn river_values(wm: &WorldMap) -> Vec<i32> {
    let mut values = vec![0; wm.tiles.len()];
    for (index, pos) in wm.tiles.keys().copied().enumerate() {
        let mut sum = plot_elevation(wm, pos) * 20;
        for direction in wm.around(pos) {
            match wm.tiles.get(&direction) {
                None => sum += 40,
                Some(tile) => {
                    sum += plot_elevation(wm, direction);
                    if tile.terrain == "desert" && !tile.hills {
                        sum += 4;
                    }
                }
            }
        }
        values[index] = sum;
    }
    values
}

/// One step of a river: the two tiles whose shared edge it runs along, named
/// by the bank they are on, the tile at the far end of that edge, and the
/// heading, in sixths of a turn to the right of the river's first step.
#[derive(Clone, Copy)]
struct RiverStep {
    left: Pos,
    right: Pos,
    revealed: Pos,
    heading: i32,
}

impl RiverStep {
    fn edge(self) -> RiverEdge {
        canonical_river_edge(self.left, self.right)
    }

    /// The corner the step arrives at.
    fn corner(self) -> RiverCorner {
        canonical_corner(self.left, self.right, self.revealed)
    }
}

/// Every way a river can leave `corner`. A river that is just starting may
/// take any of the three edges that meet there. One already under way came
/// in along one of them and may turn left or right, a sixth of a turn either
/// way: left keeps its left bank and runs round it, right its right bank.
fn river_steps(wm: &WorldMap, corner: RiverCorner, last: Option<RiverStep>) -> Vec<RiverStep> {
    let ways = match last {
        None => {
            let (a, b, c) = corner;
            vec![(a, b, c, 0), (b, c, a, 0), (a, c, b, 0)]
        }
        Some(last) => vec![
            (last.left, last.revealed, last.right, last.heading - 1),
            (last.revealed, last.right, last.left, last.heading + 1),
        ],
    };
    let mut steps = Vec::new();
    for (left, right, behind, heading) in ways {
        for revealed in shared_neighbors(wm, left, right) {
            if revealed != behind {
                steps.push(RiverStep {
                    left,
                    right,
                    revealed,
                    heading,
                });
            }
        }
    }
    steps
}

/// Walk one river down from its headwater, Civ VI's `DoRiver`.
///
/// The first step runs to whichever of the three tiles round the headwater
/// lies lowest, and sets the river's direction. Each step after it turns left
/// or right toward the lower of the two tiles ahead, with two rules that keep
/// a course: a step back along the river's first direction costs a twelfth
/// less, and a step straight against it is never taken. So a river may swing
/// a third of a turn either side of the way it set out and no further, which
/// is what carries it across a plain the terrain gives it no slope on.
///
/// The walk ends where the script's does: at water, at a river already laid,
/// or at the edge of the map. Every segment walked is kept.
pub(super) fn trace_river(
    wm: &WorldMap,
    start: RiverCorner,
    values: &[i32],
    on_a_river: &BTreeSet<RiverCorner>,
    is_water: &impl Fn(Pos) -> bool,
    rng: &mut Rng,
) -> Vec<RiverEdge> {
    let mut course: Vec<RiverEdge> = Vec::new();
    let mut walked: BTreeSet<RiverCorner> = BTreeSet::from([start]);
    let mut corner = start;
    let mut last: Option<RiverStep> = None;
    loop {
        let mut best: Option<(i32, RiverStep)> = None;
        for step in river_steps(wm, corner, last) {
            let heading = step.heading.rem_euclid(6);
            if heading == 3 {
                continue;
            }
            let Some(index) = wm.tiles.index_of(step.revealed) else {
                continue;
            };
            let value = values[index] + rng.below(10) as i32;
            // `value * 11 / 12` on the script's real numbers, in twelfths.
            let cost = if last.is_some() && heading == 0 {
                value * 11
            } else {
                value * 12
            };
            if best.is_none_or(|(lowest, _)| cost < lowest) {
                best = Some((cost, step));
            }
        }
        let Some((_, step)) = best else {
            return course;
        };
        course.push(step.edge());
        corner = step.corner();
        if is_water(step.revealed) || on_a_river.contains(&corner) || !walked.insert(corner) {
            return course;
        }
        last = Some(step);
    }
}

#[cfg(test)]
pub(super) fn river_edge_has_outlet(
    wm: &WorldMap,
    edge: RiverEdge,
    is_water: &impl Fn(Pos) -> bool,
) -> bool {
    !is_water(edge.0)
        && !is_water(edge.1)
        && connected_river_edges(wm, edge)
            .into_iter()
            .any(|next| is_water(next.0) != is_water(next.1))
}

/// Civ VI's `AddRivers`. `land` is every land tile in the order the script
/// walks its plots, south to north. Returns each river's course from its
/// source down. A tributary is a river of its own that ends where it joins.
pub(super) fn generate_rivers(
    wm: &mut WorldMap,
    land: &[Pos],
    rng: &mut Rng,
) -> Vec<Vec<RiverEdge>> {
    let water_tiles: Vec<Pos> = wm
        .tiles
        .iter()
        .filter(|(_, tile)| matches!(tile.terrain.as_str(), "ocean" | "coast"))
        .map(|(pos, _)| *pos)
        .collect();
    if water_tiles.is_empty() || land.is_empty() {
        return Vec::new();
    }

    let is_water = |pos: Pos| {
        wm.tiles
            .get(&pos)
            .is_some_and(|tile| matches!(tile.terrain.as_str(), "ocean" | "coast"))
    };
    // One breadth-first wave answers the distance to the nearest water for
    // every tile. Asking each land tile about every water tile was equivalent
    // on a flat map but catastrophic on a globe, where it materialized or
    // searched thousands of unrelated long-distance rows.
    let mut water_distance = vec![i32::MAX; wm.tiles.len()];
    let mut water_frontier: VecDeque<Pos> = water_tiles.iter().copied().collect();
    for position in &water_tiles {
        water_distance[wm.tiles.index_of(*position).unwrap()] = 0;
    }
    while let Some(position) = water_frontier.pop_front() {
        let position_index = wm.tiles.index_of(position).unwrap();
        let next_distance = water_distance[position_index] + 1;
        for neighbor in wm.neighbors(position) {
            let neighbor_index = wm.tiles.index_of(neighbor).unwrap();
            if water_distance[neighbor_index] == i32::MAX {
                water_distance[neighbor_index] = next_distance;
                water_frontier.push_back(neighbor);
            }
        }
    }
    let distance_to_sea = |pos: Pos| {
        wm.tiles
            .index_of(pos)
            .map(|index| water_distance[index])
            .unwrap_or(0)
    };

    // The last two passes ration river edges by area, so an island does not
    // inherit a mainland's allowance. An area ends at water and at what no
    // unit can cross, and a Mountain range is one of its own.
    let is_mountain = |pos: &Pos| wm.tiles[pos].terrain == "mountain";
    let (high, low): (BTreeSet<Pos>, BTreeSet<Pos>) = land.iter().partition(|pos| is_mountain(pos));
    let mut landmasses = connected_components(wm, &low);
    landmasses.extend(connected_components(wm, &high));
    let mut landmass_of = vec![usize::MAX; wm.tiles.len()];
    for (index, landmass) in landmasses.iter().enumerate() {
        for pos in landmass {
            landmass_of[wm.tiles.index_of(*pos).unwrap()] = index;
        }
    }
    let mut edges = vec![0usize; landmasses.len()];

    let values = river_values(wm);
    let mut courses: Vec<Vec<RiverEdge>> = Vec::new();
    let mut on_a_river: BTreeSet<RiverCorner> = BTreeSet::new();
    let mut fresh_water = vec![false; wm.tiles.len()];

    // The script's four passes, in order. The first seeds every highland and
    // the second a thin scatter of the interior, both held apart only by the
    // spacing rules. The last two go back over any landmass still short of
    // its allowance, highlands first, with the spacing halved.
    for pass in 0..4 {
        let (source_range, sea_range) = if pass < 2 {
            (RIVER_SOURCE_RANGE, RIVER_SEA_WATER_RANGE)
        } else {
            (RIVER_SOURCE_RANGE / 2, RIVER_SEA_WATER_RANGE / 2)
        };
        for &source in land {
            let tile = &wm.tiles[&source];
            let highland = tile.terrain == "mountain" || tile.hills;
            let landmass = landmass_of[wm.tiles.index_of(source).unwrap()];
            // `GetRiverEdgeCount() < GetPlotCount() / plotsPerRiverEdge + 1`.
            let short = edges[landmass] * RIVER_PLOTS_PER_EDGE
                < landmasses[landmass].len() + RIVER_PLOTS_PER_EDGE;
            let qualifies = match pass {
                0 => highland,
                1 => distance_to_sea(source) > 1 && rng.below(8) == 0,
                2 => highland && short,
                _ => short,
            };
            // A headwater rises clear of the rivers already laid, which is
            // what spaces them out, and away from the sea it will run to.
            if !qualifies
                || wm
                    .disk(source, source_range)
                    .into_iter()
                    .any(|near| fresh_water[wm.tiles.index_of(near).unwrap()])
                || distance_to_sea(source) <= sea_range
            {
                continue;
            }
            let Some(start) = inland_corner(wm, source, &is_water, rng) else {
                continue;
            };
            // A river may be joined, but it may not be branched off of.
            if on_a_river.contains(&start) {
                continue;
            }
            let course = trace_river(wm, start, &values, &on_a_river, &is_water, rng);
            edges[landmass] += course.len();
            for edge in &course {
                // A Mountain is not fresh water, whatever runs past it.
                for bank in [edge.0, edge.1] {
                    fresh_water[wm.tiles.index_of(bank).unwrap()] |= !is_mountain(&bank);
                }
                on_a_river.extend(corners_of_edge(wm, *edge));
            }
            courses.push(course);
        }
    }

    for (a, b) in courses.iter().flatten() {
        wm.set_river_edge(*a, *b, true);
    }
    courses
}

/// The rivers of a flat stock world, laid by its own script: up from the sea
/// on Inland Sea and Highlands ([`shipped::sea_rivers`]), which keep clear of
/// the `table_mountains` of their own table, and down from the hills on every
/// other ([`shipped::downhill_rivers`]). Each course is returned from its
/// source down, as [`generate_rivers`] returns them.
///
/// Both can mark a side with water on one bank. That is no river here, so
/// those sides are left off.
pub(super) fn rivers_by_the_script(
    wm: &mut WorldMap,
    table_mountains: Option<&BTreeSet<Pos>>,
    riverlands: bool,
    rng: &mut Rng,
) -> Vec<Vec<RiverEdge>> {
    let grid = shipped::Grid {
        w: wm.width,
        h: wm.height,
        wrap_x: wm.wraps_east_west(),
    };
    let positions: Vec<Pos> = (0..grid.h)
        .flat_map(|row| (0..grid.w).map(move |col| hex::offset_to_axial(col, row)))
        .collect();
    let elevation: Vec<i32> = positions
        .iter()
        .map(|pos| plot_elevation(wm, *pos))
        .collect();
    let water: Vec<bool> = elevation.iter().map(|height| *height == 1).collect();
    let from_source: Vec<Vec<(i32, i32)>> =
        if let Some(table_mountains) = table_mountains.filter(|_| !riverlands) {
            let ground = shipped::sea_rivers::Ground {
                water: water.clone(),
                table_mountain: positions
                    .iter()
                    .map(|pos| table_mountains.contains(pos))
                    .collect(),
                elevation,
            };
            let size = resources::size_rank(wm) as i32;
            shipped::sea_rivers::rivers_from_the_sea(grid, &ground, size, rng)
                .into_iter()
                .map(|course| course.into_iter().rev().collect())
                .collect()
        } else {
            let flat_desert = |pos: &Pos| {
                let tile = &wm.tiles[pos];
                tile.terrain == "desert" && !tile.hills
            };
            let ground = shipped::downhill_rivers::Ground {
                desert: positions.iter().map(flat_desert).collect(),
                elevation,
            };
            if riverlands {
                shipped::downhill_rivers::riverlands(grid, &ground, rng)
            } else {
                shipped::downhill_rivers::rivers_from_the_hills(grid, &ground, rng)
            }
        };
    let mut courses = Vec::new();
    for course in from_source {
        let edges: Vec<RiverEdge> = course
            .into_iter()
            .filter_map(|(plot, side)| {
                let across = grid.across(plot, side)?;
                (!water[plot as usize] && !water[across as usize]).then(|| {
                    canonical_river_edge(positions[plot as usize], positions[across as usize])
                })
            })
            .collect();
        for (a, b) in &edges {
            wm.set_river_edge(*a, *b, true);
        }
        courses.push(edges);
    }
    courses
}

/// Keep every river mouth off the shoreline edge and on its inland reach.
///
/// Tracing downstream already ends a river at the corner where it meets the
/// water rather than along it, so this now removes nothing on a freshly
/// generated map. It stays as the backstop for the passes that run *after*
/// rivers: `add_lakes` refuses a plot that carries or touches a river, but a
/// river with the sea for a bank is wrong however it came about, and this is
/// the one place that has to be true no matter what floods later.
pub(super) fn remove_water_boundary_rivers(wm: &mut WorldMap) {
    let water = |position: Pos| {
        matches!(
            wm.tiles[&position].terrain.as_str(),
            "ocean" | "coast" | "lake"
        )
    };
    let shoreline: Vec<RiverEdge> = wm
        .tiles
        .keys()
        .copied()
        .flat_map(|position| {
            wm.neighbors(position)
                .into_iter()
                .filter(move |neighbor| position < *neighbor)
                .map(move |neighbor| (position, neighbor))
        })
        .filter(|edge| wm.has_river_edge(edge.0, edge.1))
        .filter(|edge| water(edge.0) || water(edge.1))
        .collect();
    for (a, b) in shoreline {
        wm.set_river_edge(a, b, false);
    }
}
