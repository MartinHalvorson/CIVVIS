//! Vision memo: the stamps and frames that let a player's vision be reused
//! instead of recomputed.
//!
//! Stamps say what a vision result depends on: the world roster
//! (`world_stamp`), the map's vision geometry, each unit's vision inputs,
//! spies, the diplomacy epoch, and the suzerain map
//! (`vision_input_stamp`, `vision_input_stamp_with_suzerains`). The memo
//! keys them (`vision_input_memo_key`), matches and stores them, and keeps
//! the vision frames built from them (`vision_frame`, `player_vision_frame`,
//! `store_vision_frame`, `matching_vision_frame`). The suzerain read memo
//! lives here too. `player_vision` and `sees`, which read the frames, stay
//! with the rest of the vision API.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! and `pub(crate)` methods are unchanged; the code is otherwise unchanged.

use super::*;
use crate::game::city_roster::CityVisionStamps;
use crate::shared_sort::SharedSort;

/// How far beyond its own reach a changed tile still drops a kept ray. A
/// globe's sight arc follows the nearest tiles of a great circle, which can
/// step one tile wide of the straight path; two more keeps clear of that.
pub(super) const RAY_KEEP_MARGIN: i32 = 2;

/// Past this many changed tiles the ray cache is dropped whole, as on any
/// other change: a wholesale write is rare, and checking every kept ray
/// against it would cost more than casting them again.
const RAY_KEEP_MAX_CHANGED: usize = 64;

pub(super) struct PrecomputedVisionKey {
    players_epoch: u64,
    cities_gen: u64,
    tiles_epoch: u64,
    key: VisionInputMemoKey,
    city_stamps: Option<Arc<CityVisionStamps>>,
}

const UNIT_SIGHT_SEED: u64 = 0x9E37_79B9_7F4A_7C15;

#[inline(always)]
fn mix2(a: u64, b: u64) -> u64 {
    let mut key = (UNIT_SIGHT_SEED ^ a).wrapping_mul(UNIT_SIGHT_SEED);
    key ^= key >> 29;
    key = (key ^ b).wrapping_mul(UNIT_SIGHT_SEED);
    key ^ (key >> 29)
}

#[inline(always)]
fn mix3(a: u64, b: u64, c: u64) -> u64 {
    mix2(mix2(a, b), c)
}

/// One unit's addend in its owner's sight stamp: what it is, where it
/// stands, where it patrols, and what it was promoted with. Avalanched
/// before it is summed; see [`super::vision_avalanche`].
#[inline]
fn unit_sight_key(
    id: u32,
    kind: u32,
    pos: Pos,
    patrol: Option<Pos>,
    promotions: impl Iterator<Item = u32>,
) -> u64 {
    let mut key = mix2(
        (u64::from(id) << 32) | u64::from(kind),
        (u64::from(pos.0 as u32) << 32) | u64::from(pos.1 as u32),
    );
    if let Some(patrol) = patrol {
        key = mix3(
            key,
            1,
            (u64::from(patrol.0 as u32) << 32) | u64::from(patrol.1 as u32),
        );
    }
    for promotion in promotions {
        key = mix3(key, 2, u64::from(promotion));
    }
    super::vision_avalanche(key)
}

impl Game {
    /// A number that changes whenever anything a sweep reads could have
    /// changed: the map itself, and the cities whose centers and Encampments
    /// look out over it.
    pub(super) fn world_stamp(&self) -> u64 {
        // Same roster walk as [`Self::vision_geometry_stamp`], and on the
        // hotter path of the two: `height_field()` asks for this, and
        // `player_can_see` builds a height field per question.  Every ask used
        // to rewalk every city and every district — allocating a `Vec` per
        // city on the way, because `&Districts` collects before it iterates —
        // so it reads the roster's own fold instead.
        vision_key(&[
            self.map.tiles.epoch(),
            self.turn as u64,
            self.cities.vision_geometry(),
        ])
    }

    /// Fold only map fields that a sight ray reads.  Roads, improvements,
    /// resources, and ownership can all open the map for writing without
    /// changing a ray; the tile epoch is therefore just the memo's invalidator
    /// rather than part of the resulting geometry stamp.
    ///
    /// Kept per tile and refolded only where the grid's write log says it was
    /// written; see [`MapGeometry`]. The stamp is only ever compared with
    /// another value of this function, so the per-tile sum in place of one
    /// running fold changes no answer.
    pub(super) fn map_vision_geometry_stamp(&self) -> u64 {
        let grid = &self.map.tiles;
        let (epoch, chain) = (grid.epoch(), grid.write_chain());
        if let Some(geometry) = self.vision_frames.map_geometry.borrow().as_ref() {
            if geometry.chain == chain
                && geometry.epoch == epoch
                && geometry.tiles.len() == grid.len()
            {
                return Self::map_geometry_stamp(geometry);
            }
        }
        let mut kept = self.vision_frames.map_geometry.borrow_mut();
        if let Some(geometry) = kept.as_mut() {
            if geometry.chain == chain
                && geometry.epoch == epoch
                && geometry.tiles.len() == grid.len()
            {
                return Self::map_geometry_stamp(geometry);
            }
            if geometry.tiles.len() == grid.len() {
                if let Some(written) = grid.single_writes_since_chain(geometry.chain) {
                    let tiles = grid.values().as_slice();
                    for &(_, _, pos_opt) in written {
                        let Some(position) = pos_opt else {
                            continue;
                        };
                        let Some(index) = grid.index_of(position) else {
                            continue;
                        };
                        let fresh = Self::tile_geometry_key(&tiles[index]);
                        let prev = geometry.tiles[index];
                        if fresh == prev {
                            continue;
                        }
                        let new_sum = geometry.sum.wrapping_sub(prev).wrapping_add(fresh);
                        geometry.sum = new_sum;
                        Arc::make_mut(&mut geometry.tiles)[index] = fresh;
                        geometry.note_change(new_sum, position);
                    }
                    geometry.epoch = epoch;
                    geometry.chain = chain;
                    return Self::map_geometry_stamp(geometry);
                }
            }
        }
        // Check a 24-slot MRU TLS cache before rehashing all ~4,000 tiles.
        // Fresh `player_decision_view` boards start with `vision_frames.map_geometry == None`
        // even when their `TileGrid` is unchanged or delta-patched from the prior view's
        // state. A 4-slot ring thrashed on every turn of a 6+ player game; 24 slots retain
        // the world grid plus every major/minor decision view across turns so delta updates
        // hit in O(writes) with zero heap allocation instead of rescanning the entire map.
        struct TlsMapGeometryEntry {
            state_id: u64,
            grid: crate::world::TileGridWeak,
            geometry: MapGeometry,
            stamp: u64,
        }
        thread_local! {
            static TLS_MAP_GEOMETRY: std::cell::RefCell<[Option<TlsMapGeometryEntry>; 24]> =
                const { std::cell::RefCell::new([const { None }; 24]) };
        }
        let state_id = grid.state_id();
        let tls_hit = TLS_MAP_GEOMETRY.with(|cell| {
            let mut slots = cell.borrow_mut();
            if let Some(pos) = slots.iter().position(|slot| {
                slot.as_ref().is_some_and(|e| {
                    e.state_id == state_id
                        && e.geometry.chain == chain
                        && e.geometry.epoch == epoch
                        && e.geometry.tiles.len() == grid.len()
                        && e.grid.matches(grid)
                })
            }) {
                if pos != 0 {
                    slots[..=pos].rotate_right(1);
                }
                return slots[0].as_ref().map(|e| (e.geometry.clone(), e.stamp));
            }
            if state_id != 0 {
                let mut found = None;
                for (pos, slot) in slots.iter().enumerate() {
                    if let Some(e) = slot.as_ref() {
                        if e.state_id != 0 && e.geometry.tiles.len() == grid.len() {
                            if let Some(written) = grid.single_writes_since_state(e.state_id) {
                                found = Some((pos, written));
                                break;
                            }
                        }
                    }
                }
                if let Some((pos, written)) = found {
                    let same_grid = slots[pos].as_ref().is_some_and(|e| e.grid.matches(grid));
                    let mut forked_geometry = if same_grid {
                        if pos != 0 {
                            slots[..=pos].rotate_right(1);
                        }
                        None
                    } else {
                        let e = slots[pos].as_ref().expect("matched TLS map geometry slot");
                        Some(e.geometry.clone())
                    };
                    let geometry = match forked_geometry.as_mut() {
                        Some(g) => g,
                        None => {
                            let entry = slots[0].as_mut().expect("matched TLS map geometry slot");
                            &mut entry.geometry
                        }
                    };
                    let tiles = grid.values().as_slice();
                    for &(_, _, pos_opt) in written {
                        let Some(position) = pos_opt else {
                            continue;
                        };
                        let Some(index) = grid.index_of(position) else {
                            continue;
                        };
                        let fresh = Self::tile_geometry_key(&tiles[index]);
                        let prev = geometry.tiles[index];
                        if fresh == prev {
                            continue;
                        }
                        let new_sum = geometry.sum.wrapping_sub(prev).wrapping_add(fresh);
                        geometry.sum = new_sum;
                        Arc::make_mut(&mut geometry.tiles)[index] = fresh;
                        geometry.note_change(new_sum, position);
                    }
                    geometry.epoch = epoch;
                    geometry.chain = chain;
                    let stamp = Self::map_geometry_stamp(geometry);
                    if let Some(geometry) = forked_geometry {
                        slots.rotate_right(1);
                        slots[0] = Some(TlsMapGeometryEntry {
                            state_id,
                            grid: grid.weak_token(),
                            geometry: geometry.clone(),
                            stamp,
                        });
                        return Some((geometry, stamp));
                    } else {
                        let entry = slots[0].as_mut().expect("matched TLS map geometry slot");
                        entry.state_id = state_id;
                        entry.grid = grid.weak_token();
                        entry.stamp = stamp;
                        return Some((entry.geometry.clone(), stamp));
                    }
                }
            }
            None
        });
        if let Some((geometry, stamp)) = tls_hit {
            *kept = Some(geometry);
            return stamp;
        }
        let tiles = grid.values().as_slice();
        let mut keys = Vec::with_capacity(tiles.len());
        let mut sum = 0u64;
        for tile in tiles {
            let key = Self::tile_geometry_key(tile);
            sum = sum.wrapping_add(key);
            keys.push(key);
        }
        let geometry = MapGeometry {
            epoch,
            chain,
            tiles: Arc::new(keys),
            sum,
            changes: Arc::default(),
            changes_base: sum,
        };
        let stamp = Self::map_geometry_stamp(&geometry);
        TLS_MAP_GEOMETRY.with(|cell| {
            let mut slots = cell.borrow_mut();
            slots.rotate_right(1);
            slots[0] = Some(TlsMapGeometryEntry {
                state_id,
                grid: grid.weak_token(),
                geometry: geometry.clone(),
                stamp,
            });
        });
        *kept = Some(geometry);
        stamp
    }

