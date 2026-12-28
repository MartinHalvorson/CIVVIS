//! Appeal and national parks.
//!
//! A tile's appeal (`tile_appeal`), the rhombus of tiles a park covers and
//! the diamond it may be founded on, whether a site is valid, the sites open
//! to a Naturalist (`national_park_sites`, `national_park_site_at`), and the
//! parks established so far (`established_national_parks`).
//!
//! Moved verbatim out of the `impl Game` block in `game/city.rs`
//! (2026-11-05). Methods the rest of `city` calls are `pub(super)`;
//! methods that were `pub(super)` (all of `game`) are
//! `pub(in crate::game)`, the same reach; the code is otherwise unchanged.

use super::*;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
struct ParkNames {
    mountain: Name,
    coast: Name,
    lake: Name,
    forest: Name,
    jungle: Name,
    marsh: Name,
    floodplains: [Name; 3],
    appeal: Name,
    rainforest_marsh_adjacent_appeal: Name,
    empire_appeal: Name,
    city_appeal: Name,
}

impl ParkNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<ParkNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            mountain: crate::name!("mountain"),
            coast: crate::name!("coast"),
            lake: crate::name!("lake"),
            forest: crate::name!("forest"),
            jungle: crate::name!("jungle"),
            marsh: crate::name!("marsh"),
            floodplains: [
                crate::name!("floodplains"),
                crate::name!("grassland_floodplains"),
                crate::name!("plains_floodplains"),
            ],
            appeal: crate::name!("appeal"),
            rainforest_marsh_adjacent_appeal: crate::name!("rainforest_marsh_adjacent_appeal"),
            empire_appeal: crate::name!("empire_appeal"),
            city_appeal: crate::name!("city_appeal"),
        })
    }
}

/// Appeal of every tile of a Natural Wonder, land or water, before what its
/// owner adds. Read from the game's own `GetAppeal` (2026-12-24, 40 games).
const NATURAL_WONDER_APPEAL: i32 = 5;
/// The same for a Mountain, a volcano included.
const MOUNTAIN_APPEAL: i32 = 4;

/// A tile whose Appeal does not come from its neighbours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SetAppeal {
    /// A Natural Wonder or a Mountain: this much, plus what the empire and the
    /// city add to every tile (the Eiffel Tower, a Great Engineer).
    Base(i32),
    /// Water has none, whoever owns it and whatever they built.
    None,
}

/// Whether nobody improved this tile. A National Park, an improvement here, is
/// none in the game: its tiles read no improvement.
#[inline]
pub(in crate::game) fn is_unimproved(tile: &crate::world::Tile) -> bool {
    tile.improvement
        .is_none_or(|improvement| improvement == crate::name!("national_park"))
}

impl Game {
    /// What the ground itself says of a tile's Appeal, if it says anything.
    /// All other land is judged by its neighbours.
    #[inline]
    fn set_appeal(&self, tile: &crate::world::Tile, names: &ParkNames) -> Option<SetAppeal> {
        let natural_wonder = tile.feature.is_some_and(|feature| {
            self.rules
                .features
                .get_interned(feature)
                .is_some_and(|spec| spec.natural_wonder)
        });
        if natural_wonder {
            Some(SetAppeal::Base(NATURAL_WONDER_APPEAL))
        } else if tile.terrain == names.mountain {
            Some(SetAppeal::Base(MOUNTAIN_APPEAL))
        } else if self.rules.is_water(tile) {
            Some(SetAppeal::None)
        } else {
            None
        }
    }

    /// Gathering Storm appeal of a tile from adjacent terrain, features,
    /// improvements, wonders, and districts. River appeal belongs to the
    /// evaluated tile itself; the other modifiers come from its neighbors.
    /// A Natural Wonder, a Mountain and water do not look at them: see
    /// [`SetAppeal`].
    ///
    /// Appeal of a tile, memoized for the life of a [`Game::query_memo`] scope.
    ///
    /// The answer is a pure function of the tile, its six neighbours, and the
    /// owning city's wonders, districts, leader and Governor. As for
    /// [`Game::city_yields`], none can change during the read-only scope.
    /// Outside a scope this computes afresh on every read.
    pub fn tile_appeal(&self, position: Pos) -> i32 {
        self.memo
            .appeal
            .remembered(position, || self.tile_appeal_uncached(position))
    }

