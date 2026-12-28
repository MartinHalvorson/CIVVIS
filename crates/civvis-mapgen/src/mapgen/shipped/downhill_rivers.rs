//! Rivers run down from the hills: `AddRivers` and `DoRiver` of
//! `RiversLakes.lua`, with the compiled `GetInlandCorner`, `FindWater` and
//! areas they ask, read in the installed game's library.
//!
//! Every flat stock world but Inland Sea and Highlands ([`super::sea_rivers`])
//! lays its rivers this way. A river starts at the south-east corner of a plot
//! and is laid a side of a plot at a time, named by the way it flows. Several
//! things are kept that read like slips, because they shape the map:
//!
//! - The plot whose height decides a turn is not always the one ahead: a river
//!   weighs north and north-west by the same plot, and thinks of south as the
//!   plot to its south-west.
//! - The corner a river starts from is that of the source plot or of its
//!   north-east, north-west or west neighbour, drawn at random.
//! - A river's length counts towards one area alone, the area of the plot each
//!   side belongs to, and a Mountain range is an area of its own.
//! - A plot is fresh water to the next source if a river runs past it, but a
//!   Mountain never is.

use super::{
    areas, roll, Grid, EAST, NORTHEAST, NORTHWEST, NUM_DIRECTIONS, OCEAN_MIN_WATER_SIZE, SOUTHEAST,
    SOUTHWEST, WEST,
};
use crate::rng::Rng;

/// `FlowDirectionTypes`, clockwise. A turn to the right is one more.
const FLOW_NORTH: i32 = 0;
const FLOW_NORTHEAST: i32 = 1;
const FLOW_SOUTHEAST: i32 = 2;
const FLOW_SOUTH: i32 = 3;
const FLOW_SOUTHWEST: i32 = 4;
const FLOW_NORTHWEST: i32 = 5;

/// The order Lua's `pairs` walks a table keyed by the six directions in, which
/// is the order the dice are thrown and equal values are settled.
const TABLE_ORDER: [i32; 6] = [
    FLOW_NORTH,
    FLOW_SOUTHEAST,
    FLOW_SOUTH,
    FLOW_NORTHEAST,
    FLOW_SOUTHWEST,
    FLOW_NORTHWEST,
];

/// `GlobalParameters.RIVER_SOURCE_RANGE_DEFAULT`: how far a source keeps from
/// fresh water in the first two passes. The last two halve it.
const SOURCE_RANGE: i32 = 4;

/// `seaWaterRangeDefault`, how far it keeps from any water. Halved it is 1.5,
/// which the engine takes as 1.
const SEA_WATER_RANGE: i32 = 3;

/// `GlobalParameters.RIVER_PLOTS_PER_EDGE`.
const PLOTS_PER_RIVER_EDGE: i32 = 12;

/// The ground the rivers are laid on, by plot index.
pub struct Ground {
    /// `GetPlotElevation`: Mountain 4, Hills 3, other land 2, water 1.
    pub elevation: Vec<i32>,
    /// Flat Desert. Its Hills are another terrain, and draw no river.
    pub desert: Vec<bool>,
}

impl Ground {
    fn water(&self, plot: i32) -> bool {
        self.elevation[plot as usize] == 1
    }

    fn mountain(&self, plot: i32) -> bool {
        self.elevation[plot as usize] == 4
    }
}

/// One side of a plot a river runs along: the plot, and [`EAST`],
/// [`SOUTHEAST`] or [`SOUTHWEST`].
pub type RiverSide = (i32, i32);

struct DownhillRivers<'a> {
    grid: Grid,
    ground: &'a Ground,
    /// Three bits a plot, one for each side it answers for.
    sides: Vec<u8>,
    /// `_rivers`: the last river laid from each plot.
    river_of: Vec<Option<usize>>,
    /// The area each plot is in, and each area's plots and river sides.
    area_of: Vec<usize>,
    area_plots: Vec<i32>,
    area_edges: Vec<i32>,
}