    /// One tile's sight fields, the terms [`Self::map_vision_geometry_stamp`]
    /// sums. The position is part of the key, so two tiles trading contents
    /// still move the sum.
    #[inline]
    fn tile_geometry_key(tile: &Tile) -> u64 {
        let district_and_owner = match tile.district {
            Some(district) => {
                (u64::from(district.id()) << 32) | u64::from(tile.owner_city.unwrap_or(u32::MAX))
            }
            None => (u64::from(u32::MAX) << 32) | u64::from(u32::MAX),
        };
        let flags =
            u64::from(tile.hills) | (u64::from(tile.district.is_some() && tile.pillaged) << 1);
        vision_key(&[
            (u64::from(tile.pos.0 as u32) << 32) | u64::from(tile.pos.1 as u32),
            (u64::from(tile.terrain.id()) << 32)
                | u64::from(tile.feature.map_or(u32::MAX, Name::id)),
            district_and_owner,
            flags,
        ])
    }

    fn map_geometry_stamp(geometry: &MapGeometry) -> u64 {
        vision_key(&[geometry.tiles.len() as u64, geometry.sum])
    }

    /// The part of [`Self::world_stamp`] that can alter a sight ray.  A turn
    /// boundary changes remembered-tile timestamps, but it does not change a
    /// unit's line of sight; keeping that clock out of this stamp is what lets
    /// the compact frame survive a turn when all sight sources stand still.
    pub(super) fn vision_geometry_stamp(&self) -> u64 {
        let map = self.map_vision_geometry_stamp();
        Self::compose_vision_geometry_stamp(map, &self.vision_geometry_rest())
    }

    /// Everything [`Self::vision_geometry_stamp`] folds besides the map's
    /// tiles, in the order it folds them.
    fn vision_geometry_rest(&self) -> [u64; 6] {
        self.vision_geometry_rest_with_city_geom(self.cities.vision_geometry())
    }

    fn vision_geometry_rest_with_city_geom(&self, city_geometry: u64) -> [u64; 6] {
        let topology = match self.map.topology {
            crate::world::Topology::Cylinder => 0,
            crate::world::Topology::Rectangle => 1,
            // Below every solid's stamp and above any frequency a globe has.
            crate::world::Topology::Mobius => 1 << 31,
            crate::world::Topology::Globe(frequency) => 2_u64.wrapping_add(frequency as i64 as u64),
            crate::world::Topology::Solid(solid, frequency) => (solid as u64 + 1)
                .wrapping_mul(1 << 32)
                .wrapping_add(frequency as i64 as u64),
        };
        // `see_from_level` reads exactly these city facts in addition to the
        // map.  Keep the geometry stamp in lockstep with the unit-ray cache's
        // existing world stamp, but leave the turn counter out as explained
        // above.  The walk itself lives on [`Cities`], which re-folds it only
        // after a city has been exposed mutably; every sight ask used to pay
        // for it, districts included, and iterating `&city.districts`
        // allocated a `Vec` per city per ask on the way.
        [
            self.map.width as i64 as u64,
            self.map.height as i64 as u64,
            topology,
            self.is_arena() as u64,
            self.tactics.fog as u64,
            city_geometry,
        ]
    }

    fn compose_vision_geometry_stamp(map: u64, rest: &[u64; 6]) -> u64 {
        let stamp = vision_key(&[map, rest[0], rest[1], rest[2], rest[3], rest[4]]);
        vision_key(&[stamp, rest[5]])
    }