    /// An unowned tile has no city, governor or empire modifiers. On a
    /// full-map pass one adjacent tile can contribute to six such readings.
    /// Compute that contribution once for this one immutable query scope.
    pub(in crate::game) fn prepare_unowned_appeal(&self) {
        if !self.observed_appeal.is_empty() {
            return;
        }
        let Some(mut cache) = self.memo.appeal.entries() else {
            return;
        };
        if !cache.is_empty() {
            return;
        }
        let names = ParkNames::get();
        let tiles = self.map.tiles.values().as_slice();
        let edge: Vec<i32> = tiles
            .iter()
            .map(|tile| self.add_neighbor_appeal(0, tile, None, 0, 0, names))
            .collect();
        cache.reserve(tiles.len());
        for (index, tile) in tiles.iter().enumerate() {
            if tile.owner_city.is_some() {
                continue;
            }
            match self.set_appeal(tile, names) {
                Some(SetAppeal::Base(appeal)) => {
                    cache.insert(tile.pos, appeal);
                    continue;
                }
                Some(SetAppeal::None) => {
                    cache.insert(tile.pos, 0);
                    continue;
                }
                None => {}
            }
            let mut appeal = i32::from(tile.has_river()) - i32::from(tile.pillaged);
            for &ni in self.map.neighbor_indices(index).as_slice() {
                appeal += edge[ni as usize];
            }
            cache.insert(tile.pos, appeal);
        }
    }

    #[inline]
    fn add_neighbor_appeal(
        &self,
        mut appeal: i32,
        adjacent: &crate::world::Tile,
        owner_city_id: Option<u32>,
        city_gov_appeal: i32,
        biosphere: i32,
        names: &ParkNames,
    ) -> i32 {
        if adjacent.terrain == names.mountain
            || adjacent.terrain == names.coast
            || adjacent.terrain == names.lake
        {
            appeal += 1;
        }
        // Features.Appeal, read rather than listed: Woods and an Oasis are
        // +1, Rainforest, Marsh and Floodplains -1, and a natural wonder is
        // +2 -- except the Cliffs of Dover and Uluru, which are +4.
        if let Some(feature) = adjacent.feature {
            if let Some(spec) = self.rules.features.get_interned(feature) {
                appeal += spec.appeal.round() as i32;
            }
            if city_gov_appeal != 0
                && adjacent.owner_city == owner_city_id
                && is_unimproved(adjacent)
            {
                appeal += city_gov_appeal;
            }
            if biosphere != 0 && (feature == names.jungle || feature == names.marsh) {
                appeal += biosphere;
            }
            if feature == names.jungle {
                appeal += self.amazon_appeal(adjacent);
            } else if names.floodplains.contains(&feature) {
                appeal += self.ptolemaic_appeal(adjacent);
            }
        }

        if adjacent.wonder.is_some() {
            appeal += 1;
        }
        // Pillage takes 1 and leaves what stands there its own.
        if adjacent.pillaged {
            appeal -= 1;
        }
        if let Some(improvement) = adjacent.improvement {
            if let Some(spec) = self.rules.improvements.get_interned(improvement) {
                if !spec.effects.is_empty() {
                    if let Some(&v) = spec.effects.get("adjacent_appeal") {
                        appeal += v as i32;
                    }
                }
            }
        }
        if let Some(district) = adjacent.district {
            if let Some(spec) = self.rules.districts.get_interned(district) {
                appeal += spec.appeal.round() as i32;
            }
        }
        appeal
    }

