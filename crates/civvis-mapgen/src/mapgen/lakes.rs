//! Lakes: flooding inland plots, and telling a lake from an inland sea.
//!
//! The stock generator's lake budget for a large map, which plots are
//! eligible, flooding one and spreading it (`flood_lake_plot`,
//! `spread_lake`), `add_lakes` with `LAKE_PLOT_RANDOM`, and
//! `classify_lakes`, which marks a body of at most `LAKE_MAX_AREA_SIZE`
//! plots a lake and a larger one an inland sea.
//!
//! Moved verbatim out of `mapgen.rs` (2026-11-05). `mapgen.rs` re-exports
//! everything here, so every path is unchanged; items the rest of `mapgen`
//! uses are `pub(super)`.

use super::*;

/// `GlobalParameters.LAKE_PLOT_RANDOM`: one eligible inland plot in forty
/// floods when the stock generator adds lakes.
const LAKE_PLOT_RANDOM: usize = 40;

/// `GlobalParameters.LAKE_MAX_AREA_SIZE`: the whole of Civ VI's distinction
/// between the two kinds of enclosed water. A body of at most nine plots is a
/// **lake** — fresh water for every tile around it, a Fishery, and the site
/// Huey Teocalli has to be built on. A larger one is an **inland sea**: Coast
/// that ships can sail and work, and that no city can drink from.
pub(super) const LAKE_MAX_AREA_SIZE: usize = 9;

/// How many bodies a world type may spread past a single plot.
///
/// Each stock script passes `AddLakes` a multiple of the `Maps.Continents`
/// column: four times it on Lakes, one and a half on Pangaea, once on
/// Continents, Small Continents, Seven Seas, Continents & Islands, Primordial
/// and Tilted Axis, and half on Inland Sea, Island Plates and Highlands,
/// rounded up. Every roll past that budget is a one-plot pond.
///
/// Earth asks for none, but for a third reason again: it already has its own.
/// The Caspian, the Great Lakes, Victoria, Baikal, Balkhash and the Aral are
/// in the grid the coastlines come from, so they arrive as enclosed water and
/// `classify_lakes` sorts them by area exactly as it sorts a grown one. Adding
/// a rolled lake on top would be inventing a body of water on a map whose
/// whole promise is that its water is real.
///
/// Land Only asks for none for the opposite reason: the water it already has
/// is inland by construction, so the pass would be spreading lakes through a
/// world that is nothing but lakes.
pub(super) fn large_lake_budget(script: MapScript, num_continents: usize) -> usize {
    match script {
        MapScript::Lakes => num_continents * 4,
        MapScript::Pangaea | MapScript::EastWest => (num_continents * 3).div_ceil(2),
        MapScript::Continents
        | MapScript::SmallContinents
        | MapScript::SevenSeas
        | MapScript::ContinentsIslands
        | MapScript::Primordial
        | MapScript::TiltedAxis => num_continents,
        MapScript::InlandSea
        | MapScript::Islands
        | MapScript::Highlands
        | MapScript::RichHighlands
        | MapScript::RichRiverlands => num_continents.div_ceil(2),
        // The blocks a canal world is cut into are broad enough to hold one,
        // and a lake is the water a canal world does not already have: fresh,
        // enclosed, and nothing a ship arrives by.
        MapScript::TacticsPlanet | MapScript::GrandCanals => num_continents,
        // A block of a Grand Canals II world is a few dozen tiles of ground
        // with a canal already around it, so its middle is never far from a
        // bank and a spread lake would be most of what a city had to work.
        // The one-plot ponds the same roll produces still fall.
        MapScript::GrandCanalsTwo => 0,
        MapScript::Earth
        | MapScript::TrueStartEarth
        | MapScript::LandOnly
        | MapScript::TeninsBall
        | MapScript::Fjords
        | MapScript::WaterWorld => 0,
        // A mirror world is rolled as its base script, which is what is asked
        // here; its own name never is.
        MapScript::DuelPangaea
        | MapScript::MirrorPlanet
        | MapScript::MirrorTennisBall
        | MapScript::MirrorContinents
        | MapScript::Tetrahedron
        | MapScript::MobiusStrip => 0,
        // The battlefield carves its own ponds when its land is laid; a
        // spread lake on a ten-tile-wide arena would be most of the arena.
        MapScript::Battlefield => 0,
        // And the naval one is already almost all water. Its land arrives as
        // islets a handful of tiles across, which is smaller than a spread
        // lake — there is nothing on the map for one to be inside.
        MapScript::TacticsOcean => 0,
        // And a scenario's water is its chart's, down to the tile.
        MapScript::Trafalgar => 0,
        MapScript::Kadesh
        | MapScript::Marathon
        | MapScript::Thermopylae
        | MapScript::Gaugamela
        | MapScript::Cannae
        | MapScript::Actium
        | MapScript::Hastings
        | MapScript::Hattin
        | MapScript::Agincourt
        | MapScript::Constantinople1453
        | MapScript::Lepanto
        | MapScript::SpanishArmada
        | MapScript::Waterloo
        | MapScript::Gettysburg
        | MapScript::Stalingrad
        | MapScript::Normandy
        | MapScript::Midway
        | MapScript::Inchon
        | MapScript::DienBienPhu
        | MapScript::SixDayWar
        | MapScript::DesertStorm
        | MapScript::Fallujah
        | MapScript::Mosul => 0,
    }
}