    /// Bring the ray cache to `stamp` before it is read under it.
    ///
    /// ★★ A NEW STAMP DROPPED EVERY RAY IN THE WORLD. Any tile's sight
    /// fields — one Woods cleared for a Farm, one district placed — move the
    /// stamp, and the cache then cast every unit's sight again. Over a
    /// 250-turn site game (seed 7) that was 2,573 resets, and 105,745 of the
    /// 243,181 rays cast came out identical to one a reset had just dropped
    /// (1,064 differed).
    ///
    /// A ray reads the sight fields of the tiles within its reach of where it
    /// was cast and nothing farther: the sweep walks the disk of `radius`, a
    /// flat map's corridor runs between the origin and a tile of that disk,
    /// and a globe's arc keeps to the nearest tiles of the great circle
    /// between them. A city is read only through the tiles it stands on.
    /// So when tiles or cities changed, the rays cast at least
    /// [`RAY_KEEP_MARGIN`] beyond reach of every changed tile, and of every
    /// tile of a changed city, are kept. A change to anything else the stamp
    /// folds (the map's size or shape, arena, fog) drops every ray, as
    /// before, and so does one plain reset in between (`VisionCache::reset`).
    pub(super) fn rebase_ray_cache(&self, stamp: u64) {
        if self.vision.borrow().stamp == stamp {
            return;
        }
        // A caller can hold a stamp across a write to the board; the parts of
        // that stamp are then gone, and the cache is left for the plain reset.
        let map = self.map_vision_geometry_stamp();
        let rest = self.vision_geometry_rest();
        if Self::compose_vision_geometry_stamp(map, &rest) != stamp {
            return;
        }
        let Some(sum) = self
            .vision_frames
            .map_geometry
            .borrow()
            .as_ref()
            .map(|kept| kept.sum)
        else {
            return;
        };
        let kept = self.vision.borrow().ray_geometry();
        let cities = match &kept {
            Some(kept) if kept.rest[5] == rest[5] => Arc::clone(&kept.cities),
            _ => self.city_sight_spots(),
        };
        let changed = kept
            .as_ref()
            .filter(|kept| kept.rest[..5] == rest[..5])
            .and_then(|kept| {
                let mut changed = self
                    .vision_frames
                    .map_geometry
                    .borrow()
                    .as_ref()?
                    .changed_since(kept.map)?;
                if !Arc::ptr_eq(&kept.cities, &cities) {
                    changed_city_spots(&kept.cities, &cities, &mut changed);
                }
                Some(changed)
            })
            .filter(|changed| changed.len() <= RAY_KEEP_MAX_CHANGED);
        let keep = |origin: &Pos, radius: i32| {
            let reach = radius.saturating_add(RAY_KEEP_MARGIN);
            changed.as_ref().is_some_and(|changed| {
                changed
                    .iter()
                    .all(|tile| self.wdist_capped(*origin, *tile, reach) > reach)
            })
        };
        let keep: Option<KeepRay<'_>> = changed.is_some().then_some(&keep);
        let geometry = SightGeometry {
            map: sum,
            rest,
            cities,
        };
        self.vision.borrow_mut().rebase(stamp, geometry, keep);
    }

    /// What the cities' sight stamp folds, city by city, with the tiles each
    /// city's facts stand on. A ray reads a city only through
    /// `Game::district_viewpoint_bonus` of a tile it crosses, and that reads
    /// the city founded there and the district placed there, its kind, and
    /// whether it is pillaged (the encampment's flag or the defended
    /// district's). A city's wonders are left out: no sight line reads them.
    fn city_sight_spots(&self) -> Arc<Vec<CitySightSpots>> {
        let mut spots: Vec<CitySightSpots> = self
            .cities
            .values()
            .map(|city| {
                let mut key = vision_key(&[
                    city.id as u64,
                    city.pos.0 as i64 as u64,
                    city.pos.1 as i64 as u64,
                    city.encampment_pillaged as u64,
                ]);
                let mut tiles = vec![city.pos];
                for state in &city.defending_districts {
                    key = vision_key(&[
                        key,
                        state.pos.0 as i64 as u64,
                        state.pos.1 as i64 as u64,
                        state.pillaged as u64,
                    ]);
                    tiles.push(state.pos);
                }
                for (district, position) in city.districts.iter() {
                    key = vision_key(&[
                        key,
                        district.id() as u64,
                        position.0 as i64 as u64,
                        position.1 as i64 as u64,
                    ]);
                    tiles.push(*position);
                }
                CitySightSpots {
                    city: city.id,
                    key,
                    tiles,
                }
            })
            .collect();
        if spots.windows(2).any(|w| w[0].city > w[1].city) {
            spots.sort_unstable_by_key_shared(|spots| spots.city);
        }
        Arc::new(spots)
    }

    /// Hash one viewer's sight sources into a compact, position-independent
    /// input signature.  This deliberately hashes only fields read by
    /// [`base_player_visibility`]: combat HP, movement points, and the rest of
    /// a unit's mutable state cannot change its sight and therefore do not
    /// evict the frame.
    fn base_vision_input_stamp(
        &self,
        viewer: usize,
        unit_stamp: u64,
        city_stamps: &CityVisionStamps,
    ) -> u64 {
        let mut stamp = unit_stamp;
        // A seat's own borders are the widest input here: one ask used to
        // hash every tile of every city it owns, roughly 8.6 M tile hashes
        // over a game.  Borders move rarely, so [`Cities`] folds them once per
        // roster state and this reads the owner's number.
        stamp = vision_key(&[stamp, city_stamps.owned(viewer)]);
        // A suzerain's city-state ring is a sight source.  Hash only the
        // relationships that actually reveal ground; changes to envoys that
        // leave the same city-state under the same suzerain do not force a
        // ray walk.  Minor civs, barbarians, and dead seats can never be a
        // suzerain, and reading `suzerain_of` directly hits the flat
        // `suzerain_stable` memo without allocating or cloning a `BTreeMap`.
        let viewer_seat = &self.players[viewer];
        if !viewer_seat.is_minor && !viewer_seat.is_barbarian && viewer_seat.alive {
            let amani_minor = if !viewer_seat.governor_roster.is_empty()
                && viewer_seat
                    .governor_roster
                    .get_interned(crate::name!("amani"))
                    .is_some_and(|s| s.city.is_some() && self.turn >= s.disabled_until)
            {
                self.established_governor_city(viewer, crate::name!("amani"))
                    .and_then(|cid| self.cities.get(&cid))
                    .map(|c| c.owner)
            } else {
                None
            };
            let mut envoy3_mask = 0u64;
            let mut any_envoy3_high = false;
            for &(m, n) in &viewer_seat.envoys {
                if n >= 3 {
                    if m < 64 {
                        envoy3_mask |= 1u64 << m;
                    } else {
                        any_envoy3_high = true;
                    }
                }
            }
            if envoy3_mask != 0 || any_envoy3_high || amani_minor.is_some() {
                for minor in self.players.iter() {
                    if minor.is_minor
                        && !minor.is_barbarian
                        && minor.alive
                        && (amani_minor == Some(minor.id)
                            || (minor.id < 64 && (envoy3_mask & (1u64 << minor.id)) != 0)
                            || (minor.id >= 64 && any_envoy3_high))
                        && self.suzerain_of(minor.id) == Some(viewer)
                    {
                        stamp =
                            vision_key(&[stamp, 4, minor.id as u64, city_stamps.centres(minor.id)]);
                    }
                }
            }
        }
        if !self.spies.is_empty() {
            for spy in self.spies.values().filter(|spy| {
                spy.owner == viewer && spy.captured_by.is_none() && spy.ready_turn <= self.turn
            }) {
                stamp = vision_key(&[stamp, 5, spy.id as u64, spy.city.unwrap_or(u32::MAX) as u64]);
                if let Some(position) = spy
                    .city
                    .and_then(|city| self.cities.get(&city).map(|city| city.pos))
                {
                    stamp =
                        vision_key(&[stamp, position.0 as i64 as u64, position.1 as i64 as u64]);
                }
            }
        }
        stamp
    }

