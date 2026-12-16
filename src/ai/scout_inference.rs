//! Soft rival-search priors from the scout's charted terrain only.
use super::*;

impl BasicAi {
    /// A bounded bias, not a claim that a rival exists at the destination.
    /// Information gain, route safety and explorer separation still matter.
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
        struct FrontierTerrainNames {
            ocean: crate::name::Name,
            coast: crate::name::Name,
            snow: crate::name::Name,
            tundra: crate::name::Name,
            grassland: crate::name::Name,
            plains: crate::name::Name,
            desert: crate::name::Name,
        }
        static NAMES: std::sync::OnceLock<FrontierTerrainNames> = std::sync::OnceLock::new();
        let names = NAMES.get_or_init(|| FrontierTerrainNames {
            ocean: crate::name!("ocean"),
            coast: crate::name!("coast"),
            snow: crate::name!("snow"),
            tundra: crate::name!("tundra"),
            grassland: crate::name!("grassland"),
            plains: crate::name!("plains"),
            desert: crate::name!("desert"),
        });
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
            let t = tile.terrain;
            let value = if t == names.grassland || t == names.plains {
                3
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
            };
            let proximity = 5 - dist_to(target, pos);
            evidence += value * proximity;
            weight += proximity;
        });
        let terrain = if weight > 0 { evidence * 2 / weight } else { 0 };
        // Starts tend to be separated. Prefer searching beyond home and beyond
        // cities we have actually discovered, without consulting hidden owners.
        let spacing = home.map_or(0, |home| (dist_to(home, target) - 5).clamp(-5, 5));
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
        (terrain + spacing + edge - if known_rival { 5 } else { 0 }).clamp(-12, 12)
    }
}

#[cfg(test)]
mod tests;