    pub(in crate::game) fn tile_appeal_uncached(&self, position: Pos) -> i32 {
        // The host's own count where the export carried one. The derivation
        // below reads the six neighbours the board can see; the host's
        // reads the ones it has, fog included, plus every modifier the model
        // does not carry.
        if !self.observed_appeal.is_empty() {
            if let Some(appeal) = self.observed_appeal.get(&position) {
                return *appeal;
            }
        }
        let Some(index) = self.map.tiles.index_of(position) else {
            return 0;
        };
        let tiles = self.map.tiles.values().as_slice();
        let tile = &tiles[index];
        let names = ParkNames::get();
        let set = self.set_appeal(tile, names);
        if set == Some(SetAppeal::None) {
            return 0;
        }
        let owner_city_id = tile.owner_city;
        let owner_city = owner_city_id.and_then(|city_id| self.cities.get(&city_id));
        let (biosphere, empire_appeal, city_gov_appeal) = if let Some(city) = owner_city {
            let owner = city.owner;
            let (bio, emp) = if self.cities.player_has_any_wonder(owner) {
                (
                    self.empire_wonder_effect(owner, names.rainforest_marsh_adjacent_appeal) as i32,
                    self.empire_wonder_effect(owner, names.empire_appeal) as i32,
                )
            } else {
                (0, 0)
            };
            let gov = if !self.players[owner].governor_roster.is_empty() {
                self.governor_effect(owner, city.id, names.appeal) as i32
            } else {
                0
            };
            (bio, emp, gov)
        } else {
            (0, 0, 0)
        };
        let mut appeal = empire_appeal;
        if let Some(SetAppeal::Base(base)) = set {
            appeal += base;
        } else {
            // Pillage takes 1 from the tile itself as it does from each beside it.
            appeal += i32::from(tile.has_river()) - i32::from(tile.pillaged);
            for &ni in self.map.neighbor_indices(index).as_slice() {
                appeal = self.add_neighbor_appeal(
                    appeal,
                    &tiles[ni as usize],
                    owner_city_id,
                    city_gov_appeal,
                    biosphere,
                    names,
                );
            }
        }
        if let Some(city) = owner_city {
            appeal += i32::from(city.keepsakes.appeal);
            // BBG_LAUTARO_ENCAMPMENT_APPEAL_MODIFIER applies to the whole
            // city, even plots far from the Encampment.
            if self.base_ruleset.uses_bbg()
                && self.led_by_default(city.owner, "Mapuche", "LEADER_LAUTARO")
                && self.city_has_active_district_family(city, crate::name!("encampment"))
            {
                appeal += 1;
            }
            // Old-growth Woods, once their owner knows Conservation.
            if tile.feature == Some(names.forest)
                && !tile.second_growth
                && self.knows_how_to_plant_woods(city.owner)
            {
                appeal += 1;
            }
            if !city.wonders.is_empty() {
                for wonder in city.wonders.keys() {
                    let effects = &self.rules.wonders[wonder].effects;
                    if !effects.is_empty() {
                        if let Some(v) = effects.get_name(names.city_appeal) {
                            appeal += v as i32;
                        }
                    }
                }
            }
        }
        appeal
    }

    /// The four tiles of a park on a globe: a tile, two of its neighbours that
    /// also touch each other, and the tile opposite. The pair is taken at a
    /// fixed place in the tile's own ring so that one tile names one park.
    pub(in crate::game) fn park_rhombus(&self, top: Pos) -> Option<[Pos; 4]> {
        let ring = self.nbrs(top);
        if ring.len() < 6 {
            return None;
        }
        let (left, right) = (ring[4], ring[5]);
        let far = self
            .nbrs(left)
            .into_iter()
            .find(|pos| *pos != top && self.nbrs(right).contains(pos))?;
        Some([top, left, right, far])
    }