/// `AddRivers`. Each river is given from its source down. A side the script
/// lays with the sea on its far bank is given like any other.
pub fn rivers_from_the_hills(grid: Grid, ground: &Ground, rng: &mut Rng) -> Vec<Vec<RiverSide>> {
    trace(grid, ground, false, rng)
}

/// The Riverlands variant uses two density passes with no unconditional
/// mountain sources. Both use the same whole-hex spacing.
pub(in crate::mapgen) fn riverlands(
    grid: Grid,
    ground: &Ground,
    rng: &mut Rng,
) -> Vec<Vec<RiverSide>> {
    trace(grid, ground, true, rng)
}

fn trace(grid: Grid, ground: &Ground, riverlands: bool, rng: &mut Rng) -> Vec<Vec<RiverSide>> {
    let plots = grid.plots() as usize;
    let (area_of, area_plots) = areas(grid, &|plot| (ground.water(plot), ground.mountain(plot)));
    let mut rivers = DownhillRivers {
        grid,
        ground,
        sides: vec![0; plots],
        river_of: vec![None; plots],
        area_edges: vec![0; area_plots.len()],
        area_of,
        area_plots,
    };
    let mut courses = Vec::new();
    let passes = if riverlands { 2 } else { 4 };
    for pass in 0..passes {
        let halve = if pass < 2 { 1 } else { 2 };
        let (source_range, sea_range) = if riverlands {
            (2, 0)
        } else {
            (SOURCE_RANGE / halve, SEA_WATER_RANGE / halve)
        };
        for plot in 0..grid.plots() {
            if ground.water(plot)
                || !rivers.may_rise(plot, pass, riverlands, rng)
                || rivers.water_near(plot, source_range, true)
                || rivers.water_near(plot, sea_range, false)
            {
                continue;
            }
            if let Some(corner) = rivers.inland_corner(plot, rng) {
                courses.extend(rivers.lay(corner, courses.len(), rng));
            }
        }
    }
    courses
}

