//! Rivers walked inland from the sea: `AddRivers`, `TryStartRiver`,
//! `DoRiverReverse` and `GetRiverValueAtPlot` as `InlandSea.lua` and
//! `Highlands_XP2.lua` carry them.
//!
//! Every other stock script starts a river in the hills and follows it down
//! (`RiversLakes.lua`, [`super::super::rivers`]). These two start it where it
//! meets the water. A coastal plot with water on one side and land on the next
//! three may carry a mouth, and which way a mouth may face goes by the quarter
//! of the map it is in: rivers run south in the west and north in the east,
//! west in the south and east in the north. From there the river is laid
//! upstream, a side of a plot at a time, for `8 + 3 * map size` sides, and on
//! to the first Mountain past that or half as long again.
//!
//! Three things are kept that read like slips, because they shape the map:
//!
//! - The plot whose height decides a turn is the one the downstream walk looks
//!   at. Going upstream it is not the plot ahead.
//! - The first river of a world is number zero, which is also how a plot with
//!   no river is marked, so no later river keeps clear of it.
//! - `IsAdjacentMountain` reads the script's own table, which the volcanoes
//!   and ranges `AddTerrainFromContinents` raised are not in.
//!
//! One branch is left out because no river reaches it: the "north edge of map
//! river repair" wants a river running north-west along the map's last row,
//! and the side before a north-west one always leaves that row.

use super::{
    areas, roll, Grid, EAST, NORTHEAST, NORTHWEST, NUM_DIRECTIONS, OCEAN_MIN_WATER_SIZE, SOUTHEAST,
    SOUTHWEST, WEST,
};
use crate::rng::Rng;

/// `FlowDirectionTypes`, clockwise. A turn to the right is one more. A river
/// running into the sea by one of these leaves the plot it started from on
/// the side `DirectionTypes` gives the same number.
const FLOW_NORTH: i32 = 0;
const FLOW_NORTHEAST: i32 = 1;
const FLOW_SOUTHEAST: i32 = 2;
const FLOW_SOUTH: i32 = 3;
const FLOW_SOUTHWEST: i32 = 4;
const FLOW_NORTHWEST: i32 = 5;

/// The order Lua's `pairs` walks a table keyed by the six directions in, which
/// is the order their plots are looked at and the dice thrown.
const TABLE_ORDER: [i32; 6] = [
    FLOW_NORTH,
    FLOW_SOUTHEAST,
    FLOW_SOUTH,
    FLOW_NORTHEAST,
    FLOW_SOUTHWEST,
    FLOW_NORTHWEST,
];

/// `iNotAllowedAsCloseAs`.
const MOUTHS_APART: i32 = 4;

/// What `GetRiverValueAtPlot` gives a plot no river should turn toward.
const KEEP_OUT: i32 = 1000;

/// The ground the rivers are laid on, by plot index.
pub struct Ground {
    pub water: Vec<bool>,
    /// `GetPlotElevation`: Mountain 4, Hills 3, other land 2, water 1.
    pub elevation: Vec<i32>,
    /// The Mountains of the script's own table.
    pub table_mountain: Vec<bool>,
}

/// One side of a plot a river runs along: the plot, and [`EAST`],
/// [`SOUTHEAST`] or [`SOUTHWEST`].
pub type RiverSide = (i32, i32);

struct SeaRivers<'a> {
    grid: Grid,
    ground: &'a Ground,
    /// The water a plot beside is coastal for.
    sea: Vec<bool>,
    /// `8 + (Map.GetMapSize() * 3)`.
    min_length: i32,
    /// Three bits a plot, one for each side it answers for.
    sides: Vec<u8>,
    /// `g_riverPlots`.
    river_plots: Vec<i32>,
    /// `g_riverStartPlots`.
    mouths: Vec<i32>,
}

/// `AddRivers`. `map_size` is the engine's, Duel 0 to Huge 5. Each river is
/// given from its mouth up. Where one ran into water the script still marks
/// the side it stopped at, so the last side of a river can have water for a
/// bank.
pub fn rivers_from_the_sea(
    grid: Grid,
    ground: &Ground,
    map_size: i32,
    rng: &mut Rng,
) -> Vec<Vec<RiverSide>> {
    let plots = grid.plots() as usize;
    let (area_of, sizes) = areas(grid, &|plot| {
        let plot = plot as usize;
        (ground.water[plot], ground.elevation[plot] == 4)
    });
    let sea = |plot: usize| ground.water[plot] && sizes[area_of[plot]] >= OCEAN_MIN_WATER_SIZE;
    let mut rivers = SeaRivers {
        grid,
        ground,
        sea: (0..plots).map(sea).collect(),
        min_length: 8 + map_size * 3,
        sides: vec![0; plots],
        river_plots: vec![0; plots],
        mouths: Vec::new(),
    };
    let mut courses = Vec::new();
    for plot in 0..grid.plots() {
        if let Some(into_sea) = rivers.mouth_at(plot) {
            if rivers.may_start(plot, into_sea) {
                let id = courses.len() as i32;
                courses.push(rivers.lay(plot, into_sea, id, rng));
            }
        }
    }
    courses
}