    pub(in crate::game) fn national_park_diamond(&self, top: Pos) -> Option<[Pos; 4]> {
        // A park is a rhombus: a tile, two neighbours that touch each other,
        // and the tile those two share on the far side. On a flat map that is
        // a fixed set of coordinate offsets; on a globe the same shape is
        // built from the tile's own ring of neighbours, which is the only
        // definition that survives a world with no fixed compass.
        let positions = match self.map.sphere() {
            Some(_) => self.park_rhombus(top)?,
            None => [
                top,
                (top.0 - 1, top.1 + 1),
                (top.0, top.1 + 1),
                (top.0 - 1, top.1 + 2),
            ]
            .map(|position| hex::canon(position, self.map.width)),
        };
        let distinct = positions[0] != positions[1]
            && positions[0] != positions[2]
            && positions[0] != positions[3]
            && positions[1] != positions[2]
            && positions[1] != positions[3]
            && positions[2] != positions[3];
        (distinct
            && positions
                .iter()
                .all(|position| self.map.tiles.index_of(*position).is_some()))
        .then_some(positions)
    }

    pub(in crate::game) fn valid_national_park_site(
        &self,
        pid: usize,
        positions: &[Pos; 4],
    ) -> bool {
        let tiles_slice = self.map.tiles.values().as_slice();
        if tiles_slice.is_empty() {
            return false;
        }
        let mut tiles = [&tiles_slice[0]; 4];
        for (slot, &pos) in tiles.iter_mut().zip(positions.iter()) {
            let Some(idx) = self.map.tiles.index_of(pos) else {
                return false;
            };
            *slot = &tiles_slice[idx];
        }
        let Some(city_id) = tiles[0].owner_city else {
            return false;
        };
        if !self
            .cities
            .get(&city_id)
            .is_some_and(|city| city.owner == pid)
        {
            return false;
        }
        let mut any_passable = false;
        for (&pos, &tile) in positions.iter().zip(tiles.iter()) {
            if tile.owner_city != Some(city_id)
                || tile.flooded
                || tile.submerged
                || tile.improvement.is_some()
                || tile.district.is_some()
                || tile.is_a_building_site()
                || tile.wonder.is_some()
                || self.city_at(pos).is_some()
            {
                return false;
            }
            if !any_passable && self.rules.is_passable(tile) {
                any_passable = true;
            }
        }
        if !any_passable {
            return false;
        }
        let mountain = ParkNames::get().mountain;
        for (&pos, &tile) in positions.iter().zip(tiles.iter()) {
            if tile.terrain == mountain {
                continue;
            }
            let natural_wonder = tile.feature.is_some_and(|feature| {
                self.rules
                    .features
                    .get_interned(feature)
                    .is_some_and(|spec| spec.natural_wonder)
            });
            if natural_wonder || self.tile_appeal(pos) >= 2 {
                continue;
            }
            return false;
        }
        true
    }

    pub fn national_park_sites(&self, pid: usize) -> Vec<[Pos; 4]> {
        if self.tree_effect(pid, "national_parks") <= 0.0 {
            return Vec::new();
        }
        let mut own_stack = [0u32; 32];
        let mut own_len = 0usize;
        let mut own_heap: Vec<u32> = Vec::new();
        self.cities.with_ids_for_owner(pid, |cids| {
            if cids.len() <= own_stack.len() {
                own_stack[..cids.len()].copy_from_slice(cids);
                own_len = cids.len();
            } else {
                own_heap.extend_from_slice(cids);
            }
        });
        let own_cids: &[u32] = if own_heap.is_empty() {
            &own_stack[..own_len]
        } else {
            &own_heap
        };
        if own_cids.is_empty() {
            return Vec::new();
        }
        // ⭐ THE OWNER BEFORE THE SHAPE. A site is valid only when its first
        // tile belongs to one of `pid`'s cities and passes the tile-level
        // exclusions checked by `valid_national_park_site`. Scanning
        // `self.map.tiles.values()` directly avoids per-tile map lookups and
        // `cities.get` calls on foreign or unowned tiles.
        let globe = self.map.sphere().is_some();
        let width = self.map.width;
        let mut sites: Vec<[Pos; 4]> = Vec::new();
        for tile in self.map.tiles.values() {
            let top = tile.pos;
            let first_tile = if globe {
                tile
            } else {
                let first = hex::canon(top, width);
                if first == top {
                    tile
                } else {
                    let Some(t) = self.map.tiles.get(&first) else {
                        continue;
                    };
                    t
                }
            };
            let Some(cid) = first_tile.owner_city else {
                continue;
            };
            if !own_cids.contains(&cid)
                || first_tile.flooded
                || first_tile.submerged
                || first_tile.improvement.is_some()
                || first_tile.district.is_some()
                || first_tile.is_a_building_site()
                || first_tile.wonder.is_some()
            {
                continue;
            }
            if let Some(positions) = self.national_park_diamond(top) {
                if self.valid_national_park_site(pid, &positions) {
                    sites.push(positions);
                }
            }
        }
        sites.sort();
        sites.dedup();
        sites
    }