impl DownhillRivers<'_> {
    fn adjacent(&self, plot: i32, direction: i32) -> Option<i32> {
        self.grid.across(plot, direction)
    }

    fn has_side(&self, plot: i32, side: i32) -> bool {
        self.sides[plot as usize] & (1 << (side - EAST)) != 0
    }

    /// `Plot:IsRiver`: a river on any of a plot's six sides.
    fn on_a_river(&self, plot: i32) -> bool {
        [EAST, SOUTHEAST, SOUTHWEST].into_iter().any(|side| {
            let across = (side + 3) % NUM_DIRECTIONS;
            self.has_side(plot, side)
                || self
                    .adjacent(plot, across)
                    .is_some_and(|other| self.has_side(other, side))
        })
    }

    /// `passConditions`.
    fn may_rise(&self, plot: i32, pass: i32, riverlands: bool, rng: &mut Rng) -> bool {
        let high = self.ground.elevation[plot as usize] >= 3;
        let area = self.area_of[plot as usize];
        if riverlands {
            return (pass == 1 || self.ground.elevation[plot as usize] == 3)
                && self.area_edges[area] <= self.area_plots[area];
        }
        // `GetRiverEdgeCount() < GetPlotCount() / plotsPerRiverEdge + 1`.
        let short = self.area_edges[area] * PLOTS_PER_RIVER_EDGE
            < self.area_plots[area] + PLOTS_PER_RIVER_EDGE;
        match pass {
            0 => high,
            1 => !self.coastal_land(plot) && roll(rng, 8) == 0,
            2 => high && short,
            _ => short,
        }
    }

    /// `Plot:IsCoastalLand`.
    fn coastal_land(&self, plot: i32) -> bool {
        (0..NUM_DIRECTIONS)
            .filter_map(|direction| self.adjacent(plot, direction))
            .any(|beside| {
                self.ground.water(beside)
                    && self.area_plots[self.area_of[beside as usize]] >= OCEAN_MIN_WATER_SIZE
            })
    }

    /// `Map.FindWater`: any water within `range` plots, or fresh water alone.
    fn water_near(&self, plot: i32, range: i32, fresh: bool) -> bool {
        let (w, h) = (self.grid.w, self.grid.h);
        let (x, y) = (plot % w, plot / w);
        let columns = if self.grid.wrap_x {
            (x - range)..=(x + range).min(x - range + w - 1)
        } else {
            (x - range).max(0)..=(x + range).min(w - 1)
        };
        ((y - range).max(0)..=(y + range).min(h - 1)).any(|row| {
            columns.clone().any(|column| {
                let near = (column.rem_euclid(w), row);
                let there = near.1 * w + near.0;
                let answers = if fresh {
                    !self.ground.water(there) && self.fresh_water(there)
                } else {
                    self.ground.water(there)
                };
                answers && self.grid.distance((x, y), near) <= range
            })
        })
    }

    /// `Plot:IsFreshWater` for a plot of land, before there is an Oasis or a
    /// Natural Wonder: on a river, or beside a body too small to be a sea.
    fn fresh_water(&self, plot: i32) -> bool {
        !self.ground.mountain(plot)
            && (self.on_a_river(plot)
                || (0..NUM_DIRECTIONS)
                    .filter_map(|direction| self.adjacent(plot, direction))
                    .any(|beside| {
                        self.ground.water(beside)
                            && self.area_plots[self.area_of[beside as usize]] < OCEAN_MIN_WATER_SIZE
                    }))
    }

    /// `TerrainBuilder.GetInlandCorner`: the plot whose south-east corner a
    /// river is to rise from. Shuffles the source and three of its neighbours
    /// and takes the first whose corner has no water at it.
    fn inland_corner(&self, plot: i32, rng: &mut Rng) -> Option<i32> {
        let candidates = [
            Some(plot),
            self.adjacent(plot, NORTHEAST),
            self.adjacent(plot, NORTHWEST),
            self.adjacent(plot, WEST),
        ];
        let dry = |plot: Option<i32>| plot.is_none_or(|plot| !self.ground.water(plot));
        super::super::resources::shuffled(rng, &candidates)
            .into_iter()
            .flatten()
            .find(|corner| {
                dry(Some(*corner))
                    && dry(self.adjacent(*corner, EAST))
                    && dry(self.adjacent(*corner, SOUTHEAST))
            })
    }

    /// `GetRiverValueAtPlot`. No cliff or Natural Wonder is on the map yet.
    fn value(&self, plot: i32, rng: &mut Rng) -> i32 {
        let mut sum = self.ground.elevation[plot as usize] * 20;
        for direction in 0..NUM_DIRECTIONS {
            sum += match self.adjacent(plot, direction) {
                Some(beside) => {
                    let draw = if self.ground.desert[beside as usize] {
                        4
                    } else {
                        0
                    };
                    self.ground.elevation[beside as usize] + draw
                }
                None => 40,
            };
        }
        sum + roll(rng, 10)
    }

    /// `DoRiver`, one turn of the loop for each call it makes of itself.
    /// `None` if another river already has the plot it would start from.
    fn lay(&mut self, corner: i32, id: usize, rng: &mut Rng) -> Option<Vec<RiverSide>> {
        if self.river_of[corner as usize].is_some_and(|river| river != id) {
            return None;
        }
        let mut course = Vec::new();
        let mut plot = corner;
        let mut flow: Option<i32> = None;
        let mut first: Option<i32> = None;
        loop {
            let Some(next) = self.best_turn(plot, flow, first, rng) else {
                // "Patch river to north edge of map".
                if first == Some(FLOW_NORTHEAST) {
                    self.set_side(plot, SOUTHEAST, &mut course);
                    self.set_side(plot, EAST, &mut course);
                }
                return Some(course);
            };
            first = first.or(Some(next));
            flow = Some(next);
            match self.lay_side(plot, next, id, &mut course) {
                Some(ahead) => plot = ahead,
                None => return Some(course),
            }
        }
    }

    /// The lowest of the ways a river may go on from `plot`.
    fn best_turn(
        &self,
        plot: i32,
        flow: Option<i32>,
        first: Option<i32>,
        rng: &mut Rng,
    ) -> Option<i32> {
        let mut best: Option<(i32, i32)> = None;
        for turn in TABLE_ORDER {
            let against = first == Some((turn + 3) % 6);
            let reached = flow.is_none_or(|flow| matches!((turn - flow).rem_euclid(6), 1 | 5));
            if against || !reached {
                continue;
            }
            let looked_at = match turn {
                FLOW_NORTH | FLOW_NORTHWEST => NORTHWEST,
                FLOW_NORTHEAST => NORTHEAST,
                FLOW_SOUTHEAST => EAST,
                FLOW_SOUTH => SOUTHWEST,
                _ => WEST,
            };
            let Some(looked_at) = self.adjacent(plot, looked_at) else {
                continue;
            };
            // `value * 11 / 12` on the script's real numbers, in twelfths.
            let share = if first == Some(turn) { 11 } else { 12 };
            let value = self.value(looked_at, rng) * share;
            if best.is_none_or(|(lowest, _)| value < lowest) {
                best = Some((value, turn));
            }
        }
        best.map(|(_, turn)| turn)
    }

    fn set_side(&mut self, plot: i32, side: i32, course: &mut Vec<RiverSide>) {
        let bit = 1 << (side - EAST);
        if self.sides[plot as usize] & bit == 0 {
            self.sides[plot as usize] |= bit;
            self.area_edges[self.area_of[plot as usize]] += 1;
        }
        course.push((plot, side));
    }

    /// Lay the side a river flows along from `from`, and give the plot the
    /// next is reckoned from. `None` where the river ends: at water, at
    /// another river, or at the map's edge.
    fn lay_side(
        &mut self,
        from: i32,
        flow: i32,
        id: usize,
        course: &mut Vec<RiverSide>,
    ) -> Option<i32> {
        let (plot, side) = match flow {
            FLOW_NORTH => (from, EAST),
            FLOW_NORTHEAST | FLOW_SOUTHWEST => (from, SOUTHEAST),
            FLOW_SOUTHEAST => (self.adjacent(from, EAST)?, SOUTHWEST),
            FLOW_SOUTH => (self.adjacent(from, SOUTHWEST)?, EAST),
            _ => (from, SOUTHWEST),
        };
        self.river_of[plot as usize] = Some(id);
        self.set_side(plot, side, course);
        let ahead = match flow {
            FLOW_NORTH => {
                let ahead = self.adjacent(plot, NORTHEAST)?;
                let joined = self.has_side(ahead, SOUTHWEST) || self.has_side(ahead, SOUTHEAST);
                (!self.ground.water(ahead) && !joined).then_some(ahead)?
            }
            FLOW_NORTHEAST => {
                let east = self.adjacent(plot, EAST)?;
                let joined = self.has_side(plot, EAST) || self.has_side(east, SOUTHWEST);
                (!self.ground.water(east) && !joined).then_some(plot)?
            }
            FLOW_SOUTHEAST => {
                let below = self.adjacent(plot, SOUTHEAST)?;
                if self.ground.water(below) || self.has_side(plot, SOUTHEAST) {
                    return None;
                }
                let beside = self.adjacent(plot, SOUTHWEST)?;
                (!self.has_side(beside, EAST)).then_some(plot)?
            }
            FLOW_SOUTH => {
                let below = self.adjacent(plot, SOUTHEAST)?;
                if self.ground.water(below) || self.has_side(plot, SOUTHEAST) {
                    return None;
                }
                let beside = self.adjacent(plot, EAST)?;
                (!self.has_side(beside, SOUTHWEST)).then_some(plot)?
            }
            FLOW_SOUTHWEST => {
                let below = self.adjacent(plot, SOUTHWEST)?;
                let joined = self.has_side(below, EAST) || self.has_side(plot, SOUTHWEST);
                (!self.ground.water(below) && !joined).then_some(plot)?
            }
            _ => {
                let ahead = self.adjacent(plot, WEST)?;
                let joined = self.has_side(ahead, SOUTHEAST) || self.has_side(ahead, EAST);
                (!self.ground.water(ahead) && !joined).then_some(ahead)?
            }
        };
        (!self.ground.water(ahead)).then_some(ahead)
    }
}