/// Whether a plot may flood, using the stock script's filters.
///
/// A lake plot has to be inland land: not water, not *coastal* land, not a
/// volcano, and clear of rivers and of tiles carrying one. `IsCoastalLand`
/// asks for a body of water of ten plots or more, so the shore of a `ponds`
/// plot may flood and the pond grows. A plot beside a lake this pass made may
/// not: until the areas are counted again a flooded plot still belongs to the
/// land it was cut from, and that is what keeps two new lakes apart.
fn lake_eligible(wm: &WorldMap, land: &BTreeSet<Pos>, ponds: &BTreeSet<Pos>, pos: Pos) -> bool {
    let volcano = crate::name!("volcano");
    if !land.contains(&pos)
        || wm
            .tiles
            .get(&pos)
            .is_none_or(|tile| tile.has_river() || tile.feature == Some(volcano))
    {
        return false;
    }
    wm.around(pos)
        .into_iter()
        .all(|neighbor| match wm.tiles.get(&neighbor) {
            // The edge of the map is no shore.
            None => true,
            Some(tile) => {
                (land.contains(&neighbor) || ponds.contains(&neighbor)) && !tile.has_river()
            }
        })
}

/// Flood one plot. The stock script leaves it as Coast and lets the engine
/// decide afterwards whether the body it belongs to is small enough to be a
/// lake, which is what [`classify_lakes`] does here.
///
/// Dropping the plot from `land` is what makes the water real to the rest of
/// generation: every later pass — features, volcanoes, natural wonders,
/// resources, and spawns — works from that set, so none of them will
/// plant anything in the new lake or strand a civilization in it.
fn flood_lake_plot(wm: &mut WorldMap, land: &mut BTreeSet<Pos>, pos: Pos) {
    land.remove(&pos);
    let tile = wm.tiles.get_mut(&pos).unwrap();
    tile.terrain = crate::name!("coast");
    // Relief was settled before the rivers ran; water has none.
    tile.hills = false;
    // Continents are assigned before relief so their boundaries can influence
    // tectonics. A plot that becomes water must still keep Tile's public
    // promise that water has no continent.
    tile.continent = None;
}

/// `AddMoreLake`: give the six neighbours of a fresh lake a chance to join it.
///
/// The denominator grows with the body, so the sixth plot is far less likely
/// than the first and a lake stops of its own accord. The stock script counts
/// the attempt against the large-lake budget only when three or more take, but
/// floods whatever it picked either way.
fn spread_lake(
    wm: &mut WorldMap,
    land: &mut BTreeSet<Pos>,
    ponds: &BTreeSet<Pos>,
    pos: Pos,
    dry: &BTreeSet<Pos>,
    rng: &mut Rng,
) -> bool {
    let mut picked: Vec<Pos> = Vec::new();
    for neighbor in wm.neighbors(pos) {
        // Eligibility is read before anything floods, so the six are judged
        // against the shore as it stood when the lake was drawn.
        if !dry.contains(&neighbor)
            && lake_eligible(wm, land, ponds, neighbor)
            && rng.below(4 + picked.len()) < 3
        {
            picked.push(neighbor);
        }
    }
    let grew = picked.len() > 2;
    for neighbor in picked {
        flood_lake_plot(wm, land, neighbor);
    }
    grew
}

