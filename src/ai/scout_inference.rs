//! Soft rival-search priors from the scout's charted terrain only.
#[allow(unused_imports)]
use crate::ai::knobs::KClamp as _;
use super::*;

struct FrontierTerrainNames {
    ocean: crate::name::Name,
    coast: crate::name::Name,
    snow: crate::name::Name,
    tundra: crate::name::Name,
    grassland: crate::name::Name,
    plains: crate::name::Name,
    desert: crate::name::Name,
}

#[inline]
fn frontier_terrain_names() -> &'static FrontierTerrainNames {
    static NAMES: std::sync::OnceLock<FrontierTerrainNames> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| FrontierTerrainNames {
        ocean: crate::name!("ocean"),
        coast: crate::name!("coast"),
        snow: crate::name!("snow"),
        tundra: crate::name!("tundra"),
        grassland: crate::name!("grassland"),
        plains: crate::name!("plains"),
        desert: crate::name!("desert"),
    })
}

/// The most that [`frontier_terrain_value`] gives.
#[allow(non_snake_case)]
#[inline(always)]
fn BEST_FRONTIER_TERRAIN() -> i32 { crate::ai::knobs::i(95, 3) }

#[inline]
fn frontier_terrain_value(t: crate::name::Name, names: &FrontierTerrainNames) -> i32 {
    if t == names.grassland || t == names.plains {
        BEST_FRONTIER_TERRAIN()
    } else if t == names.ocean {
        -4
    } else if t == names.coast {
        -2
    } else if t == names.snow {
        -3
    } else if t == names.tundra {
        -1
    } else if t == names.desert {
        1
    } else {
        0
    }
}

/// Precomputed per-call context for [`BasicAi::rival_frontier_prior`] across
/// all exploration candidates of one unit, hoisting unit-domain checks,
/// explored rival cities, and north/south edge sightings out of the candidate
/// ranking loop and using `ExploredSet`'s row bitset for radius-4 terrain scans.
pub(super) struct RivalFrontierContext<'a> {
    is_sea: bool,
    home: Option<Pos>,
    flat_cyl_width: Option<i32>,
    rival_cities: Vec<Pos>,
    edge_first_explored: bool,
    edge_last_explored: bool,
    explored_bits: Option<&'a [u64]>,
    #[cfg(debug_assertions)]
    uid: u32,
}

impl<'a> RivalFrontierContext<'a> {
    pub(super) fn new(
        g: &'a Game,
        pid: usize,
        uid: u32,
        home: Option<Pos>,
        explored_bits: Option<&'a [u64]>,
    ) -> Self {
        let is_sea = g.rules.units[g.units[&uid].kind].domain.as_deref() == Some("sea");
        if is_sea {
            return Self {
                is_sea: true,
                home,
                flat_cyl_width: None,
                rival_cities: Vec::new(),
                edge_first_explored: false,
                edge_last_explored: false,
                explored_bits: None,
                #[cfg(debug_assertions)]
                uid,
            };
        }
        let explored = &g.players[pid].explored;
        let flat_cyl_width = (g.map.sphere().is_none()
            && g.map.topology == crate::world::Topology::Cylinder)
            .then_some(g.map.width);
        let mut rival_cities = Vec::new();
        for city in g.cities.values() {
            if city.owner != pid && explored.contains(&city.pos) {
                rival_cities.push(city.pos);
            }
        }
        let last = g.map.height - 1;
        let (edge_first_explored, edge_last_explored) = if g.map.topology.lattice().is_none() {
            if let Some(ebits) = explored_bits {
                let first =
                    (ebits.first().copied().unwrap_or(0) | ebits.get(1).copied().unwrap_or(0)) != 0;
                let last_w = (last as usize) << 1;
                let last_row = last >= 0
                    && (ebits.get(last_w).copied().unwrap_or(0)
                        | ebits.get(last_w + 1).copied().unwrap_or(0))
                        != 0;
                (first, last_row)
            } else if g.map.tiles.is_complete_dense() {
                let width = g.map.width;
                let tiles = g.map.tiles.values().as_slice();
                let slots = g.map.tiles.slot_slice();
                let check_row = |row: i32| -> bool {
                    if row < 0 || row >= g.map.height {
                        return false;
                    }
                    let base = (row * width) as usize;
                    for col in 0..width as usize {
                        let pos = tiles[slots[base + col] as usize].pos;
                        if explored.contains(&pos) {
                            return true;
                        }
                    }
                    false
                };
                (check_row(0), check_row(last))
            } else {
                let mut first = false;
                let mut last_row = false;
                for pos in explored.iter() {
                    if pos.1 == 0 {
                        first = true;
                    }
                    if pos.1 == last {
                        last_row = true;
                    }
                    if first && last_row {
                        break;
                    }
                }
                (first, last_row)
            }
        } else {
            (false, false)
        };
        Self {
            is_sea: false,
            home,
            flat_cyl_width,
            rival_cities,
            edge_first_explored,
            edge_last_explored,
            explored_bits,
            #[cfg(debug_assertions)]
            uid,
        }
    }

