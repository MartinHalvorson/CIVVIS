//! Sea ice, laid the way `FeatureGenerator:AddIceToMap` lays it (Gathering
//! Storm).
//!
//! The game wants a fixed share of the map under ice
//! (`GlobalParameters.ICE_TILES_PERCENT`, 15) and grows it from the edge of
//! the world inward. The share that never melts goes down first, scattered
//! along the first and last rows on open water. Each sea-level rise the
//! climate can reach then gets its own layer, last rise first: the water
//! already touching ice is collected, and each such tile freezes on a roll
//! that favours a tile with more ice round it and spares one beside land.
//! Seven layers on, the ice is a ragged band a few rows deep with open leads
//! along the coasts.
//!
//! On a globe the first and last rows are the polar caps, so the ice grows
//! outward from the two poles ([`Rows::on_edge`]), and the share is counted
//! over the rows a flat map would have iced: the outermost fifteen percent.

use super::rows::Rows;
use crate::rng::Rng;
use crate::world::{Tile, WorldMap};
use crate::Pos;

/// `GlobalParameters.ICE_TILES_PERCENT` (`Expansion2_GlobalParameters.xml`).
const ICE_TILES_PERCENT: f64 = 15.0;

/// `RandomEvents.IceLoss` for the seven `SEA_LEVEL` events, mildest first
/// (`Expansion2_RandomEvents.xml`): the share of the ice each rise has melted
/// by the time it arrives.
const ICE_LOSS: [f64; 7] = [10.0, 20.0, 30.0, 40.0, 55.0, 70.0, 85.0];

/// `TerrainBuilder.CanHaveFeature(plot, g_FEATURE_ICE)`: open Coast or Ocean
/// (`Feature_ValidTerrains`).
fn can_freeze(tile: &Tile) -> bool {
    matches!(tile.terrain.as_str(), "coast" | "ocean") && tile.feature.is_none()
}

/// `IsAdjacentToLandPlot`.
fn beside_land(wm: &WorldMap, pos: Pos) -> bool {
    wm.neighbors(pos).into_iter().any(|neighbor| {
        wm.tiles
            .get(&neighbor)
            .is_some_and(|tile| !matches!(tile.terrain.as_str(), "coast" | "ocean" | "lake"))
    })
}

fn adjacent_ice(wm: &WorldMap, pos: Pos) -> usize {
    wm.neighbors(pos)
        .into_iter()
        .filter(|neighbor| {
            wm.tiles
                .get(neighbor)
                .is_some_and(|tile| tile.feature.as_deref() == Some("ice"))
        })
        .count()
}

fn freeze(wm: &mut WorldMap, pos: Pos) {
    wm.tiles.get_mut(&pos).unwrap().feature = Some("ice".into());
}

/// `iTargetIceTiles`. A flat map's is the script's own sum. A globe's is the
/// tiles that lie where a flat map's ice would: under the outermost rows
/// that make up the same share of the world's height.
///
/// `more` is the script's `iIcePercent`, in points on top of the shipped share.
fn target_tiles(wm: &WorldMap, rows: Rows, more: f64) -> f64 {
    let percent = ICE_TILES_PERCENT + more;
    if wm.sphere().is_none() {
        return wm.tiles.len() as f64 * percent / 100.0;
    }
    wm.tiles
        .keys()
        .filter(|pos| rows.latitude(wm, **pos) > 1.0 - percent / 100.0)
        .count() as f64
}

/// `AddIceToMap` in `Tilted_Axis.lua`: the ice no rise melts, scattered over
/// the open water within four plots of the pole in the middle of the map.
///
/// The radius is the map size's `PlateValue`, looked up as the scripts look it
/// up for their plates, which misses on every size and leaves four.
///
/// The script goes on to the layers the shared rule lays, and lays none of
/// them. It never sets the plot it means to freeze (`kPlotDetails.PlotIndex =
/// i`, where there is no `i`), so no water beside the ice is ever chosen.
pub(super) fn add_ice_round_the_pole(wm: &mut WorldMap, rows: Rows, rng: &mut Rng) {
    const RADIUS: i32 = 4;
    let target = wm.tiles.len() as f64 * ICE_TILES_PERCENT / 100.0 / 2.0;
    let permanent = target * (100.0 - ICE_LOSS[ICE_LOSS.len() - 1]) / 100.0;
    let percent = 25.0 * permanent / f64::from(RADIUS * RADIUS);
    for pos in rows.west_to_east(wm) {
        let near = rows.plots_to_pole(pos).is_some_and(|plots| plots <= RADIUS);
        if near && can_freeze(&wm.tiles[&pos]) && rng.below(65) as f64 <= percent {
            freeze(wm, pos);
        }
    }
}

pub(super) fn add_ice(wm: &mut WorldMap, rows: Rows, more: f64, rng: &mut Rng) {
    let target = target_tiles(wm, rows, more);
    let order = rows.south_to_north(wm);

    // Phase one: the ice no rise melts, on the edge rows, clear of land.
    let permanent = target * (100.0 - ICE_LOSS[ICE_LOSS.len() - 1]) / 100.0;
    let edge: Vec<Pos> = order
        .iter()
        .copied()
        .filter(|pos| {
            rows.on_edge(wm, *pos) && can_freeze(&wm.tiles[pos]) && !beside_land(wm, *pos)
        })
        .collect();
    if !edge.is_empty() {
        let percent = 100.0 * permanent / edge.len() as f64;
        for pos in edge {
            if rng.below(100) as f64 <= percent {
                freeze(wm, pos);
            }
        }
    }

    // Phase two: one layer for each rise, the last to melt laid first.
    // Keep the actual rolls. Recomputing a percentage later could break
    // holes in the permanent cap or strand a rim with no ice behind it.
    let mut thaw = vec![Vec::new(); ICE_LOSS.len()];
    for phase in (0..ICE_LOSS.len()).rev() {
        let share = if phase == 0 {
            ICE_LOSS[0]
        } else {
            ICE_LOSS[phase] - ICE_LOSS[phase - 1]
        };
        let wanted = target * share / 100.0;
        // The whole layer is chosen against the ice as it stood before it.
        let candidates: Vec<(Pos, usize, bool)> = order
            .iter()
            .filter(|pos| can_freeze(&wm.tiles[*pos]))
            .filter_map(|pos| {
                let ice = adjacent_ice(wm, *pos);
                (ice > 0).then(|| (*pos, ice, beside_land(wm, *pos)))
            })
            .collect();
        if candidates.is_empty() {
            continue;
        }
        let percent = 100.0 * wanted / candidates.len() as f64;
        for (pos, ice, beside_land) in candidates {
            let mut needed = percent + 10.0 * ice as f64;
            if beside_land {
                needed /= 5.0;
            }
            if rng.below(100) as f64 <= needed {
                freeze(wm, pos);
                thaw[phase].push(pos);
            }
        }
    }

    // CIVVIS land rule. A pole can be a continent (Earth's south pole),
    // with no open water on the last row to seed a sea-ice sheet. Retreat
    // the snow line three degrees per phase, from 60 to 81 degrees. Keep
    // the high interior frozen. Use the actual latitude on either shape.
    for pos in order {
        if wm.tiles[&pos].terrain != "snow" {
            continue;
        }
        let degrees = wm.polar_fraction(pos) * 90.0;
        if (60.0..81.0).contains(&degrees) {
            thaw[((degrees - 60.0) / 3.0) as usize].push(pos);
        }
    }
    if thaw.iter().any(|layer| !layer.is_empty()) {
        wm.polar_thaw = std::sync::Arc::new(thaw);
    }
}