    /// Compute one viewer's unit-source stamp lazily via `Units::by_owner_arc`.
    ///
    /// During an active turn a single seat moves dozens of times while only
    /// that seat's vision frame is queried; folding only the requested viewer's
    /// units avoids re-hashing every other seat's army on every step. A `0`
    /// entry in `vision_frames.unit_stamps` acts as the uncomputed sentinel, so
    /// computed stamps map `0` to `1` (stamps are only ever compared with each
    /// other).
    fn compute_viewer_unit_vision_stamp(
        &self,
        viewer: usize,
        by_owner: &mut Option<Arc<Vec<Vec<u32>>>>,
    ) -> u64 {
        let mut sum = 0u64;
        let mut fold_uids = |uids: &[u32]| {
            for &uid in uids {
                let Some(unit) = self.units.get(&uid) else {
                    continue;
                };
                sum = sum.wrapping_add(unit_sight_key(
                    unit.id,
                    unit.kind.id(),
                    unit.pos,
                    unit.air_patrol_pos,
                    unit.promotions.iter().map(|promotion| promotion.id()),
                ));
            }
        };
        if let Some(roster) = by_owner.as_ref() {
            if let Some(uids) = roster.get(viewer) {
                fold_uids(uids);
            }
        } else {
            self.units.with_owner_ids(viewer, fold_uids);
        }
        let stamp = mix2(viewer as u64, sum);
        if stamp == 0 {
            1
        } else {
            stamp
        }
    }

    /// Read or lazily populate one viewer's unit-source stamp for its current
    /// `owner_sight_epoch`. Moving another seat's unit leaves this viewer's
    /// cached stamp untouched.
    fn unit_vision_stamp_for_viewer(
        &self,
        viewer: usize,
        by_owner: &mut Option<Arc<Vec<Vec<u32>>>>,
    ) -> u64 {
        let epoch = self.units.owner_sight_epoch(viewer);
        if self
            .vision_frames
            .unit_stamp_epochs
            .borrow()
            .get(viewer)
            .copied()
            == Some(epoch)
        {
            if let Some((_, stamps)) = self.vision_frames.unit_stamps.borrow().as_ref() {
                if let Some(&cached_stamp) = stamps.get(viewer) {
                    if cached_stamp != 0 {
                        return cached_stamp;
                    }
                }
            }
        }
        let computed = self.compute_viewer_unit_vision_stamp(viewer, by_owner);
        {
            let mut slot = self.vision_frames.unit_stamps.borrow_mut();
            let vision_epoch = self.units.vision_epoch();
            let stamps = match slot.as_mut() {
                Some((cached_vision_epoch, stamps)) => {
                    *cached_vision_epoch = vision_epoch;
                    stamps
                }
                None => {
                    let stamps = vec![0u64; self.players.len().max(viewer + 1)];
                    *slot = Some((vision_epoch, stamps));
                    &mut slot.as_mut().expect("just installed").1
                }
            };
            if stamps.len() <= viewer {
                stamps.resize(viewer + 1, 0u64);
            }
            stamps[viewer] = computed;
        }
        {
            let mut epochs = self.vision_frames.unit_stamp_epochs.borrow_mut();
            if epochs.len() <= viewer {
                epochs.resize(viewer + 1, 0u64);
            }
            epochs[viewer] = epoch;
        }
        computed
    }

    #[inline]
    fn viewers_units_sight_epoch(&self, viewers: &BTreeSet<usize>) -> u64 {
        const MUL: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut acc = 0x517c_c1b7_2722_0a95u64 ^ (viewers.len() as u64);
        for &viewer in viewers {
            let mut h = (acc ^ (viewer as u64)).wrapping_mul(MUL);
            h ^= h >> 29;
            h = (h ^ self.units.owner_sight_epoch(viewer)).wrapping_mul(MUL);
            acc = h ^ (h >> 29);
        }
        acc
    }

    /// Stamp every input to one player's current sight.  The result is small
    /// enough to carry beside a cached [`TileBits`] frame, while the fields it
    /// folds are the exact source identities and positions the visibility
    /// derivation reads.  The viewer set is included because shared vision is
    /// itself a sight input (teams, alliances, and emergencies can add or
    /// remove a live viewer without moving a unit).
    #[cfg(test)]
    pub(super) fn suzerain_input_map(&self) -> BTreeMap<usize, Option<usize>> {
        self.players
            .iter()
            .filter(|player| player.is_minor && !player.is_barbarian)
            .map(|minor| (minor.id, self.suzerain_of(minor.id)))
            .collect()
    }

    /// A number that changes whenever anything `suzerain_input_map` or
    /// `visibility_viewers` reads, besides units and map geometry (which
    /// already have their own epochs above), could have changed: envoys,
    /// governor assignments, a governor's city changing hands, team
    /// membership and alliances all move only through a `Players` write; a
    /// turn boundary matters too, because alliance/emergency expiry and
    /// governor establishment are all `self.turn` comparisons. The city
    /// signature supplements the mutation generation so a whole roster
    /// replacement cannot accidentally reuse a relationship map from a
    /// different set of city owners.
    ///
    /// Emergency membership is folded directly rather than through a bumped
    /// counter: `active_emergencies` is a plain `pub Vec`, not a wrapper with
    /// a closed mutation surface like `Players` or `Cities` above, and a
    /// couple of engine paths (plus several tests) write it in place. The
    /// vector holds at most a handful of live emergencies, so folding the two
    /// fields `visibility_viewers` actually reads (`ends`, `members`) costs
    /// nothing close to the `BTreeSet` allocation this is guarding, and it
    /// cannot miss a write the way a counter at only two call sites could.
    pub(super) fn diplomacy_epoch(&self) -> u64 {
        let city_stamps = self.cities.vision_stamps();
        self.diplomacy_epoch_with_city_stamps(&city_stamps)
    }