    #[inline]
    fn dist_to(&self, g: &Game, a: Pos, b: Pos) -> i32 {
        match self.flat_cyl_width {
            Some(w) => crate::hex::wdistance(a, b, w),
            None => g.wdist(a, b),
        }
    }

    fn spacing(&self, g: &Game, target: Pos) -> i32 {
        self.home
            .map_or(0, |home| (self.dist_to(g, home, target) - 5).kclamp(-5, 5))
    }

    /// What [`Self::prior`] can come to at the most, found without a look at the ground
    /// around `target`.
    pub(super) fn prior_at_most(&self, g: &Game, target: Pos) -> i32 {
        if self.is_sea {
            return 0;
        }
        2 * BEST_FRONTIER_TERRAIN() + self.spacing(g, target)
    }

    pub(super) fn prior(&self, g: &Game, pid: usize, target: Pos) -> i32 {
        if self.is_sea {
            return 0;
        }
        let names = frontier_terrain_names();
        let map = &g.map;
        let wraps = map.topology.wraps_east_west();
        let width = map.width;
        let height = map.height;
        let mut evidence = 0;
        let mut weight = 0;
        if let Some(ebits) = self.explored_bits.filter(|_| {
            (!wraps || width > 8) && map.tiles.slot_slice().len() == (width * height) as usize
        }) {
            let tiles = map.tiles.values().as_slice();
            let slots = map.tiles.slot_slice();
            let dr_lo = (-4).max(-target.1);
            let dr_hi = 4.min(height - 1 - target.1);
            for dr in dr_lo..=dr_hi {
                let r = target.1 + dr;
                let w = (r as usize) << 1;
                let row_bits = u128::from(ebits.get(w).copied().unwrap_or(0))
                    | (u128::from(ebits.get(w + 1).copied().unwrap_or(0)) << 64);
                if row_bits == 0 {
                    continue;
                }
                let dq_lo = (-4).max(-4 - dr);
                let dq_hi = 4.min(4 - dr);
                let len = dq_hi - dq_lo + 1;
                let base = target.0 + (r >> 1);
                let c0 = base + dq_lo;
                let mask = if wraps {
                    let start = if (0..width).contains(&c0) {
                        c0
                    } else {
                        c0.rem_euclid(width)
                    };
                    if start + len <= width {
                        ((1u128 << (len as u32)) - 1) << (start as u32)
                    } else {
                        let right_len = width - start;
                        let left_len = len - right_len;
                        (((1u128 << (right_len as u32)) - 1) << (start as u32))
                            | ((1u128 << (left_len as u32)) - 1)
                    }
                } else {
                    let lo = c0.max(0);
                    let hi = (c0 + len).min(width);
                    if lo >= hi {
                        continue;
                    }
                    ((1u128 << ((hi - lo) as u32)) - 1) << (lo as u32)
                };
                let mut hits = row_bits & mask;
                if hits == 0 {
                    continue;
                }
                let base_col = if wraps {
                    if (0..width).contains(&base) {
                        base
                    } else {
                        base.rem_euclid(width)
                    }
                } else {
                    base
                };
                let row_base = (r * width) as usize;
                while hits != 0 {
                    let col = hits.trailing_zeros() as i32;
                    hits &= hits - 1;
                    let mut dq = col - base_col;
                    if wraps {
                        if dq > 4 {
                            dq -= width;
                        } else if dq < -4 {
                            dq += width;
                        }
                    }
                    let dist = dr.abs().max(dq.abs()).max((dr + dq).abs());
                    let proximity = 5 - dist;
                    let tile = &tiles[slots[row_base + col as usize] as usize];
                    let value = frontier_terrain_value(tile.terrain, names);
                    evidence += value * proximity;
                    weight += proximity;
                }
            }
        } else {
            let explored = &g.players[pid].explored;
            let tiles = g.map.tiles.values().as_slice();
            g.map.for_each_disk_tile(target, 4, |index, pos, distance| {
                if !explored.contains(&pos) {
                    return;
                }
                let value = frontier_terrain_value(tiles[index].terrain, names);
                let proximity = 5 - distance.unwrap_or_else(|| self.dist_to(g, target, pos));
                evidence += value * proximity;
                weight += proximity;
            });
        }
        let terrain = if weight > 0 { evidence * 2 / weight } else { 0 };
        let spacing = self.spacing(g, target);
        let known_rival = self
            .rival_cities
            .iter()
            .any(|&city_pos| self.dist_to(g, city_pos, target) < 6);
        let last = height - 1;
        let near_first = target.1.abs_diff(0) < 3;
        let near_last = target.1.abs_diff(last) < 3;
        let edge =
            if (near_first && self.edge_first_explored) || (near_last && self.edge_last_explored) {
                -3
            } else {
                0
            };
        let score = (terrain + spacing + edge - if known_rival { 5 } else { 0 }).kclamp(-12, 12);
        #[cfg(debug_assertions)]
        debug_assert_eq!(
            score,
            BasicAi::rival_frontier_prior(g, pid, self.uid, target, self.home)
        );
        score
    }
}