impl SeaRivers<'_> {
    fn adjacent(&self, plot: i32, direction: i32) -> Option<i32> {
        self.grid.across(plot, direction)
    }

    fn water(&self, plot: i32) -> bool {
        self.ground.water[plot as usize]
    }

    /// `Plot:IsCoastalLand`.
    fn coastal_land(&self, plot: i32) -> bool {
        !self.water(plot)
            && (0..NUM_DIRECTIONS)
                .filter_map(|direction| self.adjacent(plot, direction))
                .any(|adjacent| self.sea[adjacent as usize])
    }

    fn has_side(&self, plot: i32, side: i32) -> bool {
        self.sides[plot as usize] & (1 << (side - EAST)) != 0
    }

    fn set_side(&mut self, plot: i32, side: i32, course: &mut Vec<RiverSide>) {
        self.sides[plot as usize] |= 1 << (side - EAST);
        course.push((plot, side));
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

    /// Which way a river would run into the sea from `plot`, if it can carry a
    /// mouth: water on one side and land on the next three clockwise, clear of
    /// the map's edge and of any river.
    fn mouth_at(&self, plot: i32) -> Option<i32> {
        if !self.coastal_land(plot) {
            return None;
        }
        let mut around = [0; NUM_DIRECTIONS as usize];
        for (direction, adjacent) in around.iter_mut().enumerate() {
            *adjacent = self.adjacent(plot, direction as i32)?;
        }
        if around.iter().any(|adjacent| self.on_a_river(*adjacent)) {
            return None;
        }
        let water = |direction: i32| self.water(around[(direction % NUM_DIRECTIONS) as usize]);
        [EAST, SOUTHEAST, SOUTHWEST, WEST, NORTHWEST, NORTHEAST]
            .into_iter()
            .find(|side| water(*side) && !(1..=3).any(|turn| water(side + turn)))
    }

    /// The tests at the head of `TryStartRiver`.
    fn may_start(&self, plot: i32, into_sea: i32) -> bool {
        let (x, y) = (plot % self.grid.w, plot / self.grid.w);
        let against_the_half = if x * 2 < self.grid.w {
            [FLOW_NORTHEAST, FLOW_NORTH, FLOW_NORTHWEST]
        } else {
            [FLOW_SOUTHEAST, FLOW_SOUTH, FLOW_SOUTHWEST]
        };
        let against_the_other = if y * 2 < self.grid.h {
            [FLOW_NORTHEAST, FLOW_SOUTHEAST]
        } else {
            [FLOW_NORTHWEST, FLOW_SOUTHWEST]
        };
        !against_the_half.contains(&into_sea)
            && !against_the_other.contains(&into_sea)
            && self.mouths.iter().all(|mouth| {
                let other = (mouth % self.grid.w, mouth / self.grid.w);
                self.grid.distance((x, y), other) > MOUTHS_APART
            })
            && !self.beside_a_mountain(plot)
            && !self.beside_another_river(plot, -1)
    }

    /// `IsAdjacentMountain`.
    fn beside_a_mountain(&self, plot: i32) -> bool {
        (0..NUM_DIRECTIONS)
            .filter_map(|direction| self.adjacent(plot, direction))
            .any(|adjacent| self.ground.table_mountain[adjacent as usize])
    }

    /// `IsAdjacentRiver`.
    fn beside_another_river(&self, plot: i32, id: i32) -> bool {
        (0..NUM_DIRECTIONS)
            .filter_map(|direction| self.adjacent(plot, direction))
            .map(|adjacent| self.river_plots[adjacent as usize])
            .any(|river| river > 0 && river != id)
    }

    /// `GetRiverValueAtPlot`. No cliff or Natural Wonder is on the map yet.
    fn value(&self, plot: i32, rng: &mut Rng) -> i32 {
        if self.coastal_land(plot) {
            return KEEP_OUT;
        }
        let mut sum = self.ground.elevation[plot as usize] * 20;
        for direction in 0..NUM_DIRECTIONS {
            match self.adjacent(plot, direction) {
                Some(adjacent) => sum += self.ground.elevation[adjacent as usize],
                // Set, not added, and the plots after it add on.
                None => sum = KEEP_OUT,
            }
        }
        sum + roll(rng, 10)
    }

    /// The rest of `TryStartRiver`: the side that meets the sea, and a throw
    /// for which way the river turns behind it.
    fn lay(&mut self, mouth: i32, into_sea: i32, id: i32, rng: &mut Rng) -> Vec<RiverSide> {
        self.mouths.push(mouth);
        let second_turn = roll(rng, 2) == 1;
        // Every neighbour is there: `mouth_at` asked.
        let beside = |direction| self.adjacent(mouth, direction).unwrap_or(mouth);
        // The side at the sea, the plot the next is reckoned from, and the
        // two ways the river may have come.
        let (side, from, turns) = match into_sea {
            FLOW_NORTHEAST => ((mouth, SOUTHEAST), mouth, [FLOW_NORTH, FLOW_SOUTHEAST]),
            FLOW_SOUTHEAST => (
                (mouth, SOUTHWEST),
                beside(WEST),
                [FLOW_SOUTH, FLOW_NORTHEAST],
            ),
            FLOW_SOUTH => (
                (beside(WEST), EAST),
                beside(NORTHWEST),
                [FLOW_SOUTHWEST, FLOW_SOUTHEAST],
            ),
            FLOW_SOUTHWEST => (
                (beside(NORTHWEST), SOUTHEAST),
                beside(NORTHWEST),
                [FLOW_SOUTH, FLOW_NORTHWEST],
            ),
            FLOW_NORTHWEST => (
                (beside(NORTHEAST), SOUTHWEST),
                beside(NORTHEAST),
                [FLOW_SOUTHWEST, FLOW_NORTH],
            ),
            _ => ((mouth, EAST), mouth, [FLOW_NORTHWEST, FLOW_NORTHEAST]),
        };
        let mut course = Vec::new();
        self.set_side(side.0, side.1, &mut course);
        self.walk_inland(
            from,
            turns[usize::from(second_turn)],
            into_sea,
            id,
            &mut course,
            rng,
        );
        course
    }

    /// `DoRiverReverse`, one turn of the loop for each call it makes of
    /// itself.
    fn walk_inland(
        &mut self,
        mut from: i32,
        mut flow: i32,
        into_sea: i32,
        id: i32,
        course: &mut Vec<RiverSide>,
        rng: &mut Rng,
    ) {
        let mut length = 1;
        while let Some(plot) = self.lay_side(from, flow, course) {
            // Beside another river, beside a Mountain once it is long enough,
            // or half as long again.
            if self.beside_another_river(plot, id)
                || (length > self.min_length && self.beside_a_mountain(plot))
                || length * 2 > self.min_length * 3
            {
                return;
            }
            self.river_plots[plot as usize] = id;
            let mut best: Option<(i32, i32)> = None;
            for turn in TABLE_ORDER {
                let against = (turn + 3) % 6 == into_sea;
                if against || !matches!((turn - flow).rem_euclid(6), 1 | 5) {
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
                // A quarter of the value for the way it runs into the sea.
                let share = if turn == into_sea { 1 } else { 4 };
                let value = self.value(looked_at, rng) * share;
                if best.is_none_or(|(lowest, _)| value < lowest) {
                    best = Some((value, turn));
                }
            }
            let Some((_, turn)) = best else {
                return;
            };
            (from, flow) = (plot, turn);
            length += 1;
        }
    }

    /// Lay the side a river running `flow` came down to reach `from`, and give
    /// the plot the next is reckoned from. `None` where the river ends: at
    /// water, on a side a river already runs along, or at the map's edge.
    fn lay_side(&mut self, from: i32, flow: i32, course: &mut Vec<RiverSide>) -> Option<i32> {
        let (plot, side) = match flow {
            FLOW_NORTH => (self.adjacent(from, SOUTHWEST)?, EAST),
            FLOW_NORTHEAST | FLOW_SOUTHWEST => (from, SOUTHEAST),
            FLOW_SOUTHEAST => (from, SOUTHWEST),
            FLOW_SOUTH => (from, EAST),
            _ => (self.adjacent(from, EAST)?, SOUTHWEST),
        };
        let across = self.adjacent(plot, side);
        let blocked = self.has_side(plot, side)
            || self.water(plot)
            || across.is_none_or(|across| self.water(across));
        if !blocked || self.water(plot) {
            self.set_side(plot, side, course);
        }
        if blocked {
            return None;
        }
        match flow {
            FLOW_SOUTHEAST => self.adjacent(plot, WEST),
            FLOW_SOUTH => self.adjacent(plot, NORTHEAST),
            _ => Some(plot),
        }
    }
}