    fn diplomacy_content_stamp(&self, cities_loc: u64) -> u64 {
        let pe = self.players.epoch_beyond_sight();
        let turn = self.turn;
        if let Some((c_pe, c_turn, c_loc, c_stamp)) = *self.vision_frames.diplomacy_content.borrow()
        {
            if c_pe == pe && c_turn == turn && c_loc == cities_loc {
                return c_stamp;
            }
        }
        let amani = crate::name!("amani");
        let mut stamp = vision_key(&[0x6469_706c_3031, self.players.len() as u64]);
        for p in self.players.iter() {
            stamp = vision_key(&[
                stamp,
                p.id as u64,
                u64::from(p.alive)
                    | (u64::from(p.is_minor) << 1)
                    | (u64::from(p.is_barbarian) << 2)
                    | (p.team.map_or(u64::MAX >> 4, |t| t as u64) << 4),
            ]);
            if !p.envoys.is_empty() {
                stamp = vision_key(&[stamp, 1, p.envoys.len() as u64]);
                for &(minor, count) in &p.envoys {
                    stamp = vision_key(&[stamp, minor as u64, count as u64]);
                }
            }
            if !p.alliances.is_empty() {
                let mut active = 0u64;
                for (&partner, alliance) in &p.alliances {
                    if alliance.ends > turn {
                        active += 1;
                        let mut kh = 0xcbf2_9ce4_8422_2325u64;
                        for &b in alliance.kind.as_bytes() {
                            kh = (kh ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
                        }
                        stamp = vision_key(&[stamp, 2, partner as u64, alliance.level as u64, kh]);
                    }
                }
                if active > 0 {
                    stamp = vision_key(&[stamp, 3, active]);
                }
            }
            if !p.governor_roster.is_empty() {
                if let Some(state) = p.governor_roster.get_interned(amani) {
                    let est = self
                        .established_roster_governor(p.id, amani, state)
                        .map_or(u64::MAX, u64::from);
                    let active = u64::from(turn >= state.disabled_until);
                    let city = state.city.map_or(u64::MAX, u64::from);
                    stamp = vision_key(&[stamp, 4, city, est, active]);
                }
            }
        }
        *self.vision_frames.diplomacy_content.borrow_mut() = Some((pe, turn, cities_loc, stamp));
        stamp
    }

    fn diplomacy_epoch_with_city_stamps(&self, city_stamps: &CityVisionStamps) -> u64 {
        let cities_loc = self.cities.location_stamp();
        let mut stamp = vision_key(&[
            self.diplomacy_content_stamp(cities_loc),
            cities_loc,
            city_stamps.input,
        ]);
        if !self.active_emergencies.is_empty() {
            let turn = self.turn;
            let mut active = 0u64;
            for emergency in &self.active_emergencies {
                if emergency.ends > turn {
                    active += 1;
                    stamp = vision_key(&[stamp, 0x65, emergency.members.len() as u64]);
                    for member in &emergency.members {
                        stamp = vision_key(&[stamp, *member as u64]);
                    }
                }
            }
            if active > 0 {
                stamp = vision_key(&[stamp, 0x66, active]);
            }
        }
        stamp
    }

    /// A compact fingerprint of the live spy fields visibility reads. Spies
    /// remain a public `BTreeMap`, rather than a roster with an invalidation
    /// epoch, so this deliberately folds the tiny relevant view on every
    /// input-memo lookup. It is still much cheaper than having each shared
    /// viewer rescan the map while rebuilding its full input signature.
    fn spies_vision_input_stamp(&self) -> u64 {
        if self.spies.is_empty() {
            const SEED: u64 = 0x9E37_79B9_7F4A_7C15;
            const STEP1: u64 = {
                let h = (SEED ^ 0x6b).wrapping_mul(SEED);
                h ^ (h >> 29)
            };
            const EMPTY_SPIES_STAMP: u64 = {
                let h = STEP1.wrapping_mul(SEED);
                h ^ (h >> 29)
            };
            return EMPTY_SPIES_STAMP;
        }
        let mut stamp = vision_key(&[0x6b, self.spies.len() as u64]);
        for (&map_id, spy) in &self.spies {
            stamp = vision_key(&[
                stamp,
                map_id as u64,
                spy.id as u64,
                spy.owner as u64,
                spy.captured_by
                    .map(|owner| owner as u64)
                    .unwrap_or(u64::MAX),
                u64::from(spy.ready_turn <= self.turn),
                spy.city.unwrap_or(u32::MAX) as u64,
            ]);
        }
        stamp
    }

    /// The broad inputs that decide whether one pid's exact final visibility
    /// signature may be reused. A visible non-fogged arena reads none of the
    /// roster, diplomacy, or spy inputs, so leave those at stable sentinels.
    fn vision_input_memo_key_with_city_stamps(
        &self,
        city_stamps: &mut Option<Arc<CityVisionStamps>>,
    ) -> VisionInputMemoKey {
        if self.is_arena() && !self.tactics.fog {
            return VisionInputMemoKey {
                geometry: self.vision_geometry_stamp(),
                diplomacy: 0,
                spies: 0,
                arena_no_fog: true,
            };
        }
        let stamps = city_stamps.get_or_insert_with(|| self.cities.vision_stamps());
        let map = self.map_vision_geometry_stamp();
        let geometry = Self::compose_vision_geometry_stamp(
            map,
            &self.vision_geometry_rest_with_city_geom(stamps.geometry),
        );
        VisionInputMemoKey {
            geometry,
            diplomacy: self.diplomacy_epoch_with_city_stamps(stamps),
            spies: self.spies_vision_input_stamp(),
            arena_no_fog: false,
        }
    }

    fn matching_vision_input_stamp(&self, pid: usize, key: VisionInputMemoKey) -> Option<u64> {
        let stamp = self
            .vision_frames
            .input_stamps
            .borrow()
            .as_ref()
            .filter(|(cached_key, _)| *cached_key == key)
            .and_then(|(_, stamps)| stamps.get(pid).copied().flatten())?;
        if key.arena_no_fog {
            return Some(stamp);
        }
        let (units_epoch, solo_viewer) = self
            .vision_frames
            .input_stamp_unit_epochs
            .borrow()
            .get(pid)
            .copied()?;
        if solo_viewer {
            return (units_epoch == self.units.owner_sight_epoch(pid)).then_some(stamp);
        }
        let current_epoch = self.with_visibility_viewers_at(pid, key.diplomacy, |viewers| {
            self.viewers_units_sight_epoch(viewers)
        });
        (units_epoch == current_epoch).then_some(stamp)
    }

    fn store_vision_input_stamp(
        &self,
        pid: usize,
        key: VisionInputMemoKey,
        stamp: u64,
        units_epoch: u64,
        solo_viewer: bool,
    ) {
        let mut cache = self.vision_frames.input_stamps.borrow_mut();
        let mut unit_epochs = self.vision_frames.input_stamp_unit_epochs.borrow_mut();
        match cache.as_mut() {
            Some((cached_key, stamps)) if *cached_key == key => {
                if stamps.len() <= pid {
                    stamps.resize_with(pid + 1, || None);
                }
                stamps[pid] = Some(stamp);
            }
            Some((cached_key, stamps)) => {
                let need = self.players.len().max(pid + 1);
                stamps.clear();
                stamps.resize(need, None);
                stamps[pid] = Some(stamp);
                *cached_key = key;
                unit_epochs.clear();
            }
            None => {
                let mut stamps = vec![None; self.players.len().max(pid + 1)];
                stamps[pid] = Some(stamp);
                *cache = Some((key, stamps));
                unit_epochs.clear();
            }
        }
        if unit_epochs.len() <= pid {
            unit_epochs.resize(pid + 1, (0, false));
        }
        unit_epochs[pid] = (units_epoch, solo_viewer);
    }

    /// Read one pid's exact frame signature, rebuilding it only after a
    /// conservative input changes. `host_observed` is an externally writable
    /// `Arc<BTreeSet<_>>` with no mutation epoch, so its populated mirrored
    /// seat deliberately takes the original exact path instead of risking a
    /// stale live-host observation.
    /// Like [`Self::with_vision_input_stamp`], also forwarding the computed
    /// `vision_geometry_stamp()` so callers that miss the frame cache reuse
    /// the exact geometry stamp without recomputing it.
    pub(super) fn with_vision_input_stamp_and_geometry<R>(
        &self,
        pid: usize,
        read: impl FnOnce(u64, u64) -> R,
    ) -> R {
        self.with_vision_input_stamp_and_geometry_shared(pid, None, read)
    }

    pub(super) fn with_vision_input_stamp_and_geometry_shared<R>(
        &self,
        pid: usize,
        mut shared: Option<&mut Option<PrecomputedVisionKey>>,
        read: impl FnOnce(u64, u64) -> R,
    ) -> R {
        let mut local_city_stamps = None;
        let use_memo_key = pid != MIRRORED_SEAT || self.host_observed.is_empty();
        let key = if use_memo_key {
            if let Some(slot) = shared.as_deref_mut() {
                let players_epoch = self.players.epoch_beyond_sight();
                let cities_gen = self.cities.generation();
                let tiles_epoch = self.map.tiles.epoch();
                let need_rebuild = slot.as_ref().is_none_or(|p| {
                    p.players_epoch != players_epoch
                        || p.cities_gen != cities_gen
                        || p.tiles_epoch != tiles_epoch
                });
                if need_rebuild {
                    let mut cs = None;
                    let k = self.vision_input_memo_key_with_city_stamps(&mut cs);
                    *slot = Some(PrecomputedVisionKey {
                        players_epoch,
                        cities_gen,
                        tiles_epoch,
                        key: k,
                        city_stamps: cs,
                    });
                }
                slot.as_ref().map(|p| p.key)
            } else {
                Some(self.vision_input_memo_key_with_city_stamps(&mut local_city_stamps))
            }
        } else {
            None
        };
        if let Some(key) = key {
            if let Some(stamp) = self.matching_vision_input_stamp(pid, key) {
                return read(stamp, key.geometry);
            }
        }
        let geometry = key.map_or_else(|| self.vision_geometry_stamp(), |k| k.geometry);
        if self.is_arena() && !self.tactics.fog {
            let stamp = vision_key(&[geometry, pid as u64, 1, 0]);
            if let Some(key) = key {
                self.store_vision_input_stamp(pid, key, stamp, 0, true);
            }
            return read(stamp, geometry);
        }
        let city_stamps = local_city_stamps
            .or_else(|| {
                shared
                    .as_deref()
                    .and_then(|s| s.as_ref())
                    .and_then(|p| p.city_stamps.clone())
            })
            .unwrap_or_else(|| self.cities.vision_stamps());
        let diplomacy = key.map_or_else(
            || self.diplomacy_epoch_with_city_stamps(&city_stamps),
            |k| k.diplomacy,
        );
        let (stamp, units_epoch, solo_viewer) =
            self.vision_input_stamp_with_geometry(pid, geometry, diplomacy, &city_stamps);
        if let Some(key) = key {
            self.store_vision_input_stamp(pid, key, stamp, units_epoch, solo_viewer);
        }
        read(stamp, geometry)
    }

    pub(super) fn with_vision_input_stamp<R>(&self, pid: usize, read: impl FnOnce(u64) -> R) -> R {
        self.with_vision_input_stamp_and_geometry(pid, |stamp, _| read(stamp))
    }

    /// Reuse the folded suzerain-of-every-minor map until the diplomacy
    /// epoch moves. `suzerain_of` is already a cheap lookup once the
    /// per-pass memo (`with_suzerain_read_memo`) is installed; this is what
    /// stopped the map itself from being a fresh `BTreeMap` allocation on
    /// every single-seat vision ask.
    #[cfg(test)]
    pub(super) fn with_suzerain_input_map<R>(
        &self,
        read: impl FnOnce(&BTreeMap<usize, Option<usize>>) -> R,
    ) -> R {
        self.with_suzerain_input_map_at(self.diplomacy_epoch(), read)
    }

    #[cfg(test)]
    fn with_suzerain_input_map_at<R>(
        &self,
        epoch: u64,
        read: impl FnOnce(&BTreeMap<usize, Option<usize>>) -> R,
    ) -> R {
        let stale = match self.vision_frames.suzerain_map.borrow().as_ref() {
            Some((cached_epoch, _)) => *cached_epoch != epoch,
            None => true,
        };
        if stale {
            let map = self.with_suzerain_read_memo(|| self.suzerain_input_map());
            *self.vision_frames.suzerain_map.borrow_mut() = Some((epoch, map));
        }
        let cache = self.vision_frames.suzerain_map.borrow();
        let (_, map) = cache
            .as_ref()
            .expect("suzerain input map is installed before use");
        read(map)
    }

    fn vision_input_stamp_with_geometry(
        &self,
        pid: usize,
        geometry: u64,
        diplomacy: u64,
        city_stamps: &CityVisionStamps,
    ) -> (u64, u64, bool) {
        let stamp = vision_key(&[
            geometry,
            pid as u64,
            self.is_arena() as u64,
            self.tactics.fog as u64,
        ]);
        if self.is_arena() && !self.tactics.fog {
            return (stamp, 0, true);
        }
        let mut by_owner: Option<Arc<Vec<Vec<u32>>>> = None;
        let trivially_solo = self.players.get(pid).is_some_and(|player| {
            player.team.is_none()
                && (player.alliances.is_empty()
                    || !player.alliances.values().any(|alliance| {
                        alliance.ends > self.turn
                            && alliance.kind == "military"
                            && alliance.level >= 2
                    }))
        }) && (self.active_emergencies.is_empty()
            || !self
                .active_emergencies
                .iter()
                .any(|e| e.ends > self.turn && e.members.contains(&pid)));
        let (mut stamp, units_epoch, solo_viewer) = if trivially_solo {
            let units_epoch = self.units.owner_sight_epoch(pid);
            let stamp = vision_key(&[stamp, 1]);
            let unit_stamp = self.unit_vision_stamp_for_viewer(pid, &mut by_owner);
            let stamp = vision_key(&[
                stamp,
                pid as u64,
                self.base_vision_input_stamp(pid, unit_stamp, city_stamps),
            ]);
            (stamp, units_epoch, true)
        } else {
            self.with_visibility_viewers_at(pid, diplomacy, |viewers| {
                let solo_viewer = viewers.len() == 1 && viewers.contains(&pid);
                let units_epoch = if solo_viewer {
                    self.units.owner_sight_epoch(pid)
                } else {
                    self.viewers_units_sight_epoch(viewers)
                };
                let mut stamp = vision_key(&[stamp, viewers.len() as u64]);
                for &viewer in viewers {
                    let unit_stamp = self.unit_vision_stamp_for_viewer(viewer, &mut by_owner);
                    stamp = vision_key(&[
                        stamp,
                        viewer as u64,
                        self.base_vision_input_stamp(viewer, unit_stamp, city_stamps),
                    ]);
                }
                (stamp, units_epoch, solo_viewer)
            })
        };
        if pid == MIRRORED_SEAT {
            for position in self.host_observed.iter() {
                stamp = vision_key(&[stamp, position.0 as i64 as u64, position.1 as i64 as u64]);
            }
        }
        (stamp, units_epoch, solo_viewer)
    }

    #[cfg(test)]
    pub(super) fn vision_input_stamp(&self, pid: usize) -> u64 {
        self.with_vision_input_stamp(pid, |stamp| stamp)
    }

    /// Return the current sight frame, reusing its dense bitset when the
    /// stamped inputs still match.  The returned `Arc` keeps the hot callers
    /// (action legality, AI perception, and refresh publication) from cloning
    /// the map-sized bit vector merely to borrow it for a membership check.
    #[cfg(test)]
    pub(super) fn vision_frame(&self, pid: usize, heights: &mut HeightField) -> Arc<TileBits> {
        self.with_vision_input_stamp(pid, |input_stamp| {
            if let Some(visible) = self.matching_vision_frame(pid, input_stamp) {
                visible
            } else {
                // The signature memo and frame cache have separate entries.
                // Keep any direct derivation under the same suzerain-query
                // scope the pre-memo path had.
                self.with_suzerain_read_memo(|| {
                    let visible = Arc::new(self.player_vision(heights, pid));
                    self.store_vision_frame(pid, input_stamp, Arc::clone(&visible));
                    visible
                })
            }
        })
    }

    /// Like [`Self::vision_frame`], acquiring a warm TLS [`HeightField`] only
    /// when both the per-board frame cache and cross-clone TLS frame cache
    /// miss, and reusing the geometry stamp already computed for the input
    /// stamp.
    pub(super) fn vision_frame_cached(&self, pid: usize) -> Arc<TileBits> {
        self.vision_frame_cached_with_shared_key(pid, None).1
    }

    pub(super) fn vision_frame_cached_with_shared_key(
        &self,
        pid: usize,
        shared: Option<&mut Option<PrecomputedVisionKey>>,
    ) -> (u64, Arc<TileBits>) {
        self.with_vision_input_stamp_and_geometry_shared(pid, shared, |input_stamp, geometry| {
            if let Some(visible) = self.matching_vision_frame(pid, input_stamp) {
                return (input_stamp, visible);
            }
            struct TlsVisionFrameEntry {
                rules_weak: std::sync::Weak<crate::rules::Rules>,
                slot_weak: std::sync::Weak<Vec<u32>>,
                visible: Arc<TileBits>,
                tiles_len: u32,
                width: i32,
                height: i32,
                pid: u32,
                last_use: u32,
            }
            struct TlsVisionFrameSet {
                tags: [u64; 8],
                ways: [Option<TlsVisionFrameEntry>; 8],
                clock: u32,
            }
            impl TlsVisionFrameSet {
                const EMPTY: Self = Self {
                    tags: [0; 8],
                    ways: [const { None }; 8],
                    clock: 0,
                };

                #[inline]
                fn tick(&mut self) -> u32 {
                    if self.clock == u32::MAX {
                        for (i, slot) in self.ways.iter_mut().enumerate() {
                            if let Some(e) = slot.as_mut() {
                                e.last_use = (i as u32) + 1;
                            }
                        }
                        self.clock = 9;
                    }
                    self.clock += 1;
                    self.clock
                }
            }
            thread_local! {
                static VISION_FRAME_TLS: std::cell::RefCell<Box<[TlsVisionFrameSet]>> =
                    std::cell::RefCell::new(
                        (0..256)
                            .map(|_| TlsVisionFrameSet::EMPTY)
                            .collect::<Vec<_>>()
                            .into_boxed_slice(),
                    );
            }
            let rules_ptr = Arc::as_ptr(&self.rules);
            let grid = &self.map.tiles;
            let slot_arc = grid.slot_arc();
            let slot_ptr = Arc::as_ptr(slot_arc);
            let tiles_len = grid.len() as u32;
            let pid_u32 = pid as u32;
            let width = self.map.width;
            let height = self.map.height;
            let set_idx = ((input_stamp as usize) ^ pid.wrapping_mul(0x9E37_79B9)) & 255;
            let tls_hit = VISION_FRAME_TLS.with(|cell| {
                let mut sets = cell.borrow_mut();
                let set = &mut sets[set_idx];
                for w in 0..8 {
                    if set.tags[w] != input_stamp {
                        continue;
                    }
                    if let Some(e) = set.ways[w].as_ref() {
                        // `input_stamp` already folds the exact tile vision-geometry
                        // content stamp (`vision_geometry_stamp`) plus all viewer
                        // unit/city/spy/diplomacy inputs; matching `slot_arc` + shape
                        // keeps the cached `TileBits` valid across non-geometry tile
                        // writes (farms, mines, roads, borders) and across views.
                        // Held `rules_weak` and `slot_weak` pin both `ArcInner`
                        // addresses, so matching live pointers guarantees liveness
                        // with zero atomic loads.
                        if e.pid == pid_u32
                            && e.tiles_len == tiles_len
                            && e.width == width
                            && e.height == height
                            && std::ptr::eq(e.rules_weak.as_ptr(), rules_ptr)
                            && std::ptr::eq(e.slot_weak.as_ptr(), slot_ptr)
                        {
                            let vis = Arc::clone(&e.visible);
                            let stamp = set.tick();
                            if let Some(entry) = set.ways[w].as_mut() {
                                entry.last_use = stamp;
                            }
                            if w != 0 {
                                set.tags.swap(0, w);
                                set.ways.swap(0, w);
                            }
                            return Some(vis);
                        }
                    }
                }
                None
            });
            if let Some(visible) = tls_hit {
                if Self::vision_frame_tls_audit_enabled() {
                    let fresh = self.with_suzerain_read_memo(|| {
                        self.with_tls_height_field(Some(geometry), |heights| {
                            self.player_vision(heights, pid)
                        })
                    });
                    assert!(
                        *visible == fresh,
                        "CIVVIS_VISION_FRAME_TLS_AUDIT: stale TLS vision frame for seat {pid} on turn {}",
                        self.turn
                    );
                }
                self.store_vision_frame(pid, input_stamp, Arc::clone(&visible));
                return (input_stamp, visible);
            }
            self.with_suzerain_read_memo(|| {
                let visible = self.with_tls_height_field(Some(geometry), |heights| {
                    Arc::new(self.player_vision(heights, pid))
                });
                VISION_FRAME_TLS.with(|cell| {
                    let mut sets = cell.borrow_mut();
                    let set = &mut sets[set_idx];
                    let mut victim = 0usize;
                    let mut lru_use = u32::MAX;
                    for (w, s) in set.ways.iter().enumerate() {
                        match s {
                            None => {
                                victim = w;
                                break;
                            }
                            Some(e)
                                if e.rules_weak.strong_count() == 0
                                    || e.slot_weak.strong_count() == 0 =>
                            {
                                victim = w;
                                break;
                            }
                            Some(e) if e.last_use < lru_use => {
                                lru_use = e.last_use;
                                victim = w;
                            }
                            _ => {}
                        }
                    }
                    let stamp = set.tick();
                    set.tags[victim] = input_stamp;
                    set.ways[victim] = Some(TlsVisionFrameEntry {
                        rules_weak: Arc::downgrade(&self.rules),
                        slot_weak: Arc::downgrade(slot_arc),
                        visible: Arc::clone(&visible),
                        tiles_len,
                        width,
                        height,
                        pid: pid_u32,
                        last_use: stamp,
                    });
                    if victim != 0 {
                        set.tags.swap(0, victim);
                        set.ways.swap(0, victim);
                    }
                });
                self.store_vision_frame(pid, input_stamp, Arc::clone(&visible));
                (input_stamp, visible)
            })
        })
    }

    #[inline]
    fn vision_frame_tls_audit_enabled() -> bool {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ENABLED.get_or_init(|| std::env::var_os("CIVVIS_VISION_FRAME_TLS_AUDIT").is_some())
    }

    pub(super) fn store_vision_frame(&self, pid: usize, input_stamp: u64, visible: Arc<TileBits>) {
        let mut frames = self.vision_frames.frames.borrow_mut();
        if frames.len() <= pid {
            frames.resize_with(pid + 1, || None);
        }
        frames[pid] = Some(VisionFrame {
            input_stamp,
            visible,
        });
    }

    pub(super) fn matching_vision_frame(
        &self,
        pid: usize,
        input_stamp: u64,
    ) -> Option<Arc<TileBits>> {
        self.vision_frames
            .frames
            .borrow()
            .get(pid)
            .and_then(|frame| frame.as_ref())
            .filter(|frame| frame.input_stamp == input_stamp)
            .map(|frame| Arc::clone(&frame.visible))
    }

    /// Authoritative current visibility for a player, including level-two
    /// Military Alliance shared vision. Explored/remembered tiles are not
    /// included here.
    /// The tiles a player can see right now, as bits.
    ///
    /// Callers that only ask whether a tile is visible want this: building a
    /// sorted set of a few hundred positions to answer one membership
    /// question was, by some way, the most expensive thing visibility did.
    /// The sight `pid` reads rival units through on this board: none when
    /// the board is already `pid`'s own observation (`observed_by`), whose
    /// rival units are exactly those it saw when the board was taken, and its
    /// vision now on any other board.
    ///
    /// A hostile moves only on its own turn, so one the seat saw as its turn
    /// opened is still there after the seat's own units walk out of sight of
    /// it. Filtering an observation through the vision of the moment forgot
    /// it for the rest of the turn.
    pub(crate) fn rival_unit_sight(&self, pid: usize) -> Option<Arc<TileBits>> {
        (self.observed_by != Some(pid)).then(|| self.player_vision_frame(pid))
    }

    /// Mark this board as `pid`'s own observation: every rival unit on it is
    /// one `pid` saw. The live seat's planning board, a clone of its mirror of
    /// the host, is one.
    pub fn mark_observed_by(&mut self, pid: usize) {
        self.observed_by = Some(pid);
    }

    pub(crate) fn player_vision_frame(&self, pid: usize) -> Arc<TileBits> {
        self.vision_frame_cached(pid)
    }

    /// Read-only visibility consumers also walk the suzerain relation while
    /// constructing an input stamp.  Keep that poll one-per-minor for the
    /// duration of the frame lookup, without requiring a mutable `Game`.
    fn with_suzerain_read_memo<R>(&self, pass: impl FnOnce() -> R) -> R {
        thread_local! {
            static SUZERAIN_READ_MEMO_SPARE: std::cell::RefCell<
                Option<crate::fast_map::FastMap<usize, Option<usize>>>,
            > = const { std::cell::RefCell::new(None) };
        }
        let installed = self.query_memo.suzerain.borrow().is_none();
        if installed {
            let mut map = SUZERAIN_READ_MEMO_SPARE
                .with(|cell| cell.borrow_mut().take())
                .unwrap_or_default();
            map.clear();
            *self.query_memo.suzerain.borrow_mut() = Some(map);
        }
        let result = pass();
        if installed {
            if let Some(mut map) = self.query_memo.suzerain.borrow_mut().take() {
                map.clear();
                SUZERAIN_READ_MEMO_SPARE.with(|cell| {
                    let mut slot = cell.borrow_mut();
                    if slot.as_ref().is_none_or(|s| map.capacity() > s.capacity()) {
                        *slot = Some(map);
                    }
                });
            }
        }
        result
    }
}

/// Add to `changed` the tiles of every city whose sight facts differ between
/// `was` and `now` (both by city id): where they stood and where they stand,
/// and every tile of a city founded or gone.
fn changed_city_spots(was: &[CitySightSpots], now: &[CitySightSpots], changed: &mut Vec<Pos>) {
    let (mut was, mut now) = (was.iter().peekable(), now.iter().peekable());
    loop {
        match (was.peek(), now.peek()) {
            (Some(old), Some(new)) if old.city == new.city => {
                if old.key != new.key {
                    changed.extend_from_slice(&old.tiles);
                    changed.extend_from_slice(&new.tiles);
                }
                was.next();
                now.next();
            }
            (Some(old), new) if new.is_none_or(|new| old.city < new.city) => {
                changed.extend_from_slice(&old.tiles);
                was.next();
            }
            (_, Some(new)) => {
                changed.extend_from_slice(&new.tiles);
                now.next();
            }
            _ => return,
        }
    }
}

#[cfg(test)]
mod owner_sight_epoch_tests {
    use super::*;

