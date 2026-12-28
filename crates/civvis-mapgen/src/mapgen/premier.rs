//! Terrain profiles used by the three Better Balanced Maps league choices.
//!
//! The simulator uses its own seeded relief. BBM's geometry and density
//! constraints are applied to that field. See docs/CPL_MAPS.md.
use super::{shipped::Grid, MapScript};

#[cfg(test)]
mod tests;

/// Keep the selection on the game. Only shared terrain passes use this id.
pub(super) fn terrain(script: MapScript) -> MapScript {
    match script {
        MapScript::RichHighlands | MapScript::RichRiverlands => MapScript::Highlands,
        MapScript::EastWest => MapScript::Pangaea,
        _ => script,
    }
}

/// Ultima places two teams on one landmass. Build its central corridor from
/// high to low ground in each strip so a hard seed does not require hundreds
/// of full tectonic rolls. The flanks leave a sea between the rear lines.
pub(super) fn shape_ultima(
    grid: Grid,
    land: &mut [bool],
    height: impl Fn(i32, i32) -> i32,
    water_line: i32,
) {
    let (w, h) = (grid.w, grid.h);
    let mut bands: [Vec<(i32, usize)>; 10] = std::array::from_fn(|_| Vec::new());
    for y in 0..h {
        for x in 0..w {
            let index = (y * w + x) as usize;
            let band = (10 * x / w) as usize;
            let elevation = height(x, y);
            if 20 * x < w || 20 * x > 19 * w {
                land[index] = false;
                continue;
            }
            if 20 * x > 3 * w && 20 * x < 17 * w && 20 * y > 3 * h && 20 * y < 17 * h {
                land[index] |= 4 * elevation > 3 * water_line;
            }
            if (2..=7).contains(&band) && 10 * y > h && 10 * y < 9 * h {
                bands[band].push((elevation, index));
                // Anchor the two fronts on one landmass across the equator.
                if (y - h / 2).abs() <= 1 {
                    land[index] = true;
                }
            }
        }
    }
    for (band, cells) in bands.iter_mut().enumerate() {
        let limit = cells.len() / if band == 2 || band == 7 { 4 } else { 10 };
        cells.retain(|&(_, index)| !land[index]);
        if cells.len() > limit {
            cells.sort_unstable();
            for &(_, index) in &cells[limit..] {
                land[index] = true;
            }
        }
    }

    // Remove islands before the relief and coastline passes so neither side
    // can be assigned to a disconnected shard.
    let middle = w * (h / 2) + w / 2;
    let mut open = vec![middle];
    let mut reached = vec![false; land.len()];
    reached[middle as usize] = true;
    while let Some(at) = open.pop() {
        for direction in 0..6 {
            if let Some(next) = grid.across(at, direction) {
                let i = next as usize;
                if land[i] && !reached[i] {
                    reached[i] = true;
                    open.push(next);
                }
            }
        }
    }
    land.copy_from_slice(&reached);
}

use super::{hex, starts::start_quality, BTreeMap, BTreeSet, Pos, Rules, WorldMap};

/// Standard BBM team bands. At width 84, fronts lie 5 through 11 columns
/// from the middle. The rear starts lie more than 17 columns out.
pub(super) fn band(width: i32, x: i32, west: bool, rear: bool) -> bool {
    let d = if west { width / 2 - x } else { x - width / 2 };
    let limit = |percent| (width * percent + 50) / 100;
    if rear {
        d > limit(20)
    } else {
        d > limit(5) && d <= limit(13)
    }
}

/// Choose the majors before the minor regions, start resources and villages
/// are placed. Keep the seat roles intact when the two sides swap ends.
pub(super) fn east_west(
    rules: &Rules,
    wm: &WorldMap,
    clear: &BTreeSet<Pos>,
    grades: &BTreeMap<Pos, u8>,
    first_west: bool,
) -> Option<Vec<Pos>> {
    let mut result = [(0, 0); 8];
    let mut taken = Vec::new();
    // First choose the narrower forward bands. Each pair gets a northern
    // and a southern site. Bias assignment can exchange seats within a pair.
    for (west, rear, seats) in [
        (first_west, false, [5, 6]),
        (!first_west, false, [4, 7]),
        (first_west, true, [0, 3]),
        (!first_west, true, [1, 2]),
    ] {
        for (end, seat) in seats.into_iter().enumerate() {
            let site = clear
                .iter()
                .copied()
                .filter_map(|pos| {
                    let (x, y) = hex::axial_to_offset(pos.0, pos.1);
                    let tile = &wm.tiles[&pos];
                    if !band(wm.width, x, west, rear)
                        || y < 3
                        || y >= wm.height - 3
                        || tile.terrain == "snow"
                        || tile
                            .resource
                            .is_some_and(|r| rules.resources[r].class != "bonus")
                        || taken.iter().any(|&other| wm.distance(other, pos) <= 9)
                    {
                        return None;
                    }
                    let fresh = tile.has_river()
                        || wm
                            .neighbors(pos)
                            .into_iter()
                            .any(|p| rules.is_fresh_water_source(&wm.tiles[&p]));
                    let coastal = rear
                        && wm
                            .neighbors(pos)
                            .into_iter()
                            .any(|p| wm.tiles[&p].terrain == "coast");
                    let target = if end == 0 {
                        wm.height / 3
                    } else {
                        2 * wm.height / 3
                    };
                    let score = start_quality(rules, wm, pos) - (target - y).abs() * 2;
                    Some((
                        (
                            fresh,
                            (y >= wm.height / 2) == (end == 1),
                            grades[&pos],
                            coastal,
                            score,
                        ),
                        pos,
                    ))
                })
                .max()?
                .1;
            taken.push(site);
            result[seat] = site;
        }
    }
    Some(result.to_vec())
}