    pub(in crate::game) fn national_park_site_at(
        &self,
        pid: usize,
        position: Pos,
    ) -> Option<[Pos; 4]> {
        let possible_tops = [
            position,
            (position.0 + 1, position.1 - 1),
            (position.0, position.1 - 1),
            (position.0 + 1, position.1 - 2),
        ];
        possible_tops
            .into_iter()
            .filter_map(|top| self.national_park_diamond(top))
            .filter(|positions| self.valid_national_park_site(pid, positions))
            .max_by_key(|positions| {
                (
                    positions
                        .iter()
                        .map(|position| self.tile_appeal(*position).max(0))
                        .sum::<i32>(),
                    std::cmp::Reverse(*positions),
                )
            })
    }

    pub(in crate::game) fn established_national_parks(&self, pid: usize) -> Vec<(u32, [Pos; 4])> {
        self.memo
            .national_parks
            .remembered(pid, || self.established_national_parks_uncached(pid))
    }

    pub(in crate::game) fn established_national_parks_uncached(
        &self,
        pid: usize,
    ) -> Vec<(u32, [Pos; 4])> {
        // Every established park has four owned tiles carrying the
        // `national_park` improvement. Derive the small set of possible tops
        // from those tiles instead of probing every tile on the map whenever
        // a city asks for its Amenities.
        let national_park = crate::name!("national_park");
        let mut candidate_tops: BTreeSet<Pos> = BTreeSet::new();
        let tiles = self.map.tiles.values().as_slice();
        self.cities.with_ids_for_owner(pid, |cids| {
            for &cid in cids {
                let city = &self.cities[&cid];
                for &position in &city.owned_tiles {
                    let Some(index) = self.map.tiles.index_of(position) else {
                        continue;
                    };
                    if tiles[index].improvement != Some(national_park) {
                        continue;
                    }
                    match self.map.sphere() {
                        // Any tile of a rhombus lies within two steps of its top.
                        Some(_) => {
                            self.map.for_each_disk(position, 2, |top| {
                                candidate_tops.insert(top);
                            });
                        }
                        None => {
                            for top in [
                                position,
                                (position.0 + 1, position.1 - 1),
                                (position.0, position.1 - 1),
                                (position.0 + 1, position.1 - 2),
                            ] {
                                candidate_tops.insert(hex::canon(top, self.map.width));
                            }
                        }
                    }
                }
            }
        });
        if candidate_tops.is_empty() {
            return Vec::new();
        }
        let mut parks = Vec::new();
        let mut used = BTreeSet::new();
        for top in candidate_tops {
            let Some(positions) = self.national_park_diamond(top) else {
                continue;
            };
            let Some(city_id) = self.map.tiles[&positions[0]].owner_city else {
                continue;
            };
            if self
                .cities
                .get(&city_id)
                .is_some_and(|city| city.owner == pid)
                && positions.iter().all(|position| {
                    let tile = &self.map.tiles[position];
                    tile.owner_city == Some(city_id)
                        && tile.improvement.as_deref() == Some("national_park")
                })
                && positions.iter().all(|position| !used.contains(position))
            {
                used.extend(positions);
                parks.push((city_id, positions));
            }
        }
        parks.sort();
        parks.dedup();
        parks
    }
}

#[cfg(test)]
mod site_scan_tests;

#[cfg(test)]
mod observation_tests;

#[cfg(test)]
mod appeal_tests;