    /// A seat's unit sight stamp is a sum over its units, so it must not
    /// come back to an earlier value when two units step. Without the
    /// avalanche, unit 57 stepping from x 55 to 54 while unit 115 steps from
    /// 48 to 49 left the sum unchanged (as did 61 and 63, and others in
    /// this range): the frame cache then served the sight of where they had
    /// stood.
    #[test]
    fn units_stepping_apart_do_not_cancel_in_the_sight_stamp() {
        let kind = 7;
        let key = |uid: u32, pos: Pos| unit_sight_key(uid, kind, pos, None, std::iter::empty());
        for a in 50..64u32 {
            for b in a + 1..a + 60 {
                for xa in (1..60).step_by(2) {
                    for xb in (0..60).step_by(2) {
                        let before = key(a, (xa, 10)).wrapping_add(key(b, (xb, 20)));
                        let after = key(a, (xa - 1, 10)).wrapping_add(key(b, (xb + 1, 20)));
                        assert_ne!(
                            before, after,
                            "units {a} and {b} stepped from x {xa} and {xb} without moving the stamp"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn owner_sight_epoch_isolates_moves_and_invalidates_transfers_and_replacements() {
        let mut game = Game::new_full(3, 20, 14, 91_612, 40, 0, false);
        let uid0 = *game
            .units
            .iter()
            .find(|(_, u)| u.owner == 0)
            .expect("seat 0 unit")
            .0;
        let _s0 = game.vision_input_stamp(0);
        let s1_before = game.vision_input_stamp(1);
        let s2_before = game.vision_input_stamp(2);
        let ep0 = game.units.owner_sight_epoch(0);
        let ep1 = game.units.owner_sight_epoch(1);
        let ep2 = game.units.owner_sight_epoch(2);

        // Non-sight mutation leaves every owner's sight epoch intact.
        game.units.update_in_place(&uid0, |u| {
            u.moves_left = 0.0;
        });
        assert_eq!(game.units.owner_sight_epoch(0), ep0);
        assert_eq!(game.units.owner_sight_epoch(1), ep1);
        assert_eq!(game.units.owner_sight_epoch(2), ep2);

        // Moving seat 0's unit bumps only seat 0's sight epoch and stamp.
        let new_pos = (game.units[&uid0].pos.0 + 1, game.units[&uid0].pos.1);
        game.units.update_in_place(&uid0, |u| {
            u.pos = new_pos;
        });
        let ep0_moved = game.units.owner_sight_epoch(0);
        assert_ne!(ep0_moved, ep0);
        assert_eq!(game.units.owner_sight_epoch(1), ep1);
        assert_eq!(game.units.owner_sight_epoch(2), ep2);
        assert_ne!(game.vision_input_stamp(0), _s0);
        assert_eq!(game.vision_input_stamp(1), s1_before);
        assert_eq!(game.vision_input_stamp(2), s2_before);

        // Transferring seat 0's unit to seat 1 bumps both 0 and 1, leaving seat 2 untouched.
        game.units.update_in_place(&uid0, |u| {
            u.owner = 1;
        });
        assert_ne!(game.units.owner_sight_epoch(0), ep0_moved);
        assert_ne!(game.units.owner_sight_epoch(1), ep1);
        assert_eq!(game.units.owner_sight_epoch(2), ep2);
        assert_ne!(game.vision_input_stamp(1), s1_before);

        // Removing the unit bumps only its current owner (seat 1).
        let ep0_pre_rm = game.units.owner_sight_epoch(0);
        let ep1_pre_rm = game.units.owner_sight_epoch(1);
        let removed = game.units.remove(&uid0).expect("removed unit");
        assert_eq!(game.units.owner_sight_epoch(0), ep0_pre_rm);
        assert_ne!(game.units.owner_sight_epoch(1), ep1_pre_rm);
        assert_eq!(game.units.owner_sight_epoch(2), ep2);

        // Re-inserting bumps only the inserted unit's owner.
        let ep1_pre_ins = game.units.owner_sight_epoch(1);
        game.units.insert(uid0, removed);
        assert_eq!(game.units.owner_sight_epoch(0), ep0_pre_rm);
        assert_ne!(game.units.owner_sight_epoch(1), ep1_pre_ins);
        assert_eq!(game.units.owner_sight_epoch(2), ep2);

        // Replacing `game.units` wholesale mints a fresh generation so cached
        // input/unit stamps never collide with the prior roster.
        let ep2_before_replace = game.units.owner_sight_epoch(2);
        game.units = Units::from_shared_map(crate::idmap::IdMap::default());
        assert_ne!(game.units.owner_sight_epoch(2), ep2_before_replace);
        assert_ne!(game.vision_input_stamp(2), s2_before);
    }
}
