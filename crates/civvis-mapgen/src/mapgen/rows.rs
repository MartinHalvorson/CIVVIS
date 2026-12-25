//! Where a map script's rows lie on a world.
//!
//! The shipped map scripts work on a grid: they walk it plot by plot from the
//! south-west corner, they band it by row (rainforest near the equator, reefs
//! in warm water, sea ice from the first and last rows inward), and they
//! measure latitude as a row's distance from the middle one. [`Rows`] answers
//! those questions for whatever shape the world is, so one pass can follow
//! the shipped rule on all of them.
//!
//! A flat map is the grid itself. A globe a stock script drew reads the rows
//! of the chart it was drawn on ([`Chart`]), so the passes that follow band
//! it by the same rows its climates were painted on. Any other globe has no
//! chart and is banded by its real latitude.

use super::stock::Chart;
use crate::world::WorldMap;
use crate::{hex, Pos};

#[derive(Clone, Copy)]
pub(super) struct Rows {
    chart: Option<Chart>,
    /// The column and row of the pole of a world tipped on its side.
    pole: Option<(i32, i32)>,
}

impl Rows {
    pub fn of(chart: Option<Chart>) -> Rows {
        Rows { chart, pole: None }
    }

    /// The rows of a flat world `Tilted_Axis.lua` drew. Its pole is a plot in
    /// the middle of the map, and what grows on it is banded by the distance
    /// from there. What the shared scripts read off a row they still do.
    pub fn round_a_pole(wm: &WorldMap) -> Rows {
        Rows {
            chart: None,
            pole: Some(super::shipped::tilted_pole(wm.width, wm.height)),
        }
    }

    /// Whether the world's pole is in the middle of the map.
    pub fn has_a_pole_inside(self) -> bool {
        self.pole.is_some()
    }

    /// How many plots a tile stands from the pole in the middle of the map,
    /// on a world that has one there.
    pub fn plots_to_pole(self, pos: Pos) -> Option<i32> {
        self.pole
            .map(|(column, row)| hex::distance(pos, hex::offset_to_axial(column, row)))
    }

    /// The number of rows from the world's southern edge to its northern.
    pub fn count(self, wm: &WorldMap) -> i32 {
        self.chart.map_or(wm.height, |chart| chart.rows())
    }

    /// Whether the world has columns and rows: a flat one, or a globe drawn on
    /// a chart.
    pub fn is_a_grid(self, wm: &WorldMap) -> bool {
        self.chart.is_some() || wm.sphere().is_none()
    }

    /// The column and row a tile stands in, as a script counts them.
    pub fn plot(self, wm: &WorldMap, pos: Pos) -> (i32, i32) {
        match (self.chart, wm.sphere()) {
            (Some(chart), Some(sphere)) => chart.plot(sphere, pos),
            (None, Some(sphere)) => {
                let rows = wm.height;
                let north = sphere.latitude(pos) / std::f64::consts::FRAC_PI_2;
                let row = ((north + 1.0) / 2.0 * f64::from(rows)) as i32;
                (hex::axial_to_offset(pos.0, pos.1).0, row.clamp(0, rows - 1))
            }
            _ => hex::axial_to_offset(pos.0, pos.1),
        }
    }

    /// The row a tile stands in.
    pub fn row(self, wm: &WorldMap, pos: Pos) -> i32 {
        self.plot(wm, pos).1
    }

    /// Whether a tile stands in the world's first or last row. On a globe
    /// those are its two polar caps.
    pub fn on_edge(self, wm: &WorldMap, pos: Pos) -> bool {
        let row = self.row(wm, pos);
        row == 0 || row == self.count(wm) - 1
    }

    /// A tile's latitude as the scripts measure it, `|H/2 - y| / (H/2)`: zero
    /// on the equator and one on the world's last row.
    pub fn latitude(self, wm: &WorldMap, pos: Pos) -> f64 {
        match (self.chart, wm.sphere()) {
            (Some(chart), Some(sphere)) => chart.northing(sphere, pos).abs().min(1.0),
            (None, Some(_)) => wm.polar_fraction(pos),
            _ => {
                let half = f64::from(wm.height) / 2.0;
                (half - f64::from(self.row(wm, pos))).abs() / half
            }
        }
    }

    /// Every tile in plot-index order, the order of a script's
    /// `for y ... for x`: along each row from the west, southern row first.
    pub fn south_to_north(self, wm: &WorldMap) -> Vec<Pos> {
        if wm.sphere().is_none() && wm.tiles.is_complete_dense() {
            let (w, h) = (wm.width, wm.height);
            let mut out = Vec::with_capacity((w.max(0) * h.max(0)) as usize);
            for row in 0..h {
                for col in 0..w {
                    out.push(hex::offset_to_axial(col, row));
                }
            }
            return out;
        }
        self.ordered(wm, |(column, row)| (row, column))
    }

    /// Every tile in the order of a script's `for x ... for y`: up each
    /// column from the south, western column first.
    pub fn west_to_east(self, wm: &WorldMap) -> Vec<Pos> {
        if wm.sphere().is_none() && wm.tiles.is_complete_dense() {
            let (w, h) = (wm.width, wm.height);
            let mut out = Vec::with_capacity((w.max(0) * h.max(0)) as usize);
            for col in 0..w {
                for row in 0..h {
                    out.push(hex::offset_to_axial(col, row));
                }
            }
            return out;
        }
        self.ordered(wm, |plot| plot)
    }

    fn ordered(self, wm: &WorldMap, key: impl Fn((i32, i32)) -> (i32, i32)) -> Vec<Pos> {
        let mut tiles: Vec<((i32, i32), Pos)> = wm
            .tiles
            .keys()
            .map(|pos| (key(self.plot(wm, *pos)), *pos))
            .collect();
        tiles.sort();
        tiles.into_iter().map(|(_, pos)| pos).collect()
    }
}
