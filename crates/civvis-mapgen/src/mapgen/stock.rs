//! Laying a stock script's world onto the map.
//!
//! [`super::shipped`] draws a world the way Civilization VI's own script
//! does, on the plot grid that script works on. This module is the step
//! `ApplyBaseTerrain` is to the game: it hands every plot's land, relief and
//! climate to the tile that stands there.
//!
//! On a flat map the tile is the plot. The grids are the same grid, row for
//! row and column for column (both set odd rows half a hex east), so the
//! world the script drew is the world the game plays, shallow water and all.
//!
//! A globe has no such grid, so the script draws on a chart of the globe and
//! each tile reads the plot it lies under ([`Chart`]). The chart is
//! Mercator's, because that is what a map the game makes already is: a
//! cylinder on which a plot is the same shape wherever it lies, with the cold
//! bands drawn large and the poles left off the page. Read back through the
//! same projection, a continent keeps the outline its script gave it, the
//! tundra lies where a globe's tundra lies, and the sea the scripts keep
//! along their top and bottom rows runs on into the two polar seas.
//!
//! Two things are then settled on the globe itself rather than read off the
//! chart. The twelve pentagons stay sea, as they do on every generated globe,
//! so every land tile keeps six neighbours. And shallow water is worked out
//! on the globe's own adjacency, by the script's own rule, because a coast
//! has to be beside the land a ship actually reaches.

use std::collections::{BTreeMap, BTreeSet};

use super::shipped::{
    self, Climate, Grid, PangaeaLayout, StockScript, PLOT_HILLS, PLOT_MOUNTAIN, PLOT_OCEAN,
};
use crate::name::Name;
use crate::rng::Rng;
use crate::setup::{MapPoles, MapScript, WorldAge};
use crate::sphere::{trig, Sphere};
use crate::world::WorldMap;
use crate::{hex, Pos};

/// The stock script behind a world type, where the type is one the game
/// ships. CIVVIS's own types have no script to follow and answer `None`.
pub(super) fn stock_script(script: MapScript) -> Option<StockScript> {
    match script {
        MapScript::Continents => Some(StockScript::Continents),
        MapScript::Pangaea => Some(StockScript::Pangaea),
        MapScript::SmallContinents => Some(StockScript::SmallContinents),
        MapScript::Islands => Some(StockScript::IslandPlates),
        MapScript::InlandSea => Some(StockScript::InlandSea),
        MapScript::Lakes => Some(StockScript::Lakes),
        MapScript::SevenSeas => Some(StockScript::SevenSeas),
        MapScript::ContinentsIslands => Some(StockScript::ContinentsIslands),
        MapScript::Primordial => Some(StockScript::Primordial),
        MapScript::TiltedAxis => Some(StockScript::TiltedAxis),
        MapScript::Highlands => Some(StockScript::Highlands),
        _ => None,
    }
}

/// Whether a flat world drawn by this script has four edges instead of
/// wrapping east to west. `InlandSea.lua` asks for exactly that map
/// (`WrapX = false`): its sea is ringed by land, and a ring that wrapped
/// would be a band. So does `Tilted_Axis.lua`, whose climates are rings.
pub(super) fn stock_world_is_bounded(script: StockScript) -> bool {
    !shipped::wraps_east_west(script)
}

/// What a stock world leaves for the passes after it.
pub(super) struct StockGround {
    /// Every tile that is not water.
    pub land: BTreeSet<Pos>,
    /// The climate under each Mountain, for a pass that lowers one.
    pub mountain_terrain: BTreeMap<Pos, Name>,
    /// The plots the script's own table calls Hills, which is what its cliff
    /// pass reads however the ground is changed in between.
    pub hills: BTreeSet<Pos>,
    /// Whether shallow water is already painted. It is on a flat map, where
    /// the script's own coast is the coast.
    pub coast_painted: bool,
    /// The chart a globe's world was drawn on.
    pub chart: Option<Chart>,
}

/// The chart a globe's script draws on.
///
/// Mercator's projection of the globe, cut to the shape of the maps the game
/// makes. It has as many columns as the globe has tiles round its equator, so
/// a plot on the equator is one tile, and five rows for every eight columns,
/// which is the shape of every size from Duel to Huge. That many rows reach
/// from about 69 degrees south to 69 degrees north. Past them lie the two
/// polar caps, which no chart of this kind can show and no map of the game's
/// has. Where the script's world lies in an ocean the caps are that ocean
/// ([`lies_in_an_ocean`]); where it is land to its edges, a tile there reads
/// the chart's last row.
///
/// The projection is conformal, so nothing the script draws is squeezed: a
/// plot covers less ground the nearer it lies to a pole, by the same amount
/// in both directions.
#[derive(Clone, Copy)]
pub(super) struct Chart {
    grid: Grid,
    /// Mercator's northing at the chart's northern edge, on a unit globe.
    reach: f64,
}

/// A row of hexes is this much of a column's width high.
const ROW_SPACING: f64 = 0.866_025_403_784_438_6;

impl Chart {
    fn of(wm: &WorldMap, script: StockScript) -> Chart {
        use std::f64::consts::PI;
        let tiles = wm.tiles.len().max(1) as f64;
        // A tile's width across its flats, in radians, on a unit sphere.
        let width = (8.0 * PI / (3.0f64.sqrt() * tiles)).sqrt();
        let columns = ((2.0 * PI / width).round() as i32).max(8);
        let rows = (columns * 5 / 8).max(6);
        Chart {
            grid: Grid {
                w: columns,
                h: rows,
                wrap_x: shipped::wraps_east_west(script),
            },
            reach: f64::from(rows) / 2.0 * (2.0 * PI / f64::from(columns)) * ROW_SPACING,
        }
    }