impl BasicAi {
    /// A bounded bias, not a claim that a rival exists at the destination.
    /// Information gain, route safety and explorer separation still matter.
    #[cfg(any(test, debug_assertions))]
    pub(super) fn rival_frontier_prior(
        g: &Game,
        pid: usize,
        uid: u32,
        target: Pos,
        home: Option<Pos>,
    ) -> i32 {
        if g.rules.units[g.units[&uid].kind].domain.as_deref() == Some("sea") {
            return 0;
        }
        let names = frontier_terrain_names();
        let explored = &g.players[pid].explored;
        let flat_cyl_width = (g.map.sphere().is_none()
            && g.map.topology == crate::world::Topology::Cylinder)
            .then_some(g.map.width);
        let dist_to = |a: Pos, b: Pos| -> i32 {
            match flat_cyl_width {
                Some(w) => crate::hex::wdistance(a, b, w),
                None => g.wdist(a, b),
            }
        };
        let mut evidence = 0;
        let mut weight = 0;
        // Nearby charted land suggests the continent continues; coast/ocean
        // suggests its boundary. Never inspect the candidate's hidden terrain.
        g.map.for_each_disk(target, 4, |pos| {
            if !explored.contains(&pos) {
                return;
            }
            let Some(tile) = g.map.get(pos) else { return };
            let value = frontier_terrain_value(tile.terrain, names);
            let proximity = 5 - dist_to(target, pos);
            evidence += value * proximity;
            weight += proximity;
        });
        let terrain = if weight > 0 { evidence * 2 / weight } else { 0 };
        // Starts tend to be separated. Prefer searching beyond home and beyond
        // cities we have actually discovered, without consulting hidden owners.
        let spacing = home.map_or(0, |home| (dist_to(home, target) - 5).kclamp(-5, 5));
        let known_rival = g.cities.values().any(|city| {
            city.owner != pid && dist_to(city.pos, target) < 6 && explored.contains(&city.pos)
        });
        // On cylindrical/rectangular maps, a charted north/south boundary is
        // evidence against spending the next search at that pole. Globe rows
        // are storage coordinates and carry no latitude information.
        // Most targets are too far from either edge for the explored
        // tiles to matter. Only a sighting on the nearby edge counts.
        let last = g.map.height - 1;
        let near_first = target.1.abs_diff(0) < 3;
        let near_last = target.1.abs_diff(last) < 3;
        let edge = if (near_first || near_last) && g.map.topology.lattice().is_none() {
            let any_edge = if g.map.tiles.is_complete_dense() {
                let width = g.map.width;
                let tiles = g.map.tiles.values().as_slice();
                let slots = g.map.tiles.slot_slice();
                let check_row = |row: i32| -> bool {
                    if row < 0 || row >= g.map.height {
                        return false;
                    }
                    let base = (row * width) as usize;
                    for col in 0..width as usize {
                        let pos = tiles[slots[base + col] as usize].pos;
                        if explored.contains(&pos) {
                            return true;
                        }
                    }
                    false
                };
                (near_first && check_row(0)) || (near_last && check_row(last))
            } else {
                explored
                    .iter()
                    .any(|pos| (near_first && pos.1 == 0) || (near_last && pos.1 == last))
            };
            if any_edge {
                -3
            } else {
                0
            }
        } else {
            0
        };
        (terrain + spacing + edge - if known_rival { 5 } else { 0 }).kclamp(-12, 12)
    }
}

#[cfg(test)]
mod tests;
