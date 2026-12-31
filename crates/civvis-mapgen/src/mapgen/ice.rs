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
//! The game keeps that first share, 15% of the ice, whatever the climate does.
//! CIVVIS melts it with the last rise ([`retreat_from_edges`]), so no sea ice is
//! left once the climate has run its course.
//!
//! On a globe the first and last rows are the polar caps, so the ice grows
//! outward from the two poles ([`Rows::on_edge`]), and the share is counted
//! over the rows a flat map would have iced: the outermost fifteen percent.

use super::rows::Rows;
use crate::rng::Rng;
use crate::shared_sort::SharedSort;
use crate::world::{Tile, WorldMap};
use crate::Pos;
use std::collections::{BTreeMap, BTreeSet};

/// `GlobalParameters.ICE_TILES_PERCENT` (`Expansion2_GlobalParameters.xml`).
const ICE_TILES_PERCENT: f64 = 15.0;

/// `RandomEvents.IceLoss` for the seven `SEA_LEVEL` events, mildest first
/// (`Expansion2_RandomEvents.xml`): the share of the ice each rise has melted
/// by the time it arrives. The last row stops at 85; here that rise takes the
/// rest as well ([`retreat_from_edges`]).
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
/// i`, where there is no `i`), so no water beside the ice is ever chosen. All
/// of this ice therefore waits for the last rise.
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
    let mut thaw = vec![Vec::new(); ICE_LOSS.len()];
    retreat_from_edges(wm, &mut thaw);
    keep(wm, thaw);
}

/// Hand the ice out to the rises, from the edge of each cap in toward its pole
/// (operator, 2026-12-30: "climate change seems to melt sometimes from the
/// poles outwards? should probably melt from the edges inwards").
///
/// The rolls leave gaps in the pack, on the last row as anywhere, so undoing
/// them layer by layer opens pools at the pole itself, and ice counted as at
/// the edge for lying beside open water melts outward round each pool. How
/// much each pole loses to each rise is the rolls' to say. Which ice that is
/// goes by latitude, so whatever is nearer the equator has gone first; on a
/// flat map, where a row has one latitude, the rolls order the row.
///
/// CIVVIS rule (operator, 2026-12-30: "our last phase should probably have all
/// the ice gone"): whatever no earlier rise has taken goes with the last one.
fn retreat_from_edges(wm: &WorldMap, layers: &mut [Vec<Pos>]) {
    let Some(last) = layers.len().checked_sub(1) else {
        return;
    };
    let mut losses = vec![[0; 2]; layers.len()];
    let mut rolled = BTreeMap::new();
    let pole = |pos: Pos| usize::from(wm.lon_lat(pos).1 >= 0.0);
    for (phase, layer) in layers.iter_mut().enumerate() {
        for pos in layer.drain(..) {
            losses[phase][pole(pos)] += 1;
            rolled.insert(pos, phase);
        }
    }
    let mut caps = [Vec::new(), Vec::new()];
    for (&pos, tile) in &wm.tiles {
        if tile.feature.as_deref() == Some("ice") {
            let phase = rolled.get(&pos).copied().unwrap_or(last);
            caps[pole(pos)].push((wm.lon_lat(pos).1.abs(), phase, pos));
        }
    }
    for (pole, mut cap) in caps.into_iter().enumerate() {
        cap.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        let mut cap = cap.into_iter().map(|(_, _, pos)| pos);
        for (layer, loss) in layers.iter_mut().zip(&losses).take(last) {
            layer.extend(cap.by_ref().take(loss[pole]));
        }
        layers[last].extend(cap);
    }
}

fn keep(wm: &mut WorldMap, thaw: Vec<Vec<Pos>>) {
    if thaw.iter().any(|layer| !layer.is_empty()) {
        wm.polar_thaw = std::sync::Arc::new(thaw);
    }
}

/// How many poles in a hundred have land under their ice.
const LAND_ODDS: usize = 50;
/// The share of a cap's ice that land lies under, in percent: at least the
/// first, and less than the first and second together.
const LAND_SHARE: (usize, usize) = (30, 41);
/// The least land worth finding.
const LEAST_LAND: usize = 5;

