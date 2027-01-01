//! The ground Better Balanced Maps lays on a Pangaea, as the filmed series
//! plays it ([`MapGround::League`]).
//!
//! The pass over the whole map and the work round each start follow BBM's
//! `BreakMountainClumps`, `BalanceMap`, `RemoveRing1MountainsOnRiver`,
//! `TerraformRing6Deserts`, `GaranteedStandardHighFoodInnerRing`,
//! `ApplyMinimalLandTiles` and `HillsMinimumCheck` (`BBM_MapUtils.lua`,
//! `BBM_SpawnBalancing.lua`). Not followed: moving a resource out of the way,
//! the work on coastal starts, and `BalanceToMean`, which evens the seats out
//! about their own mean. Start resources are [`super::balance_premier_resources`].

use std::collections::{BTreeMap, BTreeSet};

use super::resources::{can_have, shuffled};
use super::shipped::Grid;
use crate::name::Name;
use crate::rng::Rng;
use crate::rules::Rules;
use crate::shared_sort::SharedSort;
use crate::world::{Tile, WorldMap};
use crate::Pos;

#[cfg(test)]
mod tests;

/// Which script's ground a Pangaea is laid with.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MapGround {
    /// The game's own `Pangaea.lua`.
    #[default]
    Shipped,
    /// BBM's `pangaea.lua` with Classic ridges and mountain clumps broken.
    League,
}

/// Reads which of a plot's six neighbours are Mountains.
type Walled = fn(&[bool; 6]) -> bool;

/// `BreakMountainClumps`: a Mountain walled in by four others, in the middle
/// of a straight chain, or in a tight triangle becomes Hills. Volcanoes stay.
pub(super) fn break_clumps(wm: &mut WorldMap, mountain_terrain: &mut BTreeMap<Pos, Name>) {
    let tests: [(usize, Walled); 3] = [
        (3, |m| m.iter().filter(|&&is| is).count() >= 4),
        (2, |m| (0..3).any(|d| m[d] && m[d + 3])),
        (5, |m| (0..6).any(|d| m[d] && m[(d + 1) % 6])),
    ];
    let mut order: Vec<Pos> = mountain_terrain.keys().copied().collect();
    order.sort_by_key_shared(|&pos| {
        let (col, row) = crate::hex::axial_to_offset(pos.0, pos.1);
        (row, col)
    });
    for (passes, walled) in tests {
        for _ in 0..passes {
            for &pos in &order {
                let tile = &wm.tiles[&pos];
                if tile.terrain != "mountain" || tile.feature.is_some() {
                    continue;
                }
                let round = crate::hex::DIRS.map(|(dq, dr)| {
                    wm.tiles
                        .get(&wm.folded((pos.0 + dq, pos.1 + dr)))
                        .is_some_and(|tile| tile.terrain == "mountain")
                });
                if walled(&round) {
                    lower(wm, mountain_terrain, pos);
                }
            }
        }
    }
}

fn lower(wm: &mut WorldMap, mountain_terrain: &mut BTreeMap<Pos, Name>, pos: Pos) {
    let tile = wm.tiles.get_mut(&pos).unwrap();
    tile.terrain = mountain_terrain
        .remove(&pos)
        .unwrap_or_else(|| Name::new("grassland"));
    tile.hills = true;
}

/// `AddVolcanos` under Classic ridges: one peak of the script's own table in
/// eleven, away from the sea, until there are enough.
pub(super) fn add_volcanoes(
    wm: &mut WorldMap,
    mountain_terrain: &mut BTreeMap<Pos, Name>,
    peaks: &BTreeMap<Pos, Name>,
    wanted: f64,
    rng: &mut Rng,
) {
    let mut placed = 0;
    for &pos in peaks.keys() {
        let taken = rng.below(100) > 90 && f64::from(placed) < wanted;
        let inland = wm
            .neighbors(pos)
            .into_iter()
            .all(|near| wm.tiles[&near].terrain != "coast");
        if taken && inland {
            super::raise_mountain(wm, mountain_terrain, pos);
            wm.tiles.get_mut(&pos).unwrap().feature = Some(Name::new("volcano"));
            placed += 1;
        }
    }
}

