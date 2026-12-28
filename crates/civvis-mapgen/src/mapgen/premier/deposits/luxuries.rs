//! BBM 1.40.1, CheckLuxThreshold in BBM_SpawnBalancing.lua and the
//! per-continent LuxTable in BBM_MapUtils.lua.

use super::{shuffled, Name, Pos, Rules, Start, WorldMap};
use std::collections::BTreeMap;

type Pools = BTreeMap<usize, Vec<Name>>;

/// Capture each continent's original list before moving any resources.
/// Lakes have a continent ID but their resources belong to the water.
pub(super) fn land_pools(map: &WorldMap, rules: &Rules) -> Pools {
    let mut pools = Pools::new();
    for tile in map.tiles.values() {
        let (Some(continent), Some(kind)) = (tile.continent, tile.resource) else {
            continue;
        };
        if rules.resources[kind].class == "luxury" && !rules.is_water(tile) {
            let list = pools.entry(continent).or_default();
            if !list.contains(&kind) {
                list.push(kind);
            }
        }
    }
    pools
}

impl Start<'_> {
    pub(super) fn balance_luxuries(&mut self, at: Pos, pools: &Pools) {
        let (mut inner, mut outer) = (0, 0);
        for radius in 1..=6 {
            for pos in self.map.ring(at, radius) {
                let tile = &self.map.tiles[&pos];
                let Some(kind) = tile.resource else {
                    continue;
                };
                if self.rules.resources[kind].class != "luxury" {
                    continue;
                }
                let excess = if radius <= 3 {
                    inner += 1;
                    inner > 3
                } else {
                    outer += 1;
                    outer > 7
                };
                // ApplyMinimalCoastalTiles tags the second-ring turtle reef.
                let tagged =
                    radius == 2
                        && kind == "turtles"
                        && tile.feature.as_deref() == Some("reef")
                        && self.map.neighbors(at).into_iter().any(|n| {
                            matches!(self.map.tiles[&n].terrain.as_str(), "coast" | "ocean")
                        });
                if excess && !tagged && tile.improvement.is_none() {
                    self.map.tiles.get_mut(&pos).unwrap().resource = None;
                }
            }
        }
        while inner < 2 && self.add_luxury(at, pools) {
            inner += 1;
        }
    }

    /// Only rings two and three can receive additions. BBM chooses from
    /// the destination continent, which may differ from the capital's.
    fn add_luxury(&mut self, at: Pos, pools: &Pools) -> bool {
        for radius in shuffled(self.rng, &[2, 3]) {
            let order = shuffled(self.rng, &self.map.ring(at, radius));
            let (empty, featured): (Vec<_>, Vec<_>) = order
                .into_iter()
                .partition(|p| self.map.tiles[p].feature.is_none());
            for pos in empty.into_iter().chain(featured) {
                let tile = &self.map.tiles[&pos];
                if tile.resource.is_some() || self.rules.is_water(tile) {
                    continue;
                }
                let Some(kinds) = tile.continent.and_then(|id| pools.get(&id)) else {
                    continue;
                };
                for kind in shuffled(self.rng, kinds) {
                    // HexMap:CanHaveResource also requires Penguins on
                    // land to be coastal or next to a lake.
                    if kind == "p0k_penguins"
                        && !self
                            .map
                            .neighbors(pos)
                            .into_iter()
                            .any(|n| self.rules.is_water(&self.map.tiles[&n]))
                    {
                        continue;
                    }
                    if self.place(&[pos], kind) {
                        return true;
                    }
                }
            }
        }
        false
    }
}