/// Civ VI's `AddLakes` (`RiversLakes.lua`), in its stock position in the
/// pipeline: after the rivers, because "lakes would interfere with rivers,
/// causing them to stop and not reach the ocean, if placed any sooner".
///
/// `dry` is ground that is never flooded: the passes of a face world, where a
/// pond in the one gap of a border would shut it. No other world names any,
/// and a tile that is not named is rolled exactly as it always was.
pub(super) fn add_lakes(
    wm: &mut WorldMap,
    land: &mut BTreeSet<Pos>,
    mut large_lakes: usize,
    dry: &BTreeSet<Pos>,
    rng: &mut Rng,
) {
    let sea = |tile: &Tile| matches!(tile.terrain.as_str(), "coast" | "ocean" | "lake");
    let water: BTreeSet<Pos> = wm
        .tiles
        .iter()
        .filter(|(_, tile)| sea(tile))
        .map(|(pos, _)| *pos)
        .collect();
    let ponds: BTreeSet<Pos> = connected_components(wm, &water)
        .into_iter()
        .filter(|body| body.len() <= LAKE_MAX_AREA_SIZE)
        .flatten()
        .collect();
    let (width, height) = (wm.width, wm.height);
    for row in 0..height {
        for col in 0..width {
            let pos = hex::offset_to_axial(col, row);
            if dry.contains(&pos)
                || !lake_eligible(wm, land, &ponds, pos)
                || rng.below(LAKE_PLOT_RANDOM) != 0
            {
                continue;
            }
            if large_lakes > 0 && spread_lake(wm, land, &ponds, pos, dry, rng) {
                large_lakes -= 1;
            }
            flood_lake_plot(wm, land, pos);
        }
    }
}

/// Sort the world's enclosed water into lakes and inland seas by area, the way
/// `AreaBuilder` does once the terrain is settled.
///
/// This runs for every script, not only the ones that add lakes, because a
/// fractal coastline encloses basins of its own: a pocket the sea cannot reach
/// has always been a lake, and until now CIVVIS painted it as open ocean.
pub(super) fn classify_lakes(wm: &mut WorldMap) {
    let coast = crate::name!("coast");
    let ocean = crate::name!("ocean");
    let lake = crate::name!("lake");
    if let Some(adj) = wm.cached_neighbor_indices() {
        let n = wm.tiles.len();
        let mut water = crate::world::TileBits::with_capacity(n);
        for (idx, tile) in wm.tiles.values().enumerate() {
            if tile.terrain == coast || tile.terrain == ocean {
                water.insert(idx);
            }
        }
        let mut visited = crate::world::TileBits::with_capacity(n);
        let mut stack: Vec<usize> = Vec::new();
        let mut comp: Vec<usize> = Vec::new();
        let mut lakes: Vec<Pos> = Vec::new();
        let tiles = wm.tiles.values().as_slice();
        for start in 0..n {
            if !water.contains(start) || visited.contains(start) {
                continue;
            }
            visited.insert(start);
            stack.clear();
            comp.clear();
            stack.push(start);
            comp.push(start);
            while let Some(cur) = stack.pop() {
                for &nb_u32 in adj[cur].as_slice() {
                    let nb = nb_u32 as usize;
                    if water.contains(nb) && !visited.contains(nb) {
                        visited.insert(nb);
                        stack.push(nb);
                        comp.push(nb);
                    }
                }
            }
            if comp.len() <= LAKE_MAX_AREA_SIZE {
                for &idx in &comp {
                    lakes.push(tiles[idx].pos);
                }
            }
        }
        for pos in lakes {
            wm.tiles.get_mut(&pos).unwrap().terrain = lake;
        }
        return;
    }
    let water: BTreeSet<Pos> = wm
        .tiles
        .iter()
        .filter(|(_, tile)| tile.terrain == coast || tile.terrain == ocean)
        .map(|(pos, _)| *pos)
        .collect();
    let enclosed = connected_components(wm, &water);
    for body in enclosed {
        if body.len() > LAKE_MAX_AREA_SIZE {
            continue;
        }
        for pos in body {
            wm.tiles.get_mut(&pos).unwrap().terrain = lake;
        }
    }
}