/// BBM turns a coastline down unless its land lies in the middle of the map:
/// little of it within a twentieth of either edge, and the middle six tenths
/// of the columns mostly dry.
pub(super) fn lies_mid_map(grid: Grid, land: &[bool]) -> bool {
    let (w, h) = (grid.w, grid.h);
    let tenth = f64::from(w * h) / 10.0;
    let (mut edge, mut water) = (0, [0; 10]);
    for (index, &dry) in land.iter().enumerate() {
        let (x, y) = (index as i32 % w, index as i32 / w);
        if dry {
            edge += i32::from(20 * x < w || 20 * x > 19 * w);
        } else if 10 * y > h && 10 * y < 9 * h {
            water[(10 * x / w) as usize] += 1;
        }
    }
    f64::from(edge) < 0.15 * tenth
        && (3..=6).all(|i| f64::from(water[i]) <= 0.16 * tenth)
        && [2, 7].iter().all(|&i| f64::from(water[i]) <= 0.4 * tenth)
}

/// The work BBM does once every major has its plot: the whole map first, then
/// each start in turn. `desert` holds the seats whose own bias is for Desert.
pub fn settle_league_ground(
    map: &mut WorldMap,
    rules: &Rules,
    sites: &[Pos],
    desert: &BTreeSet<Pos>,
    seed: u64,
) {
    let mut ground = Ground {
        map,
        rules,
        rng: &mut Rng::new(seed),
        kept: sites.iter().copied().collect(),
    };
    ground.balance_map();
    let (hills, land) = ground.hills_of(ground.map.tiles.keys().copied());
    let share = hills as f64 / land.max(1) as f64;
    for &at in sites {
        if !rules.is_water(&ground.map.tiles[&at]) {
            ground.settle(at, desert.contains(&at), share);
        }
    }
}

struct Ground<'a> {
    map: &'a mut WorldMap,
    rules: &'a Rules,
    rng: &'a mut Rng,
    /// Plots no later step may change: the starts and the tiles a start was
    /// promised (`SetTaggedAsMinimum`).
    kept: BTreeSet<Pos>,
}

fn wooded(tile: &Tile) -> bool {
    tile.feature
        .is_some_and(|feature| matches!(feature.as_str(), "forest" | "jungle"))
}

fn flooded(tile: &Tile) -> bool {
    tile.feature
        .is_some_and(|feature| feature.as_str().contains("floodplains"))
}

fn green(tile: &Tile) -> bool {
    matches!(tile.terrain.as_str(), "grassland" | "plains")
}

