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
    jungle: Name,
    marsh: Name,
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
            jungle: crate::name!("jungle"),
            marsh: crate::name!("marsh"),
            appeal: crate::name!("appeal"),
            rainforest_marsh_adjacent_appeal: crate::name!("rainforest_marsh_adjacent_appeal"),
            empire_appeal: crate::name!("empire_appeal"),
            city_appeal: crate::name!("city_appeal"),
        })
    }
}

impl Game {
    /// Gathering Storm appeal of a tile from adjacent terrain, features,
    /// improvements, wonders, and districts. River appeal belongs to the
    /// evaluated tile itself; the other modifiers come from its neighbors.
    /// Appeal of a tile, memoized for the life of a [`Game::query_memo`] scope.
    ///
    /// The answer is a pure function of the tile, its six neighbours, and the
    /// owning city's wonders and Governor -- none of which a read-only scope
    /// changes, which is the same contract [`Game::city_yields`] is cached
    /// under. Outside a scope this computes as it always did, so a caller that
    /// is mutating between reads cannot see a stale figure.
    pub fn tile_appeal(&self, position: Pos) -> i32 {
        crate::game::remembered(&self.query_memo.appeal, position, || {
            self.tile_appeal_uncached(position)
        })
    }

    /// An unowned tile has no city, governor or empire modifiers. On a
    /// full-map pass one adjacent tile can contribute to six such readings.
    /// Compute that contribution once for this one immutable query scope.
    pub(super) fn prepare_unowned_appeal(&self) {
        if !self.observed_appeal.is_empty() {
            return;
        }
        let mut memo = self.query_memo.appeal.borrow_mut();
        let Some(cache) = memo.as_mut() else {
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
            let mut appeal = i32::from(tile.has_river());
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
                && adjacent.improvement.is_none()
            {
                appeal += city_gov_appeal;
            }
            if biosphere != 0 && (feature == names.jungle || feature == names.marsh) {
                appeal += biosphere;
            }
        }

        if adjacent.wonder.is_some() {
            appeal += 1;
        }
        if adjacent.pillaged {
            appeal -= 1;
        } else if let Some(improvement) = adjacent.improvement {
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
        let mut appeal = i32::from(tile.has_river()) + empire_appeal;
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
        if let Some(city) = owner_city {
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
        let mut sorted = positions;
        sorted.sort_unstable();
        let distinct = sorted.windows(2).all(|pair| pair[0] != pair[1]);
        (distinct
            && positions
                .iter()
                .all(|position| self.map.tiles.contains_key(position)))
        .then_some(positions)
    }

    pub(in crate::game) fn valid_national_park_site(
        &self,
        pid: usize,
        positions: &[Pos; 4],
    ) -> bool {
        let Some(city_id) = self.map.tiles[&positions[0]].owner_city else {
            return false;
        };
        self.cities
            .get(&city_id)
            .is_some_and(|city| city.owner == pid)
            && positions.iter().all(|position| {
                let tile = &self.map.tiles[position];
                let natural_wonder = tile.feature.as_ref().is_some_and(|feature| {
                    self.rules
                        .features
                        .get(feature.as_str())
                        .is_some_and(|feature| feature.natural_wonder)
                });
                tile.owner_city == Some(city_id)
                    && !tile.flooded
                    && !tile.submerged
                    && tile.improvement.is_none()
                    && tile.district.is_none()
                    && tile.district_foundation.is_none()
                    && tile.wonder.is_none()
                    && self.city_at(*position).is_none()
                    && (tile.terrain == "mountain"
                        || natural_wonder
                        || self.tile_appeal(*position) >= 2)
            })
            && positions
                .iter()
                .any(|position| self.rules.is_passable(&self.map.tiles[position]))
    }

    pub fn national_park_sites(&self, pid: usize) -> Vec<[Pos; 4]> {
        if self.tree_effect(pid, "national_parks") <= 0.0 {
            return Vec::new();
        }
        // ⭐ THE OWNER BEFORE THE SHAPE. A site is valid only when its first
        // tile belongs to one of `pid`'s cities: it is the first thing
        // `valid_national_park_site` asks. That first tile is the rhombus's
        // top (canonical on a flat map, the tile itself on a globe), so it is
        // known without building the rhombus, which on a globe walks three
        // neighbour rings. Most of the map is nobody's or someone else's, and
        // this sweep ran over every tile for every Culture plan.
        let globe = self.map.sphere().is_some();
        let width = self.map.width;
        let mut sites: Vec<[Pos; 4]> = self
            .map
            .tiles
            .keys()
            .copied()
            .filter(|top| {
                let first = if globe { *top } else { hex::canon(*top, width) };
                self.map
                    .tiles
                    .get(&first)
                    .and_then(|tile| tile.owner_city)
                    .and_then(|city| self.cities.get(&city))
                    .is_some_and(|city| city.owner == pid)
            })
            .filter_map(|top| self.national_park_diamond(top))
            .filter(|positions| self.valid_national_park_site(pid, positions))
            .collect();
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
        crate::game::remembered(&self.query_memo.national_parks, pid, || {
            self.established_national_parks_uncached(pid)
        })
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
        for city in self.cities.values() {
            if city.owner != pid {
                continue;
            }
            for &position in &city.owned_tiles {
                let Some(index) = self.map.tiles.index_of(position) else {
                    continue;
                };
                if tiles[index].improvement != Some(national_park) {
                    continue;
                }
                match self.map.sphere() {
                    // Any tile of a rhombus lies within two steps of its top.
                    Some(_) => candidate_tops.extend(self.wdisk(position, 2)),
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