/// The land under the polar ice, which no script draws.
///
/// CIVVIS rule (operator, 2026-12-30: "there should maybe or maybe not be land
/// under the ice/snow at the poles"). Each pole has a landmass under its ice or
/// has none, by a roll of its own. The land grows out from the pole with a
/// ragged shore and keeps a tile of water from all other land, so no coast on
/// the map gives it away. It is water, and drawn as ice, until its ice melts
/// (`Game::thaw_poles`).
///
/// It is found last, by a stream of its own: the world is the one the seed
/// made before there was any of it.
pub(super) fn land_under_ice(wm: &WorldMap, rows: Rows, rng: &mut Rng) -> Vec<Pos> {
    let mut caps = [Vec::new(), Vec::new()];
    for (&pos, tile) in &wm.tiles {
        if tile.feature.as_deref() != Some("ice") || beside_land(wm, pos) {
            continue;
        }
        let north = wm.lon_lat(pos).1;
        let (pole, distance) = match rows.plots_to_pole(pos) {
            Some(plots) => (0, f64::from(plots)),
            None => (usize::from(north >= 0.0), -north.abs()),
        };
        caps[pole].push((distance, pos));
    }
    let mut found = BTreeSet::new();
    for mut cap in caps {
        let (roll, share) = (rng.below(100), LAND_SHARE.0 + rng.below(LAND_SHARE.1));
        let wanted = cap.len() * share / 100;
        if roll >= LAND_ODDS || wanted < LEAST_LAND {
            continue;
        }
        cap.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        // A flat map's last row is all as near the pole.
        let nearest = cap.partition_point(|(distance, _)| *distance <= cap[0].0);
        let ice: BTreeMap<Pos, f64> = cap.iter().map(|&(distance, pos)| (pos, distance)).collect();
        let mut land = BTreeSet::new();
        let mut shore = vec![cap[rng.below(nearest)].1];
        while land.len() < wanted && !shore.is_empty() {
            // The one nearest the pole of any three on the shore is next.
            let next = (0..3)
                .map(|_| rng.below(shore.len()))
                .min_by(|a, b| ice[&shore[*a]].total_cmp(&ice[&shore[*b]]))
                .unwrap_or(0);
            let pos = shore.swap_remove(next);
            if land.insert(pos) {
                let beside = wm.neighbors(pos).into_iter();
                shore.extend(beside.filter(|n| ice.contains_key(n) && !land.contains(n)));
            }
        }
        if land.len() >= LEAST_LAND {
            found.extend(land);
        }
    }
    found.into_iter().collect()
}

pub(super) fn add_ice(wm: &mut WorldMap, rows: Rows, more: f64, rng: &mut Rng) {
    let target = target_tiles(wm, rows, more);
    let order = rows.south_to_north(wm);

    // Phase one: the ice the game never melts, on the edge rows, clear of land.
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
    // The rolls say how much each rise takes; `retreat_from_edges` says which.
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
    retreat_from_edges(wm, &mut thaw);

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
    keep(wm, thaw);
}

#[test]
fn an_enclosed_tile_trades_places_only_with_its_own_rim() {
    let mut wm = WorldMap::new(12, 16);
    let inside = crate::hex::offset_to_axial(5, 1);
    let rim = crate::hex::offset_to_axial(5, 2);
    let other_pole = crate::hex::offset_to_axial(5, 14);
    for pos in [inside, rim, other_pole] {
        freeze(&mut wm, pos);
    }
    let mut layers = [vec![inside], vec![other_pole], vec![rim]];
    retreat_from_edges(&wm, &mut layers);
    assert_eq!(layers, [vec![rim], vec![other_pole], vec![inside]]);
}

/// A gap in the pack at the pole, which the rolls leave often enough, is no
/// place for the melting to start from.
#[test]
fn a_pool_at_the_pole_does_not_melt_outward() {
    let mut wm = WorldMap::new(12, 16);
    let at = crate::hex::offset_to_axial;
    for row in 0..3 {
        for col in 0..12 {
            if (row, col) != (0, 6) {
                freeze(&mut wm, at(col, row));
            }
        }
    }
    // The rolls would open the ice round the gap first.
    let mut layers = vec![Vec::new(); ICE_LOSS.len()];
    layers[0] = (0..12)
        .filter(|col| *col != 6)
        .map(|col| at(col, 0))
        .collect();
    layers[1] = (0..12).map(|col| at(col, 1)).collect();
    retreat_from_edges(&wm, &mut layers);
    let row = |pos: &Pos| crate::hex::axial_to_offset(pos.0, pos.1).1;
    assert_eq!(layers[0].len(), 11);
    assert!(layers[0].iter().all(|pos| row(pos) == 2), "{:?}", layers[0]);
    assert!(layers[1].iter().all(|pos| row(pos) > 0), "{:?}", layers[1]);
    assert_eq!(layers.iter().map(Vec::len).sum::<usize>(), 35);
}