impl Ground<'_> {
    fn open(&self, tile: &Tile) -> bool {
        !self.rules.is_water(tile) && tile.terrain != "mountain" && self.rules.is_passable(tile)
    }

    fn tile(&mut self, pos: Pos) -> &mut Tile {
        self.map.tiles.get_mut(&pos).unwrap()
    }

    fn hills_of(&self, plots: impl Iterator<Item = Pos>) -> (usize, usize) {
        let (mut hills, mut land) = (0, 0);
        for tile in plots.map(|pos| &self.map.tiles[&pos]) {
            if self.open(tile) {
                land += 1;
                hills += usize::from(tile.hills);
            }
        }
        (hills, land)
    }

    /// `BalanceMap` in a world that is not Old: Hills where none stand near,
    /// Woods where few do, and Hills beside Floodplains.
    fn balance_map(&mut self) {
        let land: Vec<Pos> = self
            .map
            .tiles
            .iter()
            .filter(|(_, tile)| self.open(tile) && tile.resource.is_none())
            .map(|(&pos, _)| pos)
            .collect();
        for pos in shuffled(self.rng, &land) {
            let tile = &self.map.tiles[&pos];
            let (bare, woods) = (tile.feature.is_none(), wooded(tile));
            if !bare && !woods {
                continue;
            }
            let (mut trees, mut floods, mut hills) = (0, 0, 0);
            for near in self.map.neighbors(pos) {
                let near = &self.map.tiles[&near];
                if wooded(near) {
                    trees += 1;
                } else if woods && flooded(near) {
                    floods += 1;
                } else if near.hills {
                    hills += 1;
                }
            }
            let mut raised = tile.hills;
            if !raised && hills == 0 && self.rng.below(100) < 15 {
                self.tile(pos).hills = true;
                raised = true;
            }
            let chance = [40, 15, 10, 5].get(trees).copied().unwrap_or(0);
            if bare && self.rng.below(100) < chance {
                self.plant(pos);
            }
            let chance = [0, 10, 50, 75].get(floods).copied().unwrap_or(90);
            if !raised && self.rng.below(100) < chance {
                self.tile(pos).hills = true;
            }
        }
    }

    /// Woods, where the feature's own row lets them stand.
    fn plant(&mut self, pos: Pos) {
        let tile = &self.map.tiles[&pos];
        if tile.feature.is_none() && (green(tile) || tile.terrain == "tundra") {
            self.tile(pos).feature = Some(Name::new("forest"));
        }
    }

    fn settle(&mut self, at: Pos, desert: bool, share: f64) {
        let rings: [Vec<Pos>; 6] = std::array::from_fn(|i| self.map.ring(at, i as i32 + 1));
        for &pos in &rings[0] {
            let tile = &self.map.tiles[&pos];
            let wet = tile.has_river() || self.beside_the_sea(pos);
            if tile.terrain == "mountain" && tile.feature.is_none() && wet {
                let tile = self.tile(pos);
                tile.terrain = Name::new("grassland");
                tile.hills = true;
            }
        }
        if !desert {
            self.green_the_desert(at);
            for (i, ring) in rings.iter().enumerate() {
                for &pos in ring {
                    if i < 2 || self.rng.below(100) <= 90 {
                        self.green_the_desert(pos);
                    }
                }
            }
        }
        self.promise_food(&rings);
        for (i, ring) in rings.iter().enumerate() {
            self.promise_land(ring, i);
        }
        self.promise_hills(&rings, share);
    }

    fn beside_the_sea(&self, pos: Pos) -> bool {
        let sea = |tile: &Tile| matches!(tile.terrain.as_str(), "coast" | "ocean");
        self.map
            .neighbors(pos)
            .into_iter()
            .any(|near| sea(&self.map.tiles[&near]))
    }

    /// `TerraformDesert`: half Plains, half Grassland, a third of it wooded.
    fn green_the_desert(&mut self, pos: Pos) {
        let plains = self.rng.below(100) <= 50;
        let trees = self.rng.below(100) <= 33;
        let tile = self.tile(pos);
        if tile.terrain != "desert" {
            return;
        }
        let flood = flooded(tile);
        tile.terrain = Name::new(if plains || flood {
            "plains"
        } else {
            "grassland"
        });
        match tile.feature {
            Some(_) if flood => tile.feature = Some(Name::new("plains_floodplains")),
            Some(feature) if feature == "oasis" => tile.feature = None,
            _ => {}
        }
        if tile.resource.is_some_and(|resource| resource == "silver") {
            tile.resource = None;
        }
        if trees && tile.feature.is_none() && tile.resource.is_none() {
            tile.feature = Some(Name::new("forest"));
        }
    }

    /// Food and Production of a plot with nothing built on it.
    fn worth(&self, pos: Pos) -> (i32, i32) {
        let yields = self.rules.tile_yields(&self.map.tiles[&pos]);
        (yields.food as i32, yields.production as i32)
    }

    fn free(&self, pos: Pos) -> bool {
        let tile = &self.map.tiles[&pos];
        self.open(tile) && !self.kept.contains(&pos) && tile.improvement.is_none()
    }

    /// One plot of 3 Food and 1 Production, or of 4 Food, in rings 1 and 2.
    fn promise_food(&mut self, rings: &[Vec<Pos>; 6]) {
        let rich = |(food, production): (i32, i32)| food == 4 || (food == 3 && production >= 1);
        let found = rings[..2]
            .iter()
            .flatten()
            .copied()
            .find(|&pos| !self.kept.contains(&pos) && rich(self.worth(pos)));
        if let Some(pos) = found {
            self.kept.insert(pos);
            return;
        }
        for ring in [&rings[1], &rings[0]] {
            for pos in shuffled(self.rng, ring) {
                let tile = &self.map.tiles[&pos];
                let bare = tile.feature.is_none() && tile.resource.is_none();
                if !self.free(pos) || !bare || !green(tile) {
                    continue;
                }
                let hills = tile.hills;
                let tile = self.tile(pos);
                tile.terrain = Name::new("grassland");
                if hills {
                    tile.resource = Some(Name::new("sheep"));
                } else {
                    tile.feature = Some(Name::new("marsh"));
                    tile.resource = Some(Name::new("rice"));
                }
                self.kept.insert(pos);
                return;
            }
        }
    }

    /// `ApplyMinimalLandTiles`: ring `i` of six holds so many plots worth four
    /// yields, and the first two of them so many worth 2 Food 2 Production.
    fn promise_land(&mut self, ring: &[Pos], i: usize) {
        let wanted = [2, 2, 4, 5, 6, 7][i];
        let twos = [1, 2].get(i).copied().unwrap_or(0);
        let good = |ground: &Self, pos: Pos| {
            let (food, production) = ground.worth(pos);
            ground.open(&ground.map.tiles[&pos]) && food + production >= 4
        };
        let mut have = ring.iter().filter(|&&pos| good(self, pos)).count();
        let mut even = ring
            .iter()
            .filter(|&&pos| self.worth(pos) == (2, 2))
            .count();
        for pos in shuffled(self.rng, ring) {
            if have >= wanted && even >= twos {
                break;
            }
            let was = good(self, pos);
            if (was && even >= twos) || !self.free(pos) {
                continue;
            }
            if self.make_two_and_two(pos) {
                have += usize::from(!was);
                even += 1;
            }
        }
        for &pos in ring {
            if i < 2 && self.worth(pos) == (2, 2) {
                self.kept.insert(pos);
            }
        }
    }

    /// `TerraformTo22Yields` on green ground that carries no luxury, no
    /// strategic resource and no river flats.
    fn make_two_and_two(&mut self, pos: Pos) -> bool {
        let tile = &self.map.tiles[&pos];
        let fixed = tile
            .resource
            .is_some_and(|resource| self.rules.resources[resource].class != "bonus")
            || tile
                .feature
                .is_some_and(|feature| !matches!(feature.as_str(), "forest" | "jungle" | "marsh"));
        if !green(tile) || fixed || self.worth(pos) == (2, 2) {
            return false;
        }
        let die = self.rng.below(100);
        let (terrain, hills, feature, resource) = match die {
            0..=10 => ("grassland", false, Some("forest"), Some("deer")),
            11..=25 => ("plains", true, None, Some("sheep")),
            26..=40 => ("grassland", true, None, Some("stone")),
            _ => ("grassland", true, Some("forest"), None),
        };
        let tile = self.tile(pos);
        tile.terrain = Name::new(terrain);
        tile.hills = hills;
        tile.feature = feature.map(Name::new);
        tile.resource = None;
        if let Some(resource) = resource.map(Name::new) {
            if can_have(self.map, self.rules, pos, resource) {
                self.tile(pos).resource = Some(resource);
            }
        }
        true
    }

    /// `HillsMinimumCheck`: within six tiles no start has a smaller share of
    /// Hills than the map has.
    fn promise_hills(&mut self, rings: &[Vec<Pos>; 6], share: f64) {
        let (hills, land) = self.hills_of(rings.iter().flatten().copied());
        let wanted = (share * land as f64).floor() as usize;
        let plots: Vec<Pos> = rings.iter().flatten().copied().collect();
        let mut short = wanted.saturating_sub(hills);
        for pos in shuffled(self.rng, &plots) {
            let tile = &self.map.tiles[&pos];
            let bare = tile.resource.is_none() && (tile.feature.is_none() || wooded(tile));
            if short > 0 && self.free(pos) && !tile.hills && bare {
                self.tile(pos).hills = true;
                short -= 1;
            }
        }
    }
}
