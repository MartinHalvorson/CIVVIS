//! BBM 1.40.1, CleanSpawnTile and ApplyGaranteedStrategics in BBM_SpawnBalancing.lua.
//! Use the final starting plots and the generated terrain. The simulator can
//! run out of eligible plots where BBM would reshape a hill or clear a feature.

use super::{Pos, Rules, WorldMap};
use crate::mapgen::resources::{can_have, shuffled};
use crate::name::Name;
use crate::rng::Rng;

mod luxuries;
#[cfg(test)]
mod tests;

const LATE: [&str; 5] = ["niter", "coal", "oil", "aluminum", "uranium"];

/// After all major sites are final and before first sight. Shuffle on a
/// private stream so the city-state lottery and the game keep their draws.
pub fn balance_resources(map: &mut WorldMap, rules: &Rules, sites: &[Pos], seed: u64) {
    let mut rng = Rng::new(seed);
    let pools = luxuries::land_pools(map, rules);
    let mut start = Start {
        map,
        rules,
        sites,
        rng: &mut rng,
    };
    for &at in sites {
        if rules.is_water(&start.map.tiles[&at]) {
            continue;
        }
        let rings: [Vec<Pos>; 5] = std::array::from_fn(|i| start.map.ring(at, i as i32 + 1));
        start.clear(at, &rings);
        start.strategics(at, &rings);
    }
    // Give strategics first choice of legal ground. The simulator cannot
    // force a replacement by reshaping terrain as BBM can.
    for &at in sites {
        if !rules.is_water(&start.map.tiles[&at]) {
            start.balance_luxuries(at, &pools);
        }
    }
}

struct Start<'a> {
    map: &'a mut WorldMap,
    rules: &'a Rules,
    sites: &'a [Pos],
    rng: &'a mut Rng,
}

impl Start<'_> {
    /// The host takes a resource off the Settler's plot, tries to put it
    /// in ring three, then removes late deposits from the inner two rings.
    fn clear(&mut self, at: Pos, rings: &[Vec<Pos>; 5]) {
        if let Some(resource) = self.map.tiles.get_mut(&at).unwrap().resource.take() {
            let origin = &self.map.tiles[&at];
            let land = climate(origin.terrain);
            let continent = origin.continent;
            let luxury = self.rules.resources[resource].class == "luxury";
            let destinations: Vec<_> = rings[2]
                .iter()
                .copied()
                .filter(|p| {
                    let tile = &self.map.tiles[p];
                    climate(tile.terrain) == land && (!luxury || tile.continent == continent)
                })
                .collect();
            self.place(&destinations, resource);
        }
        for p in rings[..2].iter().flatten() {
            let tile = self.map.tiles.get_mut(p).unwrap();
            if tile.resource.is_some_and(|r| LATE.contains(&r.as_str())) {
                tile.resource = None;
            }
        }
    }

    /// Intersect each ring with the tiles reachable in that many land
    /// steps. A deposit across a channel cannot supply the first horsemen.
    fn strategics(&mut self, at: Pos, rings: &[Vec<Pos>; 5]) {
        let mut reached = vec![at];
        let walkable: [Vec<Pos>; 3] = std::array::from_fn(|i| {
            reached = rings[i]
                .iter()
                .copied()
                .filter(|p| {
                    let tile = &self.map.tiles[p];
                    !self.rules.is_water(tile)
                        && self.rules.is_passable(tile)
                        && self
                            .map
                            .neighbors(*p)
                            .into_iter()
                            .any(|n| reached.contains(&n))
                })
                .collect();
            reached.clone()
        });
        for kind in ["horses", "iron"] {
            let resource = Name::new(kind);
            if self.has(&walkable[..2], resource) {
                continue;
            }
            let order = shuffled(self.rng, &[&walkable[0], &walkable[1]]);
            if !order.iter().any(|ring| self.place(ring, resource))
                && !self.has(&walkable[2..], resource)
            {
                self.place(&walkable[2], resource);
            }
        }
        for kind in LATE {
            let resource = Name::new(kind);
            if !self.has(rings, resource) && !self.place(&rings[3], resource) {
                self.place(&rings[4], resource);
            }
        }
    }

    fn has(&self, rings: &[Vec<Pos>], resource: Name) -> bool {
        rings
            .iter()
            .flatten()
            .any(|p| self.map.tiles[p].resource == Some(resource))
    }

    /// Prefer empty land, then low-yield features. Keep improvements,
    /// wonders, other resources and all terrain intact.
    fn place(&mut self, ring: &[Pos], resource: Name) -> bool {
        let mut candidate = None;
        for pos in shuffled(self.rng, ring) {
            let tile = &self.map.tiles[&pos];
            if self.rules.is_water(tile)
                || tile.improvement.is_some()
                || self.sites.contains(&pos)
                || !can_have(self.map, self.rules, pos, resource)
            {
                continue;
            }
            if tile.feature.is_none() {
                candidate = Some(pos);
                break;
            }
            let output = self.rules.tile_yields(tile);
            let minimum = if tile.terrain == "tundra" { 3.0 } else { 4.0 };
            if candidate.is_none() && output.food + output.production < minimum {
                candidate = Some(pos);
            }
        }
        if let Some(pos) = candidate {
            self.map.tiles.get_mut(&pos).unwrap().resource = Some(resource);
        }
        candidate.is_some()
    }
}

/// BBM's IsSameTerrainCategory allows a move between grass and plains
/// or between tundra and snow, but keeps desert resources in the desert.
fn climate(terrain: Name) -> Name {
    match terrain.as_str() {
        "grassland" => crate::name!("plains"),
        "snow" => crate::name!("tundra"),
        _ => terrain,
    }
}