    /// The number of rows from the chart's southern edge to its northern.
    pub fn rows(&self) -> i32 {
        self.grid.h
    }

    /// How far north of the equator a tile lies as the chart counts it: one
    /// at the chart's northern edge, minus one at its southern edge, and
    /// beyond either in a polar cap.
    pub fn northing(&self, sphere: &Sphere, pos: Pos) -> f64 {
        let sine = sphere.center(pos).map_or(0.0, |centre| centre[2]);
        trig::atanh(sine.clamp(-1.0, 1.0)) / self.reach
    }

    /// Whether a tile lies on the chart, and not in a polar cap past it.
    fn shows(&self, sphere: &Sphere, pos: Pos) -> bool {
        self.northing(sphere, pos).abs() <= 1.0
    }

    /// The plot a tile lies under, or the nearest one for a tile in a polar
    /// cap. Odd rows sit half a plot east.
    pub fn plot(&self, sphere: &Sphere, pos: Pos) -> (i32, i32) {
        use std::f64::consts::PI;
        let Grid { w, h, wrap_x } = self.grid;
        let north = (self.northing(sphere, pos) + 1.0) / 2.0 * f64::from(h);
        let y = (north.floor() as i32).clamp(0, h - 1);
        let east = (sphere.longitude(pos) + PI) / (2.0 * PI) * f64::from(w);
        let x = (east - 0.5 * f64::from(y & 1)).floor() as i32;
        if wrap_x {
            (x.rem_euclid(w), y)
        } else {
            (x.clamp(0, w - 1), y)
        }
    }
}

/// Whether the world a script draws is land in an ocean, which is every
/// stock world but the three that are water inside land. Seven Seas is mostly
/// land too, but its script turns the emptiest rows to the poles, and three
/// plots in five of those are sea. The ocean scripts
/// keep the top and bottom of their maps as sea but for a stray island, and
/// such an island read on past the chart would run to the pole as a wedge.
fn lies_in_an_ocean(script: StockScript) -> bool {
    !matches!(
        script,
        StockScript::InlandSea | StockScript::Lakes | StockScript::Highlands
    )
}

fn climate_name(climate: Climate) -> Name {
    Name::new(match climate {
        Climate::Ocean => "ocean",
        Climate::Coast => "coast",
        Climate::Grass => "grassland",
        Climate::Plains => "plains",
        Climate::Desert => "desert",
        Climate::Tundra => "tundra",
        Climate::Snow => "snow",
    })
}

/// Draw the stock world and paint it onto `wm`.
pub(super) fn paint_stock_world(
    wm: &mut WorldMap,
    script: StockScript,
    poles: MapPoles,
    age: WorldAge,
    layout: PangaeaLayout,
    rng: &mut Rng,
) -> StockGround {
    let scattered_heat = matches!(poles, MapPoles::Randomized);
    let globe = wm.sphere().is_some();
    let chart = globe.then(|| Chart::of(wm, script));
    let grid = match &chart {
        Some(chart) => chart.grid,
        None => Grid {
            w: wm.width,
            h: wm.height,
            wrap_x: wm.wraps_east_west(),
        },
    };
    let world = shipped::generate_layout(script, grid, age, scattered_heat, layout, rng);

    let pentagons: BTreeSet<Pos> = wm
        .sphere()
        .map(|sphere| sphere.pentagons().into_iter().collect())
        .unwrap_or_default();
    let positions: Vec<Pos> = wm.tiles.keys().copied().collect();
    let mut ground = StockGround {
        land: BTreeSet::new(),
        mountain_terrain: BTreeMap::new(),
        hills: BTreeSet::new(),
        coast_painted: !globe,
        chart: None,
    };
    let open_caps = lies_in_an_ocean(script);
    for pos in positions {
        let ((x, y), polar_sea) = match (&chart, wm.sphere()) {
            (Some(chart), Some(sphere)) => (
                chart.plot(sphere, pos),
                open_caps && !chart.shows(sphere, pos),
            ),
            _ => (hex::axial_to_offset(pos.0, pos.1), false),
        };
        let plot = world.plot(x, y);
        let climate = world.climate_at(x, y);
        let tile = wm.tiles.get_mut(&pos).unwrap();
        if plot == PLOT_OCEAN || polar_sea || pentagons.contains(&pos) {
            // A globe's shallows are found on the globe, further on.
            tile.terrain = if globe {
                Name::new("ocean")
            } else {
                climate_name(climate)
            };
            continue;
        }
        ground.land.insert(pos);
        // A plot the rectangle calls land but paints as water can only be a
        // pentagon's neighbour read through a seam; give it the ground the
        // script gives a plot with no climate of its own.
        let terrain = match climate {
            Climate::Ocean | Climate::Coast => Name::new("grassland"),
            climate => climate_name(climate),
        };
        if plot == PLOT_MOUNTAIN {
            ground.mountain_terrain.insert(pos, terrain);
            tile.terrain = Name::new("mountain");
            tile.hills = false;
        } else {
            tile.terrain = terrain;
            tile.hills = plot == PLOT_HILLS;
            if plot == PLOT_HILLS {
                ground.hills.insert(pos);
            }
        }
    }
    ground.chart = chart;
    ground
}
