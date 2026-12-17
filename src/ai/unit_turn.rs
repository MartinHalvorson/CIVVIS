//! The unit turn of the baseline controller: how `BasicAi` moves each unit.
//!
//! `military_step` runs every unit's turn. It takes killing blows and
//! captures (`killing_blow`, `capture_adjacent_civilian`,
//! `pursue_capturable_civilian`), retreats and heals (`retreat_step`,
//! `healing_step`, `step_out_of_reach_to_heal`), and garrisons and answers
//! barbarians (`garrison_assignments`, `barbarian_response_step`). Combat
//! moves go through `tactical_step`. Peaceful units go through
//! `peacetime_step` (exploration with `exploration_goal`/`explore_step`,
//! village collection, patrols, disembarking, modernization and the special
//! improver).
//!
//! Moved verbatim out of the main `impl BasicAi` block in `ai.rs`
//! (2026-11-05). Methods the rest of the controller calls are `pub(super)`;
//! the code is otherwise unchanged.

use super::*;
use std::cell::RefCell;

struct BoardVillageCache {
    tiles: crate::world::TileGridWeak,
    sites: Vec<(Pos, bool)>,
}

thread_local! {
    static EXPLORE_RING_SEEN: RefCell<(u32, Vec<u32>)> = const { RefCell::new((0, Vec::new())) };
    static BOARD_VILLAGE_CACHE: RefCell<Option<BoardVillageCache>> = const { RefCell::new(None) };
}

fn with_board_village_sites<R>(g: &Game, f: impl FnOnce(&[(Pos, bool)]) -> R) -> R {
    BOARD_VILLAGE_CACHE.with(|cell| {
        let mut slot = cell.borrow_mut();
        let hit = slot
            .as_ref()
            .is_some_and(|cached| cached.tiles.matches(&g.map.tiles));
        if !hit {
            let goody_hut = crate::name!("goody_hut");
            let meteor_goody = crate::name!("meteor_goody");
            let mut sites = Vec::new();
            for tile in g.map.tiles.values() {
                if let Some(imp) = tile.improvement {
                    if imp == goody_hut {
                        sites.push((tile.pos, false));
                    } else if imp == meteor_goody {
                        sites.push((tile.pos, true));
                    }
                }
            }
            *slot = Some(BoardVillageCache {
                tiles: g.map.tiles.weak_token(),
                sites,
            });
        }
        f(&slot.as_ref().unwrap().sites)
    })
}

/// Hoisted map-distance mode so tight exploration sweeps avoid repeated sphere
/// and topology dispatch per pair.
#[derive(Clone, Copy)]
enum ExploreDist {
    Cylinder(i32),
    Rectangle,
    General,
}

impl ExploreDist {
    #[inline]
    fn of(map: &crate::world::WorldMap) -> Self {
        if map.sphere().is_none() {
            match map.topology {
                crate::world::Topology::Cylinder => return Self::Cylinder(map.width),
                crate::world::Topology::Rectangle => return Self::Rectangle,
                _ => {}
            }
        }
        Self::General
    }

    #[inline]
    fn dist(self, g: &Game, a: Pos, b: Pos) -> i32 {
        match self {
            Self::Cylinder(w) => crate::hex::wdistance(a, b, w),
            Self::Rectangle => crate::hex::distance(a, b),
            Self::General => g.wdist(a, b),
        }
    }

    #[inline]
    fn capped(self, g: &Game, a: Pos, b: Pos, cap: i32) -> i32 {
        match self {
            Self::Cylinder(w) => crate::hex::wdistance(a, b, w),
            Self::Rectangle => crate::hex::distance(a, b),
            Self::General => g.wdist_capped(a, b, cap),
        }
    }
}

impl SafeHealingTargets {
    pub(super) fn build_blocked_bits(
        g: &Game,
        envelopes: &AttackEnvelopes,
        struck_tiles: &crate::fast_map::FastSet<Pos>,
    ) -> crate::world::TileBits {
        if envelopes.is_empty() && struck_tiles.is_empty() {
            return crate::world::TileBits::default();
        }
        let grid = &g.map.tiles;
        let mut bits = crate::world::TileBits::with_capacity(grid.len());
        for (_, reach) in envelopes.iter() {
            for &pos in reach.iter() {
                if let Some(idx) = grid.index_of(pos) {
                    bits.insert(idx);
                }
            }
        }
        for &pos in struck_tiles {
            if let Some(idx) = grid.index_of(pos) {
                bits.insert(idx);
            }
        }
        bits
    }

    pub(super) fn blocked_bits_for(
        &self,
        g: &Game,
        envelopes: &AttackEnvelopes,
    ) -> &crate::world::TileBits {
        self.blocked_bits
            .get_or_init(|| Self::build_blocked_bits(g, envelopes, &self.struck_tiles))
    }

    pub(super) fn neutral_tiles_for_envelopes(
        &self,
        g: &Game,
        pid: usize,
        envelopes: &AttackEnvelopes,
    ) -> &crate::fast_map::FastSet<Pos> {
        self.neutral_tiles.get_or_init(|| {
            let has_envelopes = !envelopes.is_empty();
            let has_struck = !self.struck_tiles.is_empty();
            let has_blocked = has_envelopes || has_struck;
            let blocked_bits = if has_blocked {
                Some(self.blocked_bits_for(g, envelopes))
            } else {
                None
            };
            self.build_neutral_tiles(g, pid, blocked_bits, |position| {
                (has_struck && self.struck_tiles.contains(&position))
                    || (has_envelopes
                        && envelopes.iter().any(|(_, reach)| reach.contains(&position)))
            })
        })
    }

    #[cfg(test)]
    pub(super) fn neutral_tiles_for(
        &self,
        g: &Game,
        pid: usize,
        covered: &crate::fast_map::FastSet<Pos>,
    ) -> &crate::fast_map::FastSet<Pos> {
        self.neutral_tiles.get_or_init(|| {
            let has_covered = !covered.is_empty();
            let has_struck = !self.struck_tiles.is_empty();
            let has_blocked = has_covered || has_struck;
            let local_bits = if has_blocked {
                let mut bits = crate::world::TileBits::with_capacity(g.map.tiles.len());
                for &pos in covered.iter() {
                    if let Some(idx) = g.map.tiles.index_of(pos) {
                        bits.insert(idx);
                    }
                }
                for &pos in &self.struck_tiles {
                    if let Some(idx) = g.map.tiles.index_of(pos) {
                        bits.insert(idx);
                    }
                }
                Some(bits)
            } else {
                None
            };
            self.build_neutral_tiles(g, pid, local_bits.as_ref(), |position| {
                (has_covered && covered.contains(&position))
                    || (has_struck && self.struck_tiles.contains(&position))
            })
        })
    }

    fn build_neutral_tiles(
        &self,
        g: &Game,
        pid: usize,
        blocked_bits: Option<&crate::world::TileBits>,
        covered_or_struck: impl Fn(Pos) -> bool,
    ) -> crate::fast_map::FastSet<Pos> {
        let tiles_slice = g.map.tiles.values().as_slice();
        let dense_flat = g.map.sphere().is_none()
            && g.map.tiles.is_complete_dense()
            && matches!(
                g.map.topology,
                crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
            );
        let map_width = g.map.width;
        let map_height = g.map.height;
        let wraps = g.map.topology == crate::world::Topology::Cylinder;
        let slot_slice = g.map.tiles.slot_slice();
        let mut neutral_tiles = crate::fast_map::FastSet::default();
        neutral_tiles.reserve(tiles_slice.len());
        let has_blocked = blocked_bits.is_some();
        let (friendly_mask, friendly_healing_mask) = BasicAi::healing_friendly_masks(g, pid);
        let is_friendly = |owner: usize| match friendly_mask {
            Some(mask) => owner < 64 && (mask & (1u64 << owner)) != 0,
            None => owner == pid || g.suzerain_of(owner) == Some(pid),
        };
        let is_friendly_healing = |owner: usize| match friendly_healing_mask {
            Some(mask) => owner < 64 && (mask & (1u64 << owner)) != 0,
            None => {
                owner == pid
                    || (g.players.get(owner).is_some_and(|p| p.is_minor)
                        && g.suzerain_of(owner) == Some(pid))
            }
        };
        let mut last_cid = u32::MAX;
        let mut last_owner: Option<usize> = None;
        for (index, raw_tile) in tiles_slice.iter().enumerate() {
            let position = raw_tile.pos;
            let aligned = if dense_flat && position.1 >= 0 && position.1 < map_height {
                let mut col = position.0 + (position.1 >> 1);
                if wraps {
                    if col < 0 || col >= map_width {
                        col = col.rem_euclid(map_width);
                    }
                    slot_slice[(position.1 * map_width + col) as usize] as usize == index
                } else if col >= 0 && col < map_width {
                    slot_slice[(position.1 * map_width + col) as usize] as usize == index
                } else {
                    false
                }
            } else {
                g.map.tiles.index_of(position) == Some(index)
            };
            let (tile, city_here) = if aligned {
                if raw_tile.owner_city.is_none()
                    && raw_tile.district.is_none()
                    && blocked_bits.is_none_or(|bits| !bits.contains(index))
                    && g.city_id_at_index(index).is_none()
                {
                    neutral_tiles.insert(position);
                    continue;
                }
                (raw_tile, g.city_id_at_index(index))
            } else {
                let Some(tile) = g.map.get(position) else {
                    continue;
                };
                (tile, g.city_at(position))
            };
            let is_blocked = || {
                if aligned {
                    blocked_bits.is_some_and(|bits| bits.contains(index))
                } else {
                    has_blocked && covered_or_struck(position)
                }
            };
            if tile.owner_city.is_none() && city_here.is_none() && tile.district.is_none() {
                if !is_blocked() {
                    neutral_tiles.insert(position);
                }
                continue;
            }
            let is_neutral = if aligned {
                let claim_owner = match tile.owner_city {
                    None => None,
                    Some(cid) => {
                        if cid != last_cid {
                            last_cid = cid;
                            last_owner = g.cities.get(&cid).map(|city| city.owner);
                        }
                        last_owner
                    }
                };
                let friendly_owner = claim_owner.is_some_and(is_friendly);
                let rate = if tile.district.is_some() || city_here.is_some() {
                    20
                } else if let Some(owner) = claim_owner {
                    if is_friendly_healing(owner) {
                        15
                    } else {
                        5
                    }
                } else {
                    10
                };
                !friendly_owner && rate == 10
            } else {
                BasicAi::healing_priority(g, pid, position, tile.owner_city, city_here)
                    == Some(HealingPriority::Neutral)
            };
            if !is_neutral {
                continue;
            }
            let garrisoned = city_here.is_some()
                || (tile.district.is_some() && g.defending_district_at(position).is_some());
            if garrisoned || !is_blocked() {
                neutral_tiles.insert(position);
            }
        }
        neutral_tiles
    }
}
use crate::shared_sort::SharedSort;

#[derive(Clone, Copy, PartialEq, Eq)]
enum HealingPriority {
    City,
    Friendly,
    Neutral,
}

impl BasicAi {
    /// A remembered capture objective is actionable only while the city still
    /// belongs to a hostile civilization. It can be retained before a formal
    /// declaration, but never pulls a unit through a peace treaty.
    pub(crate) fn capture_objective_target(&self, g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        if !self.unit_objective_memory {
            return None;
        }
        let objective = self.unit_memories.borrow().get(&uid)?.objective?;
        let UnitObjective::CaptureCity { city, target, .. } = objective;
        g.cities
            .get(&city)
            .filter(|known| {
                known.owner != pid
                    && known.pos == target
                    && g.is_at_war(pid, known.owner)
                    && !AdvancedAi::native_revolt_retaking_would_not_hold(g, pid, known.id)
            })
            .map(|_| target)
    }

    /// Remember that entering `position` would expose this unit to a serious
    /// counterattack. The warning always survives briefly; it becomes a real
    /// retreat when that damage would cross the controller's own withdrawal
    /// floor.
    pub(crate) fn remember_dangerous_approach(
        &self,
        g: &Game,
        uid: u32,
        position: Pos,
        expected_damage: f64,
    ) -> bool {
        if !self.unit_objective_memory || !expected_damage.is_finite() || expected_damage <= 0.0 {
            return false;
        }
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        let expected_damage = expected_damage.ceil().clamp(0.0, u32::MAX as f64) as u32;
        let withdraw_floor = self.w.withdraw_hp.round();
        let requires_retreat =
            expected_damage as f64 >= (f64::from(unit.hp) - withdraw_floor).max(0.0);
        let mut memories = self.unit_memories.borrow_mut();
        let memory = memories.entry(uid).or_default();
        memory.danger = Some(UnitDangerMemory {
            position,
            expected_damage,
            observed_turn: g.turn,
            expires_turn: g.turn.saturating_add(UNIT_DANGER_MEMORY_TURNS),
        });
        if requires_retreat {
            let until = g.turn.saturating_add(UNIT_RETREAT_TURNS);
            memory.retreat_until = Some(memory.retreat_until.unwrap_or(until).max(until));
        }
        requires_retreat
    }

    /// The largest single blow anything the controller can see would land on
    /// `uid` at `position` next turn, at the top of the engine's damage roll
    /// and under the engine's own ceiling on one blow. A unit whose hit points
    /// do not exceed this is one attack from being removed from the board.
    pub(super) fn killing_blow(
        g: &Game,
        pid: usize,
        uid: u32,
        position: Pos,
        envelopes: &[(u32, std::sync::Arc<EnvelopeReach>)],
    ) -> f64 {
        (Self::incoming_damage(g, pid, uid, position, envelopes).worst * COMBAT_ROLL_MAX)
            .min(MAX_SINGLE_BLOW)
    }

    fn evacuation_tile(
        g: &Game,
        pid: usize,
        uid: u32,
        position: Pos,
        danger: Option<Pos>,
        envelopes: &[(u32, std::sync::Arc<EnvelopeReach>)],
    ) -> Option<EvacuationTile> {
        g.map.get(position)?;
        let city = g.city_at(position).is_some_and(|city| {
            let owner = g.cities[&city].owner;
            owner == pid || g.suzerain_of(owner) == Some(pid)
        });
        Some(EvacuationTile {
            position,
            incoming: Self::evacuation_incoming_damage(g, pid, uid, position, envelopes),
            healing: g.healing_location(pid, position).rate(),
            city,
            distance_from_danger: danger.map_or(0, |danger| g.wdist(position, danger)),
        })
    }

    /// Order recovery ground by safety before all the softer preferences.
    /// When two tiles are equally safe, better healing, a City Center, and
    /// greater distance from the recorded danger break the tie in that order.
    pub(super) fn evacuation_tile_cmp(left: &EvacuationTile, right: &EvacuationTile) -> Ordering {
        // An exponential estimate can underflow to signed zero. Normalize the
        // entire negligible band so a `-0.0` cannot beat an equally safe City
        // Center before healing gets to break the tie.
        let incoming = |tile: &EvacuationTile| {
            if tile.incoming.abs() > 1e-9 {
                tile.incoming
            } else {
                0.0
            }
        };
        let left_incoming = incoming(left);
        let right_incoming = incoming(right);
        (left_incoming == 0.0)
            .cmp(&(right_incoming == 0.0))
            .then_with(|| right_incoming.total_cmp(&left_incoming))
            .then(left.healing.cmp(&right.healing))
            .then(left.city.cmp(&right.city))
            .then(left.distance_from_danger.cmp(&right.distance_from_danger))
            .then_with(|| right.position.cmp(&left.position))
    }

    fn evacuation_tile_is_better(candidate: EvacuationTile, holding: EvacuationTile) -> bool {
        Self::evacuation_tile_cmp(&candidate, &holding).is_gt()
    }

    /// First legal step toward healing ground that no observed enemy can attack
    /// next turn. City Centers win before ordinary friendly ground; neutral
    /// ground is a last resort when no safe homeward route exists.
    /// Every tile some hostile envelope covers, unioned once per envelope
    /// table instead of once per recovering unit.
    ///
    /// ★★★★ THE KEY IS THE `Arc` ITSELF, AND THAT IS SOUND RATHER THAN
    /// CONVENIENT. `enemy_attack_envelopes` builds a fresh `Arc` whenever the
    /// envelopes change and hands the same one back on a hit, so pointer
    /// identity says "the same table"; and the entry holds that `Arc`, so the
    /// allocation cannot be freed and reused underneath the comparison while
    /// the cache is alive. The union is the same set `safe_healing_step` used
    /// to rebuild — every recovering unit of one seat-turn shares one board
    /// and therefore one union. It is only asked whether it holds a tile, so
    /// it is hashed rather than sorted.
    #[cfg(test)]
    pub(super) fn covered_tiles(
        &self,
        envelopes: &std::sync::Arc<AttackEnvelopes>,
    ) -> std::sync::Arc<crate::fast_map::FastSet<Pos>> {
        let mut slot = self
            .covered_tiles_cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((table, covered)) = slot.as_ref() {
            if std::sync::Arc::ptr_eq(table, envelopes) {
                return std::sync::Arc::clone(covered);
            }
        }
        let mut tiles = crate::fast_map::FastSet::<Pos>::default();
        let total_entries: usize = envelopes.iter().map(|(_, reach)| reach.len()).sum();
        tiles.reserve(total_entries.min(1024));
        for (_, reach) in envelopes.iter() {
            tiles.extend(reach.iter().copied());
        }
        let covered = std::sync::Arc::new(tiles);
        *slot = Some((
            std::sync::Arc::clone(envelopes),
            std::sync::Arc::clone(&covered),
        ));
        covered
    }

    /// Every hostile City Center and Encampment that could bombard something
    /// this turn, as the tiles they strike from. The district half of
    /// [`Self::anything_can_reach`], hoisted so a whole-map scan pays for the
    /// city walk once rather than once per tile.
    fn district_strike_sources(g: &Game, pid: usize) -> Vec<Pos> {
        g.cities
            .values()
            .filter(|city| city.owner != pid && g.is_at_war(pid, city.owner))
            .flat_map(|city| {
                let centre = (city.wall_hp > 0).then_some(city.pos);
                let districts = g
                    .defending_districts(city)
                    .filter(|state| state.hp > 0 && state.wall_hp > 0 && !state.pillaged)
                    .map(|state| state.pos);
                centre.into_iter().chain(districts)
            })
            .collect()
    }

    /// An observed city and the territory claim beneath it can have
    /// different owners. Check both before giving a city first priority.
    fn healing_priority(
        g: &Game,
        pid: usize,
        position: Pos,
        claim: Option<u32>,
        city_here: Option<u32>,
    ) -> Option<HealingPriority> {
        let friendly = |owner| owner == pid || g.suzerain_of(owner) == Some(pid);
        let friendly_owner = claim
            .and_then(|city| g.cities.get(&city))
            .is_some_and(|city| friendly(city.owner));
        let healing = g.healing_location(pid, position).rate();
        if (friendly_owner && healing < 15) || (!friendly_owner && healing != 10) {
            return None;
        }
        Some(
            if city_here.is_some_and(|city| friendly(g.cities[&city].owner)) {
                HealingPriority::City
            } else if friendly_owner {
                HealingPriority::Friendly
            } else {
                HealingPriority::Neutral
            },
        )
    }

    fn healing_friendly_masks(g: &Game, pid: usize) -> (Option<u64>, Option<u64>) {
        if g.players.len() > 64 {
            return (None, None);
        }
        let mut friendly = 0u64;
        let mut friendly_healing = 0u64;
        for (owner, player) in g.players.iter().enumerate() {
            if owner == pid {
                friendly |= 1u64 << owner;
                friendly_healing |= 1u64 << owner;
            } else if g.suzerain_of(owner) == Some(pid) {
                friendly |= 1u64 << owner;
                if player.is_minor {
                    friendly_healing |= 1u64 << owner;
                }
            }
        }
        (Some(friendly), Some(friendly_healing))
    }

    /// A centre always shelters a garrison. The city set is independent
    /// of which tiles hostile units and districts cover.
    fn healing_cities(g: &Game, pid: usize) -> crate::fast_map::FastSet<Pos> {
        let (friendly_mask, friendly_healing_mask) = Self::healing_friendly_masks(g, pid);
        let is_friendly = |owner: usize| match friendly_mask {
            Some(mask) => owner < 64 && (mask & (1u64 << owner)) != 0,
            None => owner == pid || g.suzerain_of(owner) == Some(pid),
        };
        let is_friendly_healing = |owner: usize| match friendly_healing_mask {
            Some(mask) => owner < 64 && (mask & (1u64 << owner)) != 0,
            None => {
                owner == pid
                    || (g.players.get(owner).is_some_and(|p| p.is_minor)
                        && g.suzerain_of(owner) == Some(pid))
            }
        };
        let eligible = |pos| {
            g.map.get(pos).is_some_and(|tile| {
                let Some(city_here) = g.city_at(pos) else {
                    return false;
                };
                let claim_owner = tile
                    .owner_city
                    .and_then(|city| g.cities.get(&city))
                    .map(|city| city.owner);
                let friendly_owner = claim_owner.is_some_and(is_friendly);
                if !friendly_owner {
                    // With a city here, healing_location returns District (20 != 10),
                    // so !friendly_owner always yields None.
                    return false;
                }
                let _ = is_friendly_healing;
                is_friendly(g.cities[&city_here].owner)
            })
        };
        let mut cities =
            crate::fast_map::FastSet::with_capacity_and_hasher(g.cities.len(), Default::default());
        for position in g.indexed_city_positions() {
            let Some(pos) = position else {
                return g
                    .map
                    .tiles
                    .keys()
                    .copied()
                    .filter(|&p| eligible(p))
                    .collect();
            };
            if eligible(pos) {
                cities.insert(pos);
            }
        }
        cities
    }

    /// The complete set of recovery sites, used when the city search fails.
    ///
    /// ★★★★ THE KEY COVERS EVERY READ, NOT JUST THE OBVIOUS MAP. The exact
    /// hostile-envelope `Arc` protects coverage, while
    /// `Game::healing_target_stamp` changes for every map, city, player, or
    /// diplomacy input used below. The cache entry retains that `Arc`, so
    /// pointer identity cannot be recycled under a live entry. This is one
    /// immutable full-map scan per shared frontier board rather than one per
    /// recovering unit.
    pub(super) fn safe_healing_targets(
        &self,
        g: &Game,
        pid: usize,
        envelopes: &std::sync::Arc<AttackEnvelopes>,
    ) -> std::sync::Arc<SafeHealingTargets> {
        let stamp = g.healing_target_stamp();
        let slot = self.safe_healing_targets_cache.lock();
        if let Some(cached) = slot.as_ref() {
            if cached.pid == pid
                && cached.stamp == stamp
                && std::sync::Arc::ptr_eq(&cached.envelopes, envelopes)
            {
                return std::sync::Arc::clone(&cached.targets);
            }
        }
        drop(slot);

        let strike_sources = Self::district_strike_sources(g, pid);
        // Every tile a district can strike, gathered from each source's own
        // two-tile disk: asking every source about every tile of the map was
        // a globe distance per pair, most of what building these targets cost.
        let mut struck_tiles = crate::fast_map::FastSet::<Pos>::with_capacity_and_hasher(
            strike_sources.len().saturating_mul(19),
            Default::default(),
        );
        for source in &strike_sources {
            g.map.for_each_disk(*source, 2, |position| {
                if !struck_tiles.contains(&position) && g.line_of_sight_from(*source, position) {
                    struck_tiles.insert(position);
                }
            });
        }
        let mut friendly_city_bits = [0u64; 8];
        let mut friendly_city_bits_fit = true;
        let mut friendly_city_count = 0usize;
        let mut friendly_tile_est = 0usize;
        let (friendly_mask, friendly_healing_mask) = Self::healing_friendly_masks(g, pid);
        let is_friendly = |owner: usize| match friendly_mask {
            Some(mask) => owner < 64 && (mask & (1u64 << owner)) != 0,
            None => owner == pid || g.suzerain_of(owner) == Some(pid),
        };
        let is_friendly_healing = |owner: usize| match friendly_healing_mask {
            Some(mask) => owner < 64 && (mask & (1u64 << owner)) != 0,
            None => {
                owner == pid
                    || (g.players.get(owner).is_some_and(|p| p.is_minor)
                        && g.suzerain_of(owner) == Some(pid))
            }
        };
        for city in g.cities.values() {
            if is_friendly(city.owner) {
                friendly_city_count += 1;
                friendly_tile_est += city.owned_tiles.len();
                let cid = city.id as usize;
                if cid < 512 {
                    friendly_city_bits[cid >> 6] |= 1u64 << (cid & 63);
                } else {
                    friendly_city_bits_fit = false;
                }
            }
        }
        let any_friendly_city = friendly_city_count > 0;
        let mut cities = crate::fast_map::FastSet::with_capacity_and_hasher(
            friendly_city_count,
            Default::default(),
        );
        let mut friendly_tiles = crate::fast_map::FastSet::with_capacity_and_hasher(
            friendly_tile_est,
            Default::default(),
        );
        let blocked_bits_lock = std::sync::OnceLock::new();
        if any_friendly_city {
            let has_envelopes = !envelopes.is_empty();
            let has_struck = !struck_tiles.is_empty();
            let has_blocked = has_envelopes || has_struck;
            let blocked_bits = if has_blocked {
                Some(blocked_bits_lock.get_or_init(|| {
                    SafeHealingTargets::build_blocked_bits(g, envelopes, &struck_tiles)
                }))
            } else {
                None
            };
            let tiles_slice = g.map.tiles.values().as_slice();
            let dense_flat = g.map.sphere().is_none()
                && g.map.tiles.is_complete_dense()
                && matches!(
                    g.map.topology,
                    crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
                );
            let map_width = g.map.width;
            let map_height = g.map.height;
            let wraps = g.map.topology == crate::world::Topology::Cylinder;
            let slot_slice = g.map.tiles.slot_slice();
            let mut last_cid = u32::MAX;
            let mut last_owner: Option<usize> = None;
            for (index, raw_tile) in tiles_slice.iter().enumerate() {
                if dense_flat {
                    let Some(cid) = raw_tile.owner_city else {
                        continue;
                    };
                    if friendly_city_bits_fit {
                        let c = cid as usize;
                        if c >= 512 || (friendly_city_bits[c >> 6] & (1u64 << (c & 63))) == 0 {
                            continue;
                        }
                    }
                }
                let position = raw_tile.pos;
                let aligned = if dense_flat && position.1 >= 0 && position.1 < map_height {
                    let mut col = position.0 + (position.1 >> 1);
                    if wraps {
                        if col < 0 || col >= map_width {
                            col = col.rem_euclid(map_width);
                        }
                        slot_slice[(position.1 * map_width + col) as usize] as usize == index
                    } else if col >= 0 && col < map_width {
                        slot_slice[(position.1 * map_width + col) as usize] as usize == index
                    } else {
                        false
                    }
                } else {
                    g.map.tiles.index_of(position) == Some(index)
                };
                if !dense_flat && aligned {
                    let Some(cid) = raw_tile.owner_city else {
                        continue;
                    };
                    if friendly_city_bits_fit {
                        let c = cid as usize;
                        if c >= 512 || (friendly_city_bits[c >> 6] & (1u64 << (c & 63))) == 0 {
                            continue;
                        }
                    }
                }
                let (tile, city_here) = if aligned {
                    (raw_tile, g.city_id_at_index(index))
                } else {
                    let Some(tile) = g.map.get(position) else {
                        continue;
                    };
                    (tile, g.city_at(position))
                };
                let priority = if aligned {
                    let claim_owner = match tile.owner_city {
                        None => None,
                        Some(cid) => {
                            if cid != last_cid {
                                last_cid = cid;
                                last_owner = g.cities.get(&cid).map(|city| city.owner);
                            }
                            last_owner
                        }
                    };
                    let friendly_owner = claim_owner.is_some_and(is_friendly);
                    if !friendly_owner {
                        continue;
                    }
                    let rate = if tile.district.is_some() || city_here.is_some() {
                        20
                    } else if let Some(owner) = claim_owner {
                        if is_friendly_healing(owner) {
                            15
                        } else {
                            5
                        }
                    } else {
                        10
                    };
                    if rate < 15 {
                        continue;
                    }
                    if city_here.is_some_and(|city| is_friendly(g.cities[&city].owner)) {
                        HealingPriority::City
                    } else {
                        HealingPriority::Friendly
                    }
                } else {
                    let Some(priority) =
                        Self::healing_priority(g, pid, position, tile.owner_city, city_here)
                    else {
                        continue;
                    };
                    if priority == HealingPriority::Neutral {
                        continue;
                    }
                    priority
                };
                let garrisoned = city_here.is_some()
                    || (tile.district.is_some() && g.defending_district_at(position).is_some());
                let is_blocked = if aligned {
                    blocked_bits.is_some_and(|bits| bits.contains(index))
                } else {
                    has_blocked
                        && ((has_struck && struck_tiles.contains(&position))
                            || (has_envelopes
                                && envelopes.iter().any(|(_, reach)| reach.contains(&position))))
                };
                if !garrisoned && is_blocked {
                    continue;
                }
                match priority {
                    HealingPriority::City => {
                        cities.insert(position);
                    }
                    HealingPriority::Friendly => {
                        friendly_tiles.insert(position);
                    }
                    HealingPriority::Neutral => {}
                }
            }
        }
        let targets = std::sync::Arc::new(SafeHealingTargets {
            cities,
            friendly_tiles,
            neutral_tiles: std::sync::OnceLock::new(),
            blocked_bits: blocked_bits_lock,
            struck_tiles,
        });
        let mut slot = self.safe_healing_targets_cache.lock();
        *slot = Some(SafeHealingTargetCache {
            pid,
            stamp,
            envelopes: std::sync::Arc::clone(envelopes),
            targets: std::sync::Arc::clone(&targets),
        });
        targets
    }

    fn safe_neutral_healing_step(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        envelopes: &std::sync::Arc<AttackEnvelopes>,
        targets: &SafeHealingTargets,
    ) -> Option<Pos> {
        // When `neutral_tiles` has already been materialized for this turn's
        // target table, reuse its cached reverse field directly. Otherwise,
        // almost every unit retreating to neutral ground is 1–4 hexes from a
        // safe unowned tile; bounded forward BFS settles it without building
        // an ~800-tile `covered_tiles` set, a ~3,200-tile `neutral_tiles` set,
        // or a whole-map reverse distance field.
        if let Some(neutral_tiles) = targets.neutral_tiles.get() {
            return g.route_step_to_any(uid, neutral_tiles);
        }
        let has_struck = !targets.struck_tiles.is_empty();
        let has_envelopes = !envelopes.is_empty();
        let blocked_bits =
            (has_struck || has_envelopes).then(|| targets.blocked_bits_for(g, envelopes));
        let dense_bits = g.map.tiles.is_complete_dense();
        if let Some(found) = g.first_route_step_bounded(uid, 12, |index, pos, tile| {
            if tile.district.is_some() || g.city_id_at_index(index).is_some() {
                return false;
            }
            if tile
                .owner_city
                .is_some_and(|cid| g.cities.contains_key(&cid))
            {
                return false;
            }
            if let Some(bits) = blocked_bits {
                if dense_bits {
                    return !bits.contains(index);
                }
                if bits.contains(index) {
                    return false;
                }
                if g.map.tiles.index_of(pos) != Some(index) {
                    if has_struck && targets.struck_tiles.contains(&pos) {
                        return false;
                    }
                    if has_envelopes && envelopes.iter().any(|(_, reach)| reach.contains(&pos)) {
                        return false;
                    }
                }
            }
            true
        }) {
            return found;
        }
        g.route_step_to_any(uid, targets.neutral_tiles_for_envelopes(g, pid, envelopes))
    }

    pub(super) fn safe_healing_step(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        envelopes: &std::sync::Arc<AttackEnvelopes>,
    ) -> Option<Pos> {
        if g.units.get(&uid).is_none_or(|u| u.moves_left <= 0.0) {
            return None;
        }
        // A route to a city settles the choice. Only the other two
        // priorities need a map scan and the coverage of hostile sources.
        // Keep the movement check after choosing the first route.
        let _memo = g.scoped_movement_query_memo();
        let cached_targets = {
            let stamp = g.healing_target_stamp();
            let slot = self.safe_healing_targets_cache.lock();
            slot.as_ref()
                .filter(|cached| {
                    cached.pid == pid
                        && cached.stamp == stamp
                        && std::sync::Arc::ptr_eq(&cached.envelopes, envelopes)
                })
                .map(|cached| std::sync::Arc::clone(&cached.targets))
        };
        if let Some(targets) = cached_targets {
            return g
                .route_step_to_any(uid, &targets.cities)
                .or_else(|| g.route_step_to_any(uid, &targets.friendly_tiles))
                .or_else(|| self.safe_neutral_healing_step(g, pid, uid, envelopes, &targets))
                .filter(|next| g.can_move(uid, *next));
        }
        let cities = Self::healing_cities(g, pid);
        let step_to_city = (!cities.is_empty())
            .then(|| g.route_step_to_any(uid, &cities))
            .flatten();
        step_to_city
            .or_else(|| {
                let targets = self.safe_healing_targets(g, pid, envelopes);
                debug_assert_eq!(targets.cities, cities);
                let step_to_friendly = (!targets.friendly_tiles.is_empty())
                    .then(|| g.route_step_to_any(uid, &targets.friendly_tiles))
                    .flatten();
                step_to_friendly
                    .or_else(|| self.safe_neutral_healing_step(g, pid, uid, envelopes, &targets))
            })
            .filter(|next| g.can_move(uid, *next))
    }

    /// Resolve both the first safe healing step and attack envelopes exact on
    /// `here`, every position in `reachable`, and that healing step, avoiding
    /// full-world envelope floods whenever a city route or bounded local
    /// neutral refuge settles the choice.
    fn safe_healing_step_with_local_envelopes(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        here: Pos,
        reachable: &[Pos],
    ) -> (std::sync::Arc<AttackEnvelopes>, Option<Pos>) {
        let mut max_r = 0i32;
        for &pos in reachable {
            max_r = max_r.max(g.wdist(here, pos));
        }
        if g.units.get(&uid).is_none_or(|u| u.moves_left <= 0.0) {
            let env = if reachable.is_empty() {
                super::attack_envelopes::empty_attack_envelopes()
            } else {
                self.enemy_attack_envelopes_for_disk(g, pid, here, max_r)
            };
            return (env, None);
        }
        let _memo = g.scoped_movement_query_memo();
        let cities = Self::healing_cities(g, pid);
        if !cities.is_empty() {
            if let Some(raw_step) = g.route_step_to_any(uid, &cities) {
                let step = g.can_move(uid, raw_step).then_some(raw_step);
                let env = if reachable.is_empty() {
                    match step {
                        Some(pos) => self.enemy_attack_envelopes_for_tile(g, pid, pos),
                        None => super::attack_envelopes::empty_attack_envelopes(),
                    }
                } else {
                    let radius = step.map_or(max_r, |pos| max_r.max(g.wdist(here, pos)));
                    self.enemy_attack_envelopes_for_disk(g, pid, here, radius)
                };
                return (env, step);
            }
            let envelopes = self.enemy_attack_envelopes(g, pid);
            let step = self.safe_healing_step(g, pid, uid, &envelopes);
            return (envelopes, step);
        }
        // When `pid` has no friendly cities (for example barbarians or a
        // cityless seat), `safe_healing_targets` produces empty `cities` and
        // `friendly_tiles` and goes straight to `first_route_step_bounded(uid, 12, ...)`.
        // Because BFS depth `d` only visits tiles within `wdist <= d`, disk
        // envelopes and local district strikes settle almost every retreat
        // without computing envelopes for distant fronts.
        let (friendly_mask, _) = Self::healing_friendly_masks(g, pid);
        let any_friendly_city = g.cities.values().any(|city| match friendly_mask {
            Some(mask) => city.owner < 64 && (mask & (1u64 << city.owner)) != 0,
            None => city.owner == pid || g.suzerain_of(city.owner) == Some(pid),
        });
        if !any_friendly_city
            && !self.envelope_cache_across_own_moves
            && g.map.sphere().is_none()
            && g.map.topology == crate::world::Topology::Cylinder
            && !g.map.turns_over()
        {
            let first_depth = max_r.clamp(4, 12);
            let depths: &[i32] = if first_depth < 12 {
                &[first_depth, 12]
            } else {
                &[12]
            };
            for &depth in depths {
                let disk_r = depth.max(max_r);
                let envelopes = self.enemy_attack_envelopes_for_disk(g, pid, here, disk_r);
                let mut struck_tiles = crate::fast_map::FastSet::<Pos>::default();
                if g.war_mask_cached(pid) != Some(0) {
                    let source_limit = depth + 2;
                    for city in g.cities.values() {
                        if city.owner == pid || !g.is_at_war(pid, city.owner) {
                            continue;
                        }
                        if city.wall_hp > 0 && g.wdist(city.pos, here) <= source_limit {
                            g.map.for_each_disk(city.pos, 2, |position| {
                                if !struck_tiles.contains(&position)
                                    && g.line_of_sight_from(city.pos, position)
                                {
                                    struck_tiles.insert(position);
                                }
                            });
                        }
                        for state in g.defending_districts(city) {
                            if state.hp > 0
                                && state.wall_hp > 0
                                && !state.pillaged
                                && g.wdist(state.pos, here) <= source_limit
                            {
                                g.map.for_each_disk(state.pos, 2, |position| {
                                    if !struck_tiles.contains(&position)
                                        && g.line_of_sight_from(state.pos, position)
                                    {
                                        struck_tiles.insert(position);
                                    }
                                });
                            }
                        }
                    }
                }
                let has_struck = !struck_tiles.is_empty();
                let has_envelopes = !envelopes.is_empty();
                if let Some(found) =
                    g.first_route_step_bounded(uid, depth as u32, |index, pos, tile| {
                        if tile.district.is_some() || g.city_id_at_index(index).is_some() {
                            return false;
                        }
                        if tile
                            .owner_city
                            .is_some_and(|cid| g.cities.contains_key(&cid))
                        {
                            return false;
                        }
                        if has_struck && struck_tiles.contains(&pos) {
                            return false;
                        }
                        if has_envelopes && envelopes.iter().any(|(_, reach)| reach.contains(&pos))
                        {
                            return false;
                        }
                        true
                    })
                {
                    let step = found.filter(|next| g.can_move(uid, *next));
                    return (envelopes, step);
                }
            }
        }
        let envelopes = self.enemy_attack_envelopes(g, pid);
        let step = self.safe_healing_step(g, pid, uid, &envelopes);
        (envelopes, step)
    }

    /// An emergency withdrawal should not preempt a legal attack that leaves
    /// this unit alive outside the remaining enemy envelopes. This is a small
    /// exact forward check, not a combat-score guess: it lets a unit finish a
    /// kill or create a safe trade when that is genuinely better than fleeing.
    /// ``reserve`` is `ranged_hp_reserve`'s answer for this unit: a ranged unit
    /// has not "survived" a trade that leaves it standing but below the hit
    /// points it keeps in hand — that is the near-fatal hit the gene exists to
    /// refuse. Zero for everything else, so nothing else changes.
    pub(super) fn can_survive_by_attacking(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        reserve: i32,
    ) -> bool {
        g.legal_unit_combat_actions(pid, uid)
            .into_iter()
            .any(|action| {
                let mut future = g.speculative_clone();
                if future.apply(pid, &action).is_err() {
                    return false;
                }
                let Some(survivor) = future.units.get(&uid) else {
                    return false;
                };
                let survivor_pos = survivor.pos;
                let survivor_hp = survivor.hp;
                let incoming = if future.city_at(survivor_pos).is_some()
                    || future.defending_district_at(survivor_pos).is_some()
                {
                    Self::movement_hazard_damage(&future, pid, survivor_pos)
                } else {
                    let envelopes = self.enemy_attack_envelopes_for_tile_speculative(
                        &future,
                        pid,
                        survivor_pos,
                    );
                    Self::evacuation_incoming_damage(&future, pid, uid, survivor_pos, &envelopes)
                };
                incoming + f64::from(reserve) < f64::from(survivor_hp)
            })
    }

    /// Spend as much of this turn's legal path as possible reaching chosen
    /// recovery ground. `Game::reachable` and `Game::path_to` decide the same
    /// movement, so this can take a wounded unit all the way into a nearby
    /// city rather than stopping one tile short for no tactical reason.
    pub(crate) fn move_to_evacuation_tile(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> bool {
        let Some(path) = g.path_to(uid, target) else {
            return false;
        };
        // ★★★ A WOUNDED UNIT LEAVES CONTACT THROUGH ITS OWN LINE, which is a
        // crossing and not a sequence of steps: `MoveTo` is the only action
        // that may execute one (see `Game::entry_at`), and stepping it a
        // `Move` at a time stops the casualty dead on the tile its relief is
        // standing on. This is the front-line rotation the old rule made
        // impossible, so it is the first thing to check here.
        if path.iter().any(|step| !g.can_stop(uid, *step)) {
            return self.path_walk_to(g, pid, uid, target);
        }
        let mut moved = false;
        for step in path {
            if !g.can_move(uid, step) || !self.tactical_apply_move(g, pid, uid, step) {
                break;
            }
            moved = true;
            if g.units.get(&uid).is_none_or(|unit| unit.moves_left <= 0.0) {
                break;
            }
        }
        moved
    }

    /// Honor a remembered retreat, or create one immediately when the enemy's
    /// exact next-turn attacks are likely to kill this unit. A retreat selects
    /// reachable recovery ground outside those envelopes whenever possible;
    /// ordinary recovery then holds there until the unit is healthy enough to
    /// resume its campaign objective.
    pub(crate) fn retreat_step(&self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        self.retreat_step_with_killing_blow(g, pid, uid).0
    }

    fn retreat_step_with_killing_blow(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> (Option<bool>, Option<f64>, Option<f64>) {
        if !self.precise_evacuation {
            return (None, None, None);
        }
        if g.is_arena() {
            return (None, None, None);
        }
        let Some(unit) = g.units.get(&uid) else {
            return (None, Some(0.0), None);
        };
        if unit.owner != pid || unit.moves_left <= 0.0 {
            return (None, Some(0.0), None);
        }
        let spec = &g.rules.units[unit.kind];
        if spec.class != "military"
            || spec.domain.as_deref() == Some("air")
            || (!spec.is_melee_capable() && !spec.has_ranged_attack())
        {
            return (None, Some(0.0), None);
        }
        let here = unit.pos;
        let hp = unit.hp;
        let remembered = self.unit_memories.borrow().get(&uid).and_then(|memory| {
            memory
                .retreat_until
                .filter(|until| g.turn < *until)
                .and(memory.danger)
        });
        let garrisoned = g.city_at(here).is_some() || g.defending_district_at(here).is_some();
        let (lethal, incoming_total) = if remembered.is_none() {
            if garrisoned
                && Self::movement_hazard_damage(g, pid, here) <= 0.0
                && g.map.get(here).is_some()
            {
                return (None, Some(0.0), Some(0.0));
            }
            if hp > 0
                && g.war_mask_cached(pid) == Some(0)
                && Self::movement_hazard_damage(g, pid, here) <= 0.0
            {
                let here_inc = g.map.get(here).map(|_| 0.0);
                return (None, Some(0.0), here_inc);
            }
            let here_envelopes = self.enemy_attack_envelopes_for_tile(g, pid, here);
            if hp > 0 && !Self::anything_can_reach(g, pid, here, &here_envelopes) {
                let here_inc = g
                    .map
                    .get(here)
                    .map(|_| Self::movement_hazard_damage(g, pid, here));
                return (None, Some(0.0), here_inc);
            }
            if g.map.get(here).is_none() {
                return (None, None, None);
            }
            let incoming = Self::incoming_damage(g, pid, uid, here, &here_envelopes);
            let killing_blow = if garrisoned {
                0.0
            } else {
                (incoming.worst * COMBAT_ROLL_MAX).min(MAX_SINGLE_BLOW)
            };
            // `veterans-withdraw-early`: the pool is lethal to a veteran once it
            // would leave less than the margin the unit keeps in hand.
            // `ranged-hp-reserve` adds to the same margin: an archer reads the pool
            // as lethal while it would still be left standing, and leaves.
            let ranged_reserve = self.ranged_hp_reserve(g, uid);
            let margin = self.veteran_hp_margin(g, uid) + ranged_reserve;
            let lethal =
                incoming.total > 0.0 && incoming.total + f64::from(margin) >= f64::from(hp);
            if !lethal {
                return (None, Some(killing_blow), Some(incoming.total));
            }
            if self.can_survive_by_attacking(g, pid, uid, ranged_reserve) {
                return (None, Some(killing_blow), Some(incoming.total));
            }
            (true, incoming.total)
        } else {
            let here_envelopes = self.enemy_attack_envelopes_for_tile(g, pid, here);
            let Some(holding) = Self::evacuation_tile(
                g,
                pid,
                uid,
                here,
                remembered.map(|d| d.position),
                &here_envelopes,
            ) else {
                return (None, None, None);
            };
            let ranged_reserve = self.ranged_hp_reserve(g, uid);
            let margin = self.veteran_hp_margin(g, uid) + ranged_reserve;
            let lethal =
                holding.incoming > 0.0 && holding.incoming + f64::from(margin) >= f64::from(hp);
            if lethal && self.can_survive_by_attacking(g, pid, uid, ranged_reserve) {
                return (None, None, Some(holding.incoming));
            }
            (lethal, holding.incoming)
        };

        if lethal {
            let expected_damage = incoming_total.ceil().clamp(1.0, 100.0) as u32;
            let until = g.turn.saturating_add(UNIT_RETREAT_TURNS);
            let mut memories = self.unit_memories.borrow_mut();
            let memory = memories.entry(uid).or_default();
            memory.danger = Some(UnitDangerMemory {
                position: remembered.map_or(here, |danger| danger.position),
                expected_damage,
                observed_turn: g.turn,
                expires_turn: g.turn.saturating_add(UNIT_DANGER_MEMORY_TURNS),
            });
            memory.retreat_until = Some(memory.retreat_until.unwrap_or(until).max(until));
        }

        let danger = self
            .unit_memories
            .borrow()
            .get(&uid)
            .and_then(|memory| memory.danger)
            .map(|danger| danger.position);
        if g.map.get(here).is_none() {
            return (None, None, None);
        }
        let reachable = g.reachable(uid);
        let (envelopes, healing_step) =
            self.safe_healing_step_with_local_envelopes(g, pid, uid, here, &reachable);
        let Some(holding) = Self::evacuation_tile(g, pid, uid, here, danger, &envelopes) else {
            return (None, None, None);
        };
        let mut candidates: Vec<EvacuationTile> = reachable
            .into_iter()
            .filter_map(|position| Self::evacuation_tile(g, pid, uid, position, danger, &envelopes))
            .collect();
        if let Some(step) = healing_step {
            if let Some(candidate) = Self::evacuation_tile(g, pid, uid, step, danger, &envelopes) {
                candidates.push(candidate);
            }
        }
        let next = candidates.into_iter().max_by(Self::evacuation_tile_cmp);
        let acted = match next {
            Some(next)
                if Self::evacuation_tile_is_better(next, holding)
                    || (lethal && next.incoming <= holding.incoming + 1e-9) =>
            {
                Some(
                    self.move_to_evacuation_tile(g, pid, uid, next.position)
                        || self.fortify_or_stop(g, pid, uid),
                )
            }
            _ => Some(self.fortify_or_stop(g, pid, uid)),
        };
        (acted, None, None)
    }

    /// What a candidate tile is worth against the fact that this unit has been
    /// going in circles. Nothing at all for a unit that is getting somewhere —
    /// which is almost every unit, almost always — and for one that is not, a
    /// flat charge for every tile of the footprint it keeps re-entering,
    /// including the one it is standing on. Any tile outside the loop is
    /// thereby worth `LIVELOCK_ESCAPE_VALUE` more than any tile inside it.
    pub(crate) fn livelock_penalty(&self, uid: u32, tile: Pos) -> f64 {
        match self.unit_motion.get(&uid) {
            Some(motion) if motion.looping && motion.tiles.contains(&tile) => {
                -LIVELOCK_ESCAPE_VALUE
            }
            _ => 0.0,
        }
    }

    /// Hit points a promoted unit keeps in hand before it withdraws, or 0
    /// while `veteran_retreat_margin` is off. See that field.
    pub(crate) fn veteran_hp_margin(&self, g: &Game, uid: u32) -> i32 {
        if !self.veteran_retreat_margin {
            return 0;
        }
        let promotions = g.units.get(&uid).map_or(0, |unit| unit.promotions.len()) as i32;
        (promotions * VETERAN_HP_PER_PROMOTION).min(VETERAN_HP_MARGIN_CAP)
    }

    /// `ranged-hp-reserve`: `RANGED_HP_RESERVE` for a ranged unit that is not a
    /// siege piece and not aircraft, else 0. Zero while the gene is off.
    pub(crate) fn ranged_hp_reserve(&self, g: &Game, uid: u32) -> i32 {
        if !self.ranged_hp_reserve {
            return 0;
        }
        let Some(unit) = g.units.get(&uid) else {
            return 0;
        };
        let Some(spec) = g.rules.units.get(unit.kind.as_str()) else {
            return 0;
        };
        if spec.has_ranged_attack() && !spec.siege && spec.domain.as_deref() != Some("air") {
            RANGED_HP_RESERVE
        } else {
            0
        }
    }

    /// 1-ply positional search for wartime marching: score each candidate
    /// tile (stay put or any legal neighbor) by progress toward the target,
    /// adjacent friendly support, and expected incoming damage; take the best.
    pub(super) fn tactical_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
        enemy_ids: &[usize],
        attack_range: i32,
    ) -> bool {
        // Get out of the water before marching anywhere. The penalty in
        // `score` below stops a unit WALKING INTO the sea, but it cannot
        // recover one already out there: every neighbour of a tile in open
        // water is also water, so a uniform penalty cancels and the unit keeps
        // swimming toward the objective. This is the half that reaches the
        // eleven-of-twelve afloat on run `civvis-20260803T130831Z`.
        //
        // It sits in `tactical_step` rather than `military_step` because the
        // Advanced campaign path calls `tactical_step` directly and would
        // otherwise miss the rule entirely — the same "reachable only on one
        // path" mistake that left the #955 defence layer inert.
        if self.come_ashore
            && g.rules.units[g.units[&uid].kind].domain.as_deref() != Some("sea")
            && g.is_embarked(&g.units[&uid])
            && self.disembark_step(g, pid, uid)
        {
            return true;
        }
        let upos = g.units[&uid].pos;
        let u = &g.units[&uid];
        let prefer_dry = self.come_ashore && g.rules.units[u.kind].domain.as_deref() != Some("sea");
        let doctrine = Self::unit_doctrine(g, uid);
        let (preferred_range, progress, threat_caution) = match doctrine {
            UnitDoctrine::Recon => (2, 0.60, 1.35),
            UnitDoctrine::Assault => (1, 1.15, 1.00),
            UnitDoctrine::Mobile => (1, 1.40, 0.80),
            UnitDoctrine::Ranged => (attack_range.max(1), 0.90, 1.15),
            UnitDoctrine::Siege => (attack_range.max(1), 0.80, 1.25),
            UnitDoctrine::Support | UnitDoctrine::Carrier => (2, 0.65, 1.40),
            UnitDoctrine::AirDefense | UnitDoctrine::AirStrike => (attack_range.max(1), 1.0, 1.0),
        };
        // A memory entry is an observation, not privileged map knowledge.
        // Only the durable warning uses enemies this civilization can actually
        // see now.
        let danger_hostiles: Vec<u32> = if self.unit_objective_memory {
            g.units
                .values()
                .filter(|enemy| {
                    enemy_ids.contains(&enemy.owner) && g.unit_visible_to(enemy.id, pid)
                })
                .map(|enemy| enemy.id)
                .collect()
        } else {
            Vec::new()
        };
        let movement_risk =
            (!self.legacy_movement).then(|| self.movement_risk_frame(g, pid, uid, target));
        let score = |g: &Game, tile: Pos| -> f64 {
            let depth_error = (g.wdist(tile, target) - preferred_range).abs();
            let mut s = -3.0 * progress * depth_error as f64;
            let mut adjacent_support = 0;
            for n in g.nbrs(tile) {
                for oid in g.unit_ids_at(n) {
                    let o = &g.units[oid];
                    if g.rules.units[o.kind].class != "military" {
                        continue;
                    }
                    if o.owner == pid && *oid != uid {
                        adjacent_support += 1;
                    } else if self.legacy_movement && enemy_ids.contains(&o.owner) {
                        let attack = effective_strength(g.unit_strength(o, false), o.hp);
                        let defense = effective_strength(g.unit_strength(u, true), u.hp);
                        s -= self.w.mv_threat
                            * threat_caution
                            * 30.0
                            * ((attack - defense) / 25.0).exp();
                    }
                }
            }
            // A pair of neighbors is enough to hold a coherent line. Giving
            // every extra adjacent unit the full bonus makes dense armies
            // refuse to leave their initial cluster even when a safe campaign
            // route is open.
            s += self.w.mv_support * adjacent_support.min(2) as f64;
            if let Some(risk) = &movement_risk {
                s += risk.score(g, pid, uid, tile, self.w.mv_threat * threat_caution);
            }
            // ⭐ The score above has no terrain term at all, and open water is
            // doubly attractive because of it: a sea tile is usually the
            // geometrically shorter road to an objective across a bay, AND it
            // carries no adjacent-enemy threat because the enemies are on
            // land. So the safest, fastest route was always the sea — and an
            // embarked land unit cannot attack (`Game::apply` refuses it),
            // cannot fortify, and defends at the era's flat
            // `embarked_strength` instead of its own.
            //
            // This is the wartime mover, and it is the one that mattered: on
            // live run `civvis-20260803T130831Z` at t174, eleven of twelve land
            // combat units were afloat while the capital sat at 179/200 damage,
            // and the journal read "A land force of 12 will advance | objective
            // (22,21)" — an objective on our OWN landmass. They were not
            // crossing to reach it; they were swimming along it.
            //
            // Sized to outweigh the few tiles of `depth_error` a detour around
            // a bay costs, without removing the option: `route_step` below is
            // untouched, so a real crossing still happens when the land route
            // does not exist.
            if prefer_dry && g.map.get(tile).is_some_and(|t| g.rules.is_water(t)) {
                s -= WATER_MARCH_PENALTY;
            }
            // `risk-is-priced`: the chance the unit dies here times its
            // price, in this score's units. Zero with the gene off. See
            // `advanced/priced_risk.rs`.
            s -= self.priced_risk_cost(g, uid, tile, self.w.mv_threat * threat_caution);
            s + self.livelock_penalty(uid, tile)
        };
        let stay = score(g, upos);
        let holding_role_position = g.wdist(upos, target) == preferred_range;
        let within_minor_front = |position: Pos| {
            !self.minor
                || (self.barb && self.barbarian_tactics)
                || Self::minor_home(g, pid)
                    .is_some_and(|home| g.wdist(home, position) <= MINOR_DEFENSE_RADIUS)
        };
        let mut best: Option<(f64, Pos)> = None;
        // `risk-is-priced`: the best tile its refusal took away, for the
        // journal. `None` with the gene off.
        let mut refused: Option<(f64, Pos, advanced::priced_risk::Refusal)> = None;
        for n in g.nbrs(upos) {
            if !within_minor_front(n) || !g.can_move(uid, n) {
                continue;
            }
            let sc = score(g, n);
            if let Some(refusal) = self.priced_risk_refusal(g, uid, upos, n) {
                if refused
                    .as_ref()
                    .is_none_or(|(b, bp, _)| (sc, n) > (*b, *bp))
                {
                    refused = Some((sc, n, refusal));
                }
                continue;
            }
            if best.map(|(b, bp)| (sc, n) > (b, bp)).unwrap_or(true) {
                best = Some((sc, n));
            }
        }
        if let Some((sc, n, refusal)) = refused {
            if best.is_none_or(|(b, _)| sc > b) {
                self.note_priced_risk_refusal(g, uid, n, &refusal);
            }
        }
        match best {
            Some((sc, n))
                if if holding_role_position {
                    sc > stay + 1e-9
                } else {
                    self.move_beats_holding(g, uid, sc, stay)
                } =>
            {
                if self.unit_objective_memory {
                    let danger = self.projected_counter_damage(g, uid, n, &danger_hostiles);
                    if self.remember_dangerous_approach(g, uid, n, danger) {
                        return self
                            .retreat_step(g, pid, uid)
                            .unwrap_or_else(|| self.fortify_or_stop(g, pid, uid));
                    }
                }
                // ⚠ Through `path_move`, never `g.apply` directly: a unit with
                // movement left is stepped again this same turn, and a raw
                // apply records nothing — so round two happily re-entered the
                // tile round one just left. Net zero ground, TWO emitted
                // orders, and on the Civilization VI side the second usually
                // lands as a MOVE_TO of the unit's own tile: 217 of 217
                // refused moves on run civvis-20260801T224944Z were exactly
                // that, out-and-back pairs from this call site.
                self.tactical_apply_move(g, pid, uid, n)
            }
            _ => {
                // Long-range search is the fallback, not the hot path: most
                // turns keep the original cheap local tactic, while a unit at
                // a genuine obstacle can take the first safe detour step.
                let n = match g.route_step(uid, target, preferred_range) {
                    Some(n) if within_minor_front(n) && g.can_move(uid, n) => n,
                    _ => return false,
                };
                // `risk-is-priced`: never with the gene off.
                if self.priced_risk_refuses(g, uid, upos, n) {
                    return false;
                }
                let routed = score(g, n) + 2.5;
                if !self.move_beats_holding(g, uid, routed, stay) {
                    return false;
                }
                if self.unit_objective_memory {
                    let danger = self.projected_counter_damage(g, uid, n, &danger_hostiles);
                    if self.remember_dangerous_approach(g, uid, n, danger) {
                        return self
                            .retreat_step(g, pid, uid)
                            .unwrap_or_else(|| self.fortify_or_stop(g, pid, uid));
                    }
                }
                self.tactical_apply_move(g, pid, uid, n)
            }
        }
    }

    pub(crate) fn move_beats_holding(
        &self,
        g: &Game,
        uid: u32,
        candidate: f64,
        holding: f64,
    ) -> bool {
        let initiative = if g.units[&uid].moved {
            0.0
        } else {
            FIRST_MOVE_SCORE_BONUS
        };
        candidate + initiative > holding + 1e-9
    }

    /// Apply one pathing move while refusing to undo this unit's immediately
    /// preceding path step in the same turn. Waiting in a dead end preserves
    /// real progress for the auditor, and next turn's route can back out once
    /// before choosing a different greedy branch.
    /// Take a tactical step that has already been selected and validated by
    /// the caller, recording it when `recorded_tactical_step` is on.
    ///
    /// The flag is the whole gate. Off — every tournament entrant, every
    /// replayed ladder, and the frozen `advanced_v1` anchor — this is the
    /// historical raw `g.apply(Move)` and nothing about the step changes. On,
    /// which only the Civilization VI bridge does, the step goes through
    /// `path_move` so the same-turn reversal guard can see it. `path_move`
    /// can additionally refuse a step that the raw apply would have taken
    /// (a reversal, a retread, a minor leaving its defense area); that
    /// asymmetry is the point of the fix, and it is exactly why the anchor
    /// must not be exposed to it.
    pub(crate) fn tactical_apply_move(&self, g: &mut Game, pid: usize, uid: u32, to: Pos) -> bool {
        if !self.recorded_tactical_step {
            return g.apply(pid, &Action::Move { unit: uid, to }).is_ok();
        }
        self.path_move(g, pid, uid, to)
    }

    /// Improvements this particular unit can actually spend one of its own
    /// charges to create on `pos`. Builders use `builder_buildable`; the few
    /// military uniques that carry build charges instead name their actions in
    /// their unit rule. Keeping the intersection here makes every caller obey
    /// the same placement, ownership, Open Borders, and civilization checks.
    pub(crate) fn special_unit_improvements(g: &Game, pid: usize, uid: u32, pos: Pos) -> Vec<Name> {
        let Some(unit) = g.units.get(&uid) else {
            return Vec::new();
        };
        if unit.owner != pid || unit.charges <= 0 {
            return Vec::new();
        }
        let builds = &g.rules.units[unit.kind].builds;
        if builds.is_empty() {
            return Vec::new();
        }
        g.valid_improvements_among(pid, pos, Some(builds))
    }

    /// Spend a unique military unit's improvement charge when that is a real
    /// legal job, or walk it toward the nearest reachable job. `None` means
    /// this unit has no such job and lets ordinary military behavior continue.
    ///
    /// This intentionally searches the whole map rather than only owned city
    /// tiles: a Nau's Feitoria is useful precisely because it must be placed in
    /// foreign territory with Open Borders.
    /// Visit every tile `pos != current` on the map where at least one
    /// improvement in `builds` is legal for `pid`, handing the caller the
    /// exact `valid_improvements_among(pid, pos, Some(builds))` result while
    /// prefiltering tiles that cannot match any improvement in `builds`.
    pub(crate) fn for_each_special_improver_candidate(
        g: &Game,
        pid: usize,
        builds: &[Name],
        current: Pos,
        mut on_site: impl FnMut(Pos, Vec<Name>),
    ) {
        if builds.is_empty() {
            return;
        }
        let park = crate::name!("national_park");
        let industry = crate::name!("industry");
        let dig = crate::name!("archaeological_dig");
        let shipwreck = crate::name!("shipwreck_excavation");
        let seaside_resort = crate::name!("seaside_resort");

        let mut any_special = false;
        let mut any_water = false;
        let mut any_land = false;
        let mut any_outside = false;
        let mut any_foreign = false;
        let mut any_foreign_no_ob = false;
        let mut any_own = false;
        let mut any_connects_resource = false;
        let mut any_unrestricted_terrain = false;
        let mut allowed_terrains = [crate::name!("unknown"); 16];
        let mut nt = 0usize;
        let mut allowed_features = [crate::name!("unknown"); 16];
        let mut nf = 0usize;

        for &b in builds {
            if b == park || b == industry || b == dig || b == shipwreck {
                any_special = true;
                any_water = true;
                any_land = true;
                any_outside = true;
                any_foreign = true;
                any_foreign_no_ob = true;
                any_own = true;
                any_connects_resource = true;
                any_unrestricted_terrain = true;
                break;
            }
            let Some(spec) = g.rules.improvements.get_interned(b) else {
                any_special = true;
                any_water = true;
                any_land = true;
                any_outside = true;
                any_foreign = true;
                any_foreign_no_ob = true;
                any_own = true;
                any_connects_resource = true;
                any_unrestricted_terrain = true;
                break;
            };
            if spec.water {
                any_water = true;
            } else {
                any_land = true;
            }
            if spec.requires_foreign_territory {
                any_foreign = true;
                if !spec.requires_open_borders {
                    any_foreign_no_ob = true;
                }
            } else {
                any_own = true;
                if spec.can_build_outside_territory {
                    any_outside = true;
                }
            }
            let connects_res = !spec.resources.is_empty()
                || g.rules
                    .resources
                    .values()
                    .any(|r| r.improvement == b.as_str());
            if connects_res {
                any_connects_resource = true;
            }
            if (spec.terrain.is_empty() && spec.feature.is_empty())
                || !spec.feature_after_civic.is_empty()
                || connects_res
                || b == seaside_resort
            {
                any_unrestricted_terrain = true;
            } else if !any_unrestricted_terrain {
                for &t in &spec.terrain {
                    if !allowed_terrains[..nt].contains(&t) {
                        if nt < allowed_terrains.len() {
                            allowed_terrains[nt] = t;
                            nt += 1;
                        } else {
                            any_unrestricted_terrain = true;
                            break;
                        }
                    }
                }
                if !any_unrestricted_terrain {
                    for &f in &spec.feature {
                        if !allowed_features[..nf].contains(&f) {
                            if nf < allowed_features.len() {
                                allowed_features[nf] = f;
                                nf += 1;
                            } else {
                                any_unrestricted_terrain = true;
                                break;
                            }
                        }
                    }
                }
            }
        }

        let players_fit_mask = g.players.len() <= 64;
        let mut eligible_owner_mask = 0u64;
        if !any_special && players_fit_mask {
            for (owner, p) in g.players.iter().enumerate() {
                let own_ok = any_own
                    && (owner == pid
                        || (p.is_minor && !p.is_barbarian && g.suzerain_of(owner) == Some(pid)));
                let foreign_ok = any_foreign
                    && owner != pid
                    && !g.is_at_war(pid, owner)
                    && (any_foreign_no_ob || g.has_open_borders(pid, owner));
                if own_ok || foreign_ok {
                    eligible_owner_mask |= 1u64 << owner;
                }
            }
            if !any_outside && eligible_owner_mask == 0 {
                return;
            }
        }

        let _memo = g.query_memo();
        let allowed_terrains = &allowed_terrains[..nt];
        let allowed_features = &allowed_features[..nf];
        let mut last_cid = u32::MAX;
        let mut last_owner: Option<usize> = None;
        for tile in g.map.tiles.values().as_slice() {
            let position = tile.pos;
            if position == current {
                continue;
            }
            if tile.flooded
                || tile.district.is_some()
                || tile.district_foundation.is_some()
                || tile.wonder.is_some()
                || tile.improvement == Some(park)
            {
                continue;
            }
            if !any_special {
                if tile.improvement.is_some() && (!any_connects_resource || tile.resource.is_none())
                {
                    continue;
                }
                let is_water = g.rules.is_water(tile);
                if (is_water && !any_water) || (!is_water && !any_land) {
                    continue;
                }
                match tile.owner_city {
                    None => {
                        if !any_outside {
                            continue;
                        }
                    }
                    Some(cid) => {
                        if cid != last_cid {
                            last_cid = cid;
                            last_owner = g.cities.get(&cid).map(|c| c.owner);
                        }
                        let Some(owner) = last_owner else {
                            continue;
                        };
                        if players_fit_mask && (eligible_owner_mask & (1u64 << owner)) == 0 {
                            continue;
                        }
                    }
                }
                if !any_unrestricted_terrain
                    && !allowed_terrains.contains(&tile.terrain)
                    && !tile.feature.is_some_and(|f| allowed_features.contains(&f))
                {
                    continue;
                }
            }
            let valid = g.valid_improvements_among(pid, position, Some(builds));
            if !valid.is_empty() {
                on_site(position, valid);
            }
        }
    }

    pub(crate) fn special_improver_step(&self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        let unit = g.units.get(&uid)?;
        if unit.owner != pid || unit.charges <= 0 {
            return None;
        }
        let kind = unit.kind;
        if g.rules.units[kind].builds.is_empty() {
            return None;
        }
        let current = unit.pos;
        let here = g.valid_improvements_among(pid, current, Some(&g.rules.units[kind].builds));
        if let Some(improvement) = Self::best_improvement(g, current, &here) {
            return g
                .apply(
                    pid,
                    &Action::Improve {
                        unit: uid,
                        improvement,
                    },
                )
                .ok()
                .map(|_| true);
        }

        let mut targets = HashSet::new();
        Self::for_each_special_improver_candidate(
            g,
            pid,
            &g.rules.units[kind].builds,
            current,
            |position, _| {
                targets.insert(position);
            },
        );
        if targets.is_empty() {
            return None;
        }
        g.route_step_to_any(uid, &targets).and_then(|to| {
            g.apply(pid, &Action::Move { unit: uid, to })
                .ok()
                .map(|_| true)
        })
    }

    pub(super) fn is_enemy_tile(&self, g: &Game, pos: Pos, enemy_ids: &[usize]) -> bool {
        for oid in g.unit_ids_at(pos) {
            if enemy_ids.contains(&g.units[oid].owner) {
                return true;
            }
        }
        if let Some(cid) = g.city_at(pos) {
            return enemy_ids.contains(&g.cities[&cid].owner);
        }
        false
    }

    /// Assign the bounded barbarian responder to an empty city under local
    /// pressure. `contested-land-first` also uses the deterministic assignment
    /// to price its own frontier garrison, without reviving the removed
    /// major-war treatment.
    pub(super) fn garrison_assignments(
        &self,
        g: &Game,
        pid: usize,
        enemy_ids: &[usize],
    ) -> Vec<(u32, Pos)> {
        let barbarian_response = g
            .barb_pid
            .is_some_and(|barb| enemy_ids.len() == 1 && enemy_ids[0] == barb);
        if (!barbarian_response && !self.contested_land_first) || self.minor || self.barb {
            return Vec::new();
        }
        // A city wants a garrison when something hostile is close enough to
        // reach it and nothing of ours is standing on it. Worst first: the most
        // strength bearing down, then the most damage already taken.
        let mut wanting: Vec<(i64, Pos)> = Vec::new();
        // The roster filters that read the enemy alone (owner, class, scout)
        // are taken once, on the first city that needs them, in roster order.
        // Each city then applies the distance and threat tests in the order
        // it always did, and an enemy's strength is priced once, on the first
        // city it bears down on. Same terms, same order: the same f64 sums.
        let mut pressing: Option<Vec<(&crate::game::Unit, Option<f64>)>> = None;
        let enemy_mask: Option<u64> = if enemy_ids.iter().all(|&id| id < 64) {
            let mut mask = 0u64;
            for &id in enemy_ids {
                mask |= 1u64 << id;
            }
            Some(mask)
        } else {
            None
        };
        for city in g.cities.values().filter(|city| city.owner == pid) {
            let held = g.unit_ids_at(city.pos).iter().any(|uid| {
                let u = &g.units[uid];
                u.owner == pid && g.rules.units[u.kind].class == "military"
            });
            if held {
                continue;
            }
            let enemies = pressing.get_or_insert_with(|| {
                g.units
                    .values()
                    .filter(|enemy| match enemy_mask {
                        Some(mask) => enemy.owner < 64 && (mask & (1u64 << enemy.owner)) != 0,
                        None => enemy_ids.contains(&enemy.owner),
                    })
                    .filter(|enemy| g.rules.units[enemy.kind].class == "military")
                    .filter(|enemy| !Self::is_barbarian_scout(g, enemy.id))
                    .map(|enemy| (enemy, None))
                    .collect()
            });
            let pressure: f64 = enemies
                .iter_mut()
                .filter(|(enemy, _)| g.wdist(enemy.pos, city.pos) <= GARRISON_ALERT_RADIUS)
                .filter(|(enemy, _)| {
                    Some(enemy.owner) != g.barb_pid
                        || self.barbarian_raider_counts_as_threat(g, pid, enemy)
                })
                .map(|(enemy, strength)| {
                    *strength.get_or_insert_with(|| {
                        effective_strength(g.unit_strength(enemy, true), enemy.hp)
                    })
                })
                .sum();
            if pressure <= 0.0 {
                // `contested_land_first`: a frontier city holds a garrison in
                // peacetime too — below any live pressure, the city nearest
                // the neighbour first. See `advanced/contested_land.rs`.
                if let Some(distance) = self.contested_frontier_distance(g, pid, city.pos) {
                    let radius = advanced::contested_land::CONTESTED_LAND_FRONTIER_RADIUS;
                    wanting.push((i64::from(radius - distance), city.pos));
                }
                continue;
            }
            wanting.push((pressure as i64 * 1_000 + city.hp.max(0) as i64, city.pos));
        }
        if wanting.is_empty() {
            return Vec::new();
        }
        wanting.sort_by_shared(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));

        let responders: Vec<(u32, Pos)> = g
            .units
            .values()
            .filter(|unit| unit.owner == pid)
            .filter(|unit| {
                let spec = &g.rules.units[unit.kind];
                spec.class == "military" && matches!(spec.domain.as_deref(), None | Some("land"))
            })
            .filter(|unit| !self.recovering_units.contains(&unit.id))
            .map(|unit| (unit.id, unit.pos))
            .collect();
        debug_assert!(responders.windows(2).all(|w| w[0].0 < w[1].0));
        // Same bound as the field response, for the same reason, and shared
        // with it: between them the two mechanisms never claim more than half.
        let cap =
            ((responders.len() as f64 * BARBARIAN_RESPONSE_MAX_SHARE).floor() as usize).max(1);

        let mut assigned: Vec<(u32, Pos)> = Vec::new();
        for (_, city) in wanting {
            if assigned.len() >= cap {
                break;
            }
            // One unit per city. A second body on the tile adds nothing a city's
            // own defence does not already do; the rest are better in the field.
            let Some((_, defender)) = responders
                .iter()
                .filter(|&&(id, _)| !assigned.iter().any(|&(taken, _)| taken == id))
                .map(|&(id, pos)| (g.wdist(pos, city), id))
                .filter(|&(distance, _)| distance <= BARBARIAN_RESPONSE_RECALL_RANGE)
                .min()
            else {
                continue;
            };
            assigned.push((defender, city));
        }
        assigned
    }

    /// Walk a barbarian responder to its assigned city and hold it. Standing
    /// on the tile IS the job, so arriving means fortifying rather than
    /// looking for a fight.
    pub(crate) fn barbarian_garrison_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        enemy_ids: &[usize],
    ) -> bool {
        GARRISON_STEP_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some((_, city)) = self
            .garrison_assignments(g, pid, enemy_ids)
            .into_iter()
            .find(|(defender, _)| *defender == uid)
        else {
            return false;
        };
        if g.units[&uid].pos == city {
            return self.fortify_or_stop(g, pid, uid);
        }
        self.step_toward(g, pid, uid, city) || self.fortify_or_stop(g, pid, uid)
    }

    pub(crate) fn barbarian_presence_at_home_for_controller(
        &self,
        g: &Game,
        pid: usize,
        camp_radius: i32,
    ) -> bool {
        Self::barbarian_presence_at_home_inner(
            g,
            pid,
            camp_radius,
            self.naval_threat_triage,
            self.enemy_of_my_enemy && !self.minor && !self.barb,
        )
    }

    /// A harmless ship is not a strategic alarm, but a legal shot into it is
    /// still a useful three-XP drill for a ranged unit already in position.
    /// This never creates a chase: admission requires a shot legal right now.
    pub(crate) fn has_harmless_naval_xp_shot(&self, g: &Game, pid: usize, uid: u32) -> bool {
        if !self.naval_threat_triage {
            return false;
        }
        let Some(shooter) = g.units.get(&uid).filter(|unit| unit.owner == pid) else {
            return false;
        };
        if !g.rules.units[shooter.kind].has_ranged_attack() {
            return false;
        }
        let frames = (g.player_vision_frame(pid), g.visibility_viewers(pid));
        let range = g.unit_attack_range(uid);
        g.units.values().any(|target| {
            Some(target.owner) == g.barb_pid
                && Self::is_barbarian_raider(g, target)
                && g.rules.units[target.kind].domain.as_deref() == Some("sea")
                && g.wdist(shooter.pos, target.pos) <= range
                && g.ranged_order_is_legal(pid, uid, target.pos, &frames.0, &frames.1)
                && !Self::naval_raider_can_deal_serious_damage(g, pid, target)
        })
    }

    /// A bounded credit makes a one-damage but experience-bearing shot clear
    /// the ordinary strength threshold. Kills and serious targets remain worth
    /// orders of magnitude more in the exact tactical evaluator.
    pub(crate) fn harmless_naval_xp_bonus(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        target: Pos,
        ranged: bool,
    ) -> f64 {
        if !self.naval_threat_triage || !ranged {
            return 0.0;
        }
        let harmless_ship = g.unit_ids_at(target).iter().any(|other| {
            let unit = &g.units[other];
            Some(unit.owner) == g.barb_pid
                && Self::is_barbarian_raider(g, unit)
                && g.rules.units[unit.kind].domain.as_deref() == Some("sea")
                && !Self::naval_raider_can_deal_serious_damage(g, pid, unit)
        });
        if harmless_ship && g.units.get(&uid).is_some_and(|unit| unit.owner == pid) {
            10.0
        } else {
            0.0
        }
    }

    /// Answer a measured barbarian threat to our own cities with the nearest
    /// sufficient units before the offensive claims them.
    ///
    /// Deliberately NOT a gene. The genome is pinned at 40 and a committed
    /// champion rides that exact length, so the constants below ship fixed and
    /// earn a gene later if measurement says they matter.
    pub(crate) fn barbarian_response_objective(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        enemy_ids: &[usize],
    ) -> Option<Pos> {
        // City-states already guard home and barbarians have no homeland to
        // defend. The dedicated response owns exactly the barbarian seat.
        let barb = g.barb_pid?;
        if self.minor || self.barb || enemy_ids.len() != 1 || enemy_ids[0] != barb {
            return None;
        }
        let my_cities: Vec<Pos> = g
            .cities
            .values()
            .filter(|city| city.owner == pid)
            .map(|city| city.pos)
            .collect();
        if my_cities.is_empty() {
            return None;
        }
        let home_distance = |pos: Pos| -> i32 {
            my_cities
                .iter()
                .map(|city| g.wdist(pos, *city))
                .min()
                .unwrap_or(i32::MAX)
        };

        // Threats, worst first. Severity is an integer so the ordering is
        // identical on every platform: proximity to one of our cities dominates,
        // and strength breaks ties within the same ring. A raider standing ON a
        // city is therefore always answered before one six tiles out, however
        // much bigger the distant one is.
        let mut threats: Vec<(i64, Pos, f64)> = Vec::new();
        for enemy in g.units.values() {
            if !enemy_ids.contains(&enemy.owner)
                || g.rules.units[enemy.kind].class != "military"
                || Self::is_barbarian_scout(g, enemy.id)
            {
                continue;
            }
            let distance = home_distance(enemy.pos);
            if distance > HOME_THREAT_RADIUS {
                continue;
            }
            if Some(enemy.owner) == g.barb_pid
                && !self.barbarian_raider_counts_as_threat(g, pid, enemy)
            {
                continue;
            }
            let strength = effective_strength(g.unit_strength(enemy, true), enemy.hp);
            let severity = (HOME_THREAT_RADIUS - distance) as i64 * 1_000 + strength as i64;
            threats.push((severity, enemy.pos, strength));
        }
        // A camp does not fight back, but it keeps producing what does, and the
        // measured raiders all came from one. Rank it just under a live raider at
        // the same range so a unit already in the empire clears it once the
        // shooting stops rather than leaving the tap running.
        // `camp_party` is the peacetime upgrade: a home raider does not make
        // a major war, but an entire army should not be recalled unless that
        // separate treatment is on.
        let peacetime = self.camp_party;
        let camp_radius = HOME_CAMP_RADIUS;
        for camp in g.barb_camps.keys() {
            let distance = home_distance(*camp);
            if distance > camp_radius {
                continue;
            }
            // `enemy_of_my_enemy`: the neighbour's camp is no threat of ours
            // to answer; its raiders are, when they arrive.
            if self.camp_is_a_neighbours_problem(g, pid, *camp) {
                continue;
            }
            if peacetime {
                // ★★★★ THE CAMP IS THE TAP. See `camp_party`: it ranks as a
                // raider three tiles out — below anything at the gates, above
                // the countryside — and the party is sized to whoever is
                // standing on it.
                let ranked = distance.min(3);
                let defender = g
                    .unit_ids_at(*camp)
                    .iter()
                    .filter_map(|other| g.units.get(other))
                    .filter(|other| {
                        enemy_ids.contains(&other.owner)
                            && g.rules.units[other.kind].class == "military"
                            && !Self::is_barbarian_scout(g, other.id)
                    })
                    .map(|other| effective_strength(g.unit_strength(other, true), other.hp))
                    .fold(0.0_f64, f64::max);
                threats.push((
                    (HOME_THREAT_RADIUS - ranked) as i64 * 1_000 - 1,
                    *camp,
                    defender,
                ));
                continue;
            }
            // A camp past the raider radius ranks below every raider inside
            // it (its severity goes negative), so the guard walks out to it
            // only once the home ring is quiet.
            threats.push((
                (HOME_THREAT_RADIUS - distance) as i64 * 1_000 - 1,
                *camp,
                0.0,
            ));
        }
        if threats.is_empty() {
            return None;
        }
        threats.sort_by_shared(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));

        // Land units only: a ship cannot answer a raider inland, and pulling air
        // units out of the offensive buys nothing a fighter on patrol does not
        // already give. A unit already withdrawn to heal stays withdrawn —
        // `healing_step` ran before this and its judgement outranks ours.
        // Units already holding a city tile are spoken for. Excluding them here
        // is what keeps the two mechanisms from tugging the same unit between a
        // city and a field raider on alternate turns.
        let garrisoned = self.garrison_assignments(g, pid, enemy_ids);
        let responders: Vec<u32> = {
            let mut ids: Vec<u32> = g
                .units
                .values()
                .filter(|unit| unit.owner == pid)
                .filter(|unit| g.rules.units[unit.kind].class == "military")
                .filter(|unit| {
                    // The dedicated responder matches a ship to a sea threat
                    // and a land unit to a land threat.
                    matches!(
                        g.rules.units[unit.kind].domain.as_deref(),
                        None | Some("land") | Some("sea")
                    )
                })
                .filter(|unit| !self.recovering_units.contains(&unit.id))
                .filter(|unit| !garrisoned.iter().any(|(held, _)| *held == unit.id))
                // The peacetime party is the field ARMY: a scout is not sent
                // to clear a camp. See `camp_party`.
                .filter(|unit| !(peacetime && g.rules.units[unit.kind].promotion_class == "recon"))
                .map(|unit| unit.id)
                .collect();
            ids.sort_unstable();
            ids
        };
        // Never recall more than half the army. An empire that pulls everything
        // home to chase raiders has not saved itself, it has lost the war a
        // different way — and the measured game's problem was the opposite
        // extreme, so the correction must not overshoot into it.
        //
        // ⚠ AT LEAST ONE, ALWAYS. A bare `floor` reads 0 for a one-unit army and
        // 0 means "nobody defends", which is the exact behaviour being fixed —
        // and a lone soldier with a raider at the gates is precisely who cannot
        // afford to be somewhere else. The share bounds over-commitment; it does
        // not license ignoring the threat entirely.
        //
        // ⚠ THE BUDGET IS THE WHOLE ARMY'S, NOT THIS LIST'S. `responders` has
        // already had the garrison removed, so sizing the cap off it would let
        // garrison and field recall each take half of a shrinking remainder and
        // together take far more than half. Size it off the full eligible army
        // and subtract what the garrison spent.
        let eligible = responders.len() + garrisoned.len();
        let budget = ((eligible as f64 * BARBARIAN_RESPONSE_MAX_SHARE).floor() as usize).max(1);
        // ★★★★ IN PEACETIME THE WHOLE FIELD ARMY IS THE BUDGET. See
        // `camp_party`: the half share protects an offensive, and there is
        // none; a three-unit army with one garrisoned used to read a cap of
        // zero here and leave the raiders and their camp to nobody.
        let cap = if peacetime {
            responders.len()
        } else {
            budget.saturating_sub(garrisoned.len())
        };
        if cap == 0 || !responders.contains(&uid) {
            return None;
        }

        let mut committed: HashSet<u32> = HashSet::new();
        for (_, threat, strength) in threats {
            if committed.len() >= cap {
                break;
            }
            // A defender that would spend ten turns walking home is not a
            // defender. Past that range this unit keeps its offensive job and a
            // nearer one answers instead.
            // Sea answers sea and land answers land: a ship cannot chase a
            // raider inland, and a spearman cannot wade out to a galley.
            let threat_on_water = g.map.get(threat).is_some_and(|tile| g.rules.is_water(tile));
            let mut nearest: Vec<(i32, u32)> = responders
                .iter()
                .filter(|id| !committed.contains(id))
                .filter(|id| {
                    let sea = g.rules.units[g.units[id].kind].domain.as_deref() == Some("sea");
                    sea == threat_on_water
                })
                .map(|id| (g.wdist(g.units[id].pos, threat), *id))
                .filter(|(distance, _)| *distance <= BARBARIAN_RESPONSE_RECALL_RANGE)
                .collect();
            nearest.sort_unstable();

            // Send enough to win rather than enough to trade. A camp needs no
            // margin, so `needed` of zero commits exactly one unit and stops.
            let needed = strength * BARBARIAN_RESPONSE_MARGIN;
            let mut answered = 0.0;
            for (_, responder) in nearest {
                committed.insert(responder);
                if responder == uid {
                    return Some(threat);
                }
                answered += effective_strength(
                    g.unit_strength(&g.units[&responder], false),
                    g.units[&responder].hp,
                );
                if answered >= needed || committed.len() >= cap {
                    break;
                }
            }
        }
        None
    }

    /// Default production controllers answer a barbarian home threat. The
    /// caller runs its local attack scan first; this method owns the bounded
    /// garrison/recall assignment and march to the selected threat.
    pub(crate) fn barbarian_response_step(&mut self, g: &mut Game, pid: usize, uid: u32) -> bool {
        if self.minor || self.barb {
            return false;
        }
        let Some(barb) = g.barb_pid else {
            return false;
        };
        if !self.barbarian_presence_at_home_for_controller(g, pid, HOME_CAMP_RADIUS) {
            return false;
        }
        let enemies = [barb];
        if self.barbarian_garrison_step(g, pid, uid, &enemies) {
            return true;
        }
        // An empty camp does not appear in `is_enemy_tile`, and
        // `tactical_step` deliberately holds a melee unit one tile from its
        // target. Enter it directly before that range-keeping logic turns a
        // free clear into an idle standoff.
        if self.clear_adjacent_empty_barbarian_camp(g, pid, uid) {
            return true;
        }
        let Some(threat) = self.barbarian_response_objective(g, pid, uid, &enemies) else {
            return false;
        };
        let radius = if g.rules.units[g.units[&uid].kind].has_ranged_attack() {
            g.unit_attack_range(uid).max(1)
        } else {
            1
        };
        if g.wdist(g.units[&uid].pos, threat) > radius {
            return self.step_toward(g, pid, uid, threat);
        }
        self.tactical_step(g, pid, uid, threat, &enemies, radius)
    }

    pub(super) fn nearest_enemy(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        enemy_ids: &[usize],
    ) -> Option<Pos> {
        // Majors chase barbarians only near home and only when this unit's
        // doctrine would accept the eventual attack. This keeps scouts and
        // wounded units from shadowing raiders they will never strike.
        let pos = g.units[&uid].pos;
        let ranged = g.rules.units[g.units[&uid].kind].has_ranged_attack();
        let mut my_cities_cache: Option<Vec<Pos>> = None;
        let mut near_home_within = |tpos: Pos, radius: i32| -> bool {
            if self.barb {
                return true;
            }
            let my_cities = my_cities_cache.get_or_insert_with(|| {
                g.cities
                    .values()
                    .filter(|c| c.owner == pid)
                    .map(|c| c.pos)
                    .collect()
            });
            my_cities.is_empty()
                || my_cities
                    .iter()
                    .any(|&c| g.wdist_capped(tpos, c, radius) <= radius)
        };
        let enemy_mask = if g.players.len() <= 64 {
            let mut m = 0u64;
            for &eid in enemy_ids {
                if eid < 64 {
                    m |= 1u64 << eid;
                }
            }
            Some(m)
        } else {
            None
        };
        let is_enemy = |owner: usize| match enemy_mask {
            Some(m) => owner < 64 && (m & (1u64 << owner)) != 0,
            None => enemy_ids.contains(&owner),
        };
        let mut best: Option<(i32, Pos)> = None;
        // The camp's reported target is the raider's assignment. Prefer it
        // before the generic nearest-enemy scan, while still allowing a
        // civilian or escort encountered on the way to become the immediate
        // target through the normal scan below.
        if self.barb && self.barbarian_tactics {
            if let Some(home) = Self::barbarian_home(g, uid) {
                if g.wdist(pos, home) > BARBARIAN_RETURN_RADIUS {
                    return Some(home);
                }
            }
            if let Some(target) = Self::barbarian_assigned_target(g, uid)
                .filter(|target| Self::barbarian_target_allowed(g, uid, *target))
            {
                if g.city_at(target)
                    .is_some_and(|cid| is_enemy(g.cities[&cid].owner))
                    || g.unit_ids_at(target)
                        .iter()
                        .any(|other| is_enemy(g.units[other].owner))
                {
                    return Some(target);
                }
            }
        }
        let check_minor_home = self.minor && !(self.barb && self.barbarian_tactics);
        let minor_home = check_minor_home.then(|| Self::minor_home(g, pid)).flatten();
        if check_minor_home && minor_home.is_none() {
            return None;
        }
        for c in g.cities.values() {
            if !is_enemy(c.owner) {
                continue;
            }
            let d = g.wdist(pos, c.pos);
            if best.is_some_and(|b| (d, c.pos) >= b) {
                continue;
            }
            if !AdvancedAi::native_revolt_retaking_would_not_hold(g, pid, c.id)
                && minor_home.is_none_or(|home| {
                    g.wdist_capped(home, c.pos, MINOR_DEFENSE_RADIUS) <= MINOR_DEFENSE_RADIUS
                })
                && self.barbarian_target_allowed_for_controller(g, uid, c.pos)
            {
                best = Some((d, c.pos));
            }
        }
        for u in g.units.values() {
            if !is_enemy(u.owner) {
                continue;
            }
            let d = g.wdist(pos, u.pos);
            if best.is_some_and(|b| (d, u.pos) >= b) {
                continue;
            }
            if minor_home.is_none_or(|home| {
                g.wdist_capped(home, u.pos, MINOR_DEFENSE_RADIUS) <= MINOR_DEFENSE_RADIUS
            }) && self.barbarian_target_allowed_for_controller(g, uid, u.pos)
            {
                if Some(u.owner) == g.barb_pid
                    && (!near_home_within(u.pos, 6)
                        || self.exchange_score(g, uid, u.pos, ranged)
                            <= self.attack_threshold(g, uid, u.pos)
                        || !self.barbarian_raider_counts_as_threat(g, pid, u))
                {
                    continue;
                }
                best = Some((d, u.pos));
            }
        }
        if !self.barb {
            if let Some(bp) = g.barb_pid {
                if is_enemy(bp) {
                    // A camp counts as home ground out to the same six-tile
                    // ring a raider does.
                    let camp_radius = HOME_THREAT_RADIUS;
                    for &cpos in g.barb_camps.keys() {
                        let d = g.wdist(pos, cpos);
                        if best.is_some_and(|b| (d, cpos) >= b) {
                            continue;
                        }
                        if near_home_within(cpos, camp_radius)
                            // `enemy_of_my_enemy`: not the neighbour's camp.
                            && !self.camp_is_a_neighbours_problem(g, pid, cpos)
                            && self.exchange_score(g, uid, cpos, ranged)
                                > self.attack_threshold(g, uid, cpos)
                        {
                            best = Some((d, cpos));
                        }
                    }
                }
            }
        }
        best.map(|(_, p)| p)
    }

    /// Naval forces should not select an attractive but unreachable inland
    /// target. Waterborne enemies (including embarked land units) come first,
    /// followed by coastal cities that melee ships can actually capture.
    pub(crate) fn nearest_enemy_for_unit(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        enemy_ids: &[usize],
    ) -> Option<Pos> {
        let unit = &g.units[&uid];
        if g.rules.units[unit.kind].domain.as_deref() != Some("sea") {
            return self.nearest_enemy(g, pid, uid, enemy_ids);
        }
        let enemy_mask: Option<u64> = (g.players.len() <= 64).then(|| {
            let mut mask = 0u64;
            for &owner in enemy_ids {
                if owner < 64 {
                    mask |= 1u64 << owner;
                }
            }
            mask
        });
        let is_enemy = |owner: usize| match enemy_mask {
            Some(m) => owner < 64 && (m & (1u64 << owner)) != 0,
            None => enemy_ids.contains(&owner),
        };
        let check_minor_home = self.minor && !(self.barb && self.barbarian_tactics);
        let minor_home = check_minor_home.then(|| Self::minor_home(g, pid)).flatten();
        if check_minor_home && minor_home.is_none() {
            return None;
        }
        let mut best: Option<(i32, u8, Pos)> = None;
        for enemy in g.units.values() {
            if !is_enemy(enemy.owner) || !Self::waterborne(g, enemy.id) {
                continue;
            }
            let d = g.wdist(unit.pos, enemy.pos);
            let key = (d, 0u8, enemy.pos);
            if best.is_some_and(|b| key >= b) {
                continue;
            }
            if minor_home.is_none_or(|home| {
                g.wdist_capped(home, enemy.pos, MINOR_DEFENSE_RADIUS) <= MINOR_DEFENSE_RADIUS
            }) && self.barbarian_target_allowed_for_controller(g, uid, enemy.pos)
            {
                best = Some(key);
            }
        }
        for city in g.cities.values() {
            if !is_enemy(city.owner) {
                continue;
            }
            let d = g.wdist(unit.pos, city.pos);
            let key = (d, 1u8, city.pos);
            if best.is_some_and(|b| key >= b) {
                continue;
            }
            if !AdvancedAi::native_revolt_retaking_would_not_hold(g, pid, city.id)
                && Self::city_is_coastal(g, city.id)
                && minor_home.is_none_or(|home| {
                    g.wdist_capped(home, city.pos, MINOR_DEFENSE_RADIUS) <= MINOR_DEFENSE_RADIUS
                })
                && self.barbarian_target_allowed_for_controller(g, uid, city.pos)
            {
                best = Some(key);
            }
        }
        best.map(|(_, _, pos)| pos)
    }

    /// Objective for a ship assigned to colony protection. A linked ship
    /// leads the formation toward the settler's persistent colony site; an
    /// unlinked ship first closes on the embarked settler so they can link on
    /// a later command phase.
    pub(crate) fn naval_approach(g: &Game, uid: u32, target: Pos) -> Option<Pos> {
        let current = g.units.get(&uid)?.pos;
        let mut approaches: Vec<Pos> = g
            .nbrs(target)
            .into_iter()
            .filter(|pos| g.unit_can_traverse(uid, *pos))
            .collect();
        approaches.sort_by_key_shared(|pos| (g.wdist(current, *pos), *pos));
        let mut reachable_component = None;
        approaches.into_iter().find(|pos| {
            *pos == current
                || g.route_step_with_unreachable(uid, *pos, 0, &mut reachable_component)
                    .is_some()
        })
    }

    fn naval_escort_objective(&self, g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        let unit = &g.units[&uid];
        if g.rules.units[unit.kind].domain.as_deref() != Some("sea") {
            return None;
        }
        if let Some(settler) = unit.linked_to.filter(|peer| {
            g.units
                .get(peer)
                .is_some_and(|peer| peer.owner == pid && peer.kind == "settler")
        }) {
            return self
                .settler_targets
                .get(&settler)
                .copied()
                .and_then(|target| Self::naval_approach(g, uid, target))
                .or_else(|| Some(g.units[&settler].pos));
        }
        g.units
            .values()
            .filter(|settler| {
                settler.owner == pid
                    && settler.kind == "settler"
                    && settler.linked_to.is_none()
                    && g.map
                        .get(settler.pos)
                        .is_some_and(|tile| g.rules.is_water(tile))
            })
            .min_by_key(|settler| (g.wdist(unit.pos, settler.pos), settler.id))
            .map(|settler| settler.pos)
    }

    /// How much still-unknown ground a unit could expose from `target`.
    ///
    /// This deliberately reads only the acting civilization's explored set and
    /// the scout's own sight radius.  It does not inspect hidden cities,
    /// units, resources, or city-state identities: a Scout learns about a
    /// possible first contact by opening more of the frontier, rather than by
    /// knowing where a contact sits under fog.
    pub(super) fn frontier_reveal_value(g: &Game, pid: usize, uid: u32, target: Pos) -> usize {
        Self::frontier_reveal_value_with_sight(g, pid, g.unit_sight(uid), target)
    }

    #[inline]
    fn frontier_reveal_value_with_sight(g: &Game, pid: usize, sight: i32, target: Pos) -> usize {
        let explored = &g.players[pid].explored;
        let map = &g.map;
        if sight >= 0
            && map.sphere().is_none()
            && map.tiles.is_complete_dense()
            && matches!(
                map.topology,
                crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
            )
            && map.width > sight * 2
            && target.1 >= sight
            && target.1 + sight < map.height
        {
            let col = target.0 + (target.1 >> 1);
            if col >= sight && col + sight < map.width {
                let mut count = 0usize;
                for dq in -sight..=sight {
                    let lo = (-sight).max(-dq - sight);
                    let hi = sight.min(-dq + sight);
                    let q = target.0 + dq;
                    for dr in lo..=hi {
                        if !explored.contains(&(q, target.1 + dr)) {
                            count += 1;
                        }
                    }
                }
                return count;
            }
        }
        map.disk_count(target, sight, |pos| !explored.contains(&pos))
    }

    /// A contact ship needs its home landmass only while it can cross Ocean
    /// and still lacks contacts. Island exploration also tests settlement room.
    fn explorer_home_landmass(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        dry_only: bool,
    ) -> Option<crate::world::TileBits> {
        if dry_only
            || !(self.island_exploration || self.contact_fleet)
            || g.rules.units[g.units[&uid].kind].domain.as_deref() != Some("sea")
        {
            return None;
        }
        let contact = self.contact_fleet
            && Self::naval_recon_can_cross_ocean(g, pid)
            && self.contact_gap_open(g, pid);
        if !contact && !self.island_exploration {
            return None;
        }
        let landmass = Self::capital_landmass_bits(g, pid)?;
        (contact
            || self.main_landmass_settlement_room(
                g,
                pid,
                &landmass,
                ISLAND_EXPLORATION_HOME_SITE_LIMIT + 1,
            ) <= ISLAND_EXPLORATION_HOME_SITE_LIMIT)
            .then_some(landmass)
    }

    /// Known, usable foreign land a ship would be able to see after reaching
    /// `target`. This is limited to the player's explored set: an explorer may
    /// choose a visible landfall, but never a hidden island from full-map data.
    fn island_landfall_value_with_sight(
        &self,
        g: &Game,
        pid: usize,
        sight: i32,
        target: Pos,
        home_landmass: &crate::world::TileBits,
    ) -> usize {
        g.map.disk_count(target, sight, |pos| {
            !g.map
                .tiles
                .index_of(pos)
                .is_some_and(|index| home_landmass.contains(index))
                && g.players[pid].explored.contains(&pos)
                && self.valid_settle_site(g, pid, pos)
        })
    }

    /// Ground another own explorer is already committed to; empty unless
    /// `explore_commit` holds goals. See `explore_commit`.
    fn reserved_explore_goals(&self, g: &Game, pid: usize, uid: u32) -> Vec<Pos> {
        if !self.explore_commit {
            return Vec::new();
        }
        self.explore_goal
            .borrow()
            .iter()
            .filter(|(other, (_, since))| {
                **other != uid
                    && g.turn.saturating_sub(*since) <= EXPLORE_COMMIT_TURNS
                    && g.units.get(other).is_some_and(|unit| unit.owner == pid)
            })
            .map(|(_, (goal, _))| *goal)
            .collect()
    }

    /// Whether first-contact Envoys are still on the map. The controller knows
    /// how many minor powers joined the game, but not where their cities are;
    /// this only changes the depth of a fog-first search and never reads a
    /// hidden city, unit, or tile memory.
    pub(super) fn city_state_contacts_remain(g: &Game, pid: usize) -> bool {
        g.players.iter().any(|player| {
            player.alive
                && player.is_minor
                && !player.is_barbarian
                && !player.is_free_city
                && !g.has_met(pid, player.id)
        })
    }

    /// Choose an unexplored target for a reconnaissance unit.
    ///
    /// The frozen controllers keep the historical nearest-fog rule.  The
    /// production controller looks a few rings beyond that first tile and
    /// prefers the position that exposes the most unknown ground.  This makes
    /// a Scout fan into a fresh region instead of spending turns shaving the
    /// same local fringe, which is the practical route to earlier civ and
    /// city-state contact.
    pub(super) fn exploration_goal(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        dry_only: bool,
    ) -> Option<Pos> {
        // Goals this unit has proved the host will not walk it to. Empty unless
        // the bridge asks; see `explore_dead_targets`.
        let dead: HashSet<Pos> = if self.explore_dead_targets {
            self.explore_dead
                .borrow()
                .get(&uid)
                .map(|dead| {
                    dead.iter()
                        .filter(|(_, expiry)| **expiry > g.turn)
                        .map(|(pos, _)| *pos)
                        .collect()
                })
                .unwrap_or_default()
        } else {
            HashSet::new()
        };
        let origin = g.units[&uid].pos;
        let explore_dist = ExploreDist::of(&g.map);
        let mut own_city_count = 0usize;
        let mut home: Option<(bool, u32, Pos)> = None;
        g.cities.with_ids_for_owner(pid, |cids| {
            own_city_count = cids.len();
            if self.explore_commit {
                for &cid in cids {
                    let Some(city) = g.cities.get(&cid) else {
                        continue;
                    };
                    let has_palace = g.city_has_palace(city);
                    let replace = match home {
                        None => true,
                        Some((best_palace, best_id, _)) => {
                            (has_palace && !best_palace)
                                || (has_palace == best_palace && city.id < best_id)
                        }
                    };
                    if replace {
                        home = Some((has_palace, city.id, city.pos));
                    }
                }
            }
        });
        let home = home.map(|(_, _, pos)| pos);
        let opening_wonder_recon = self.garrison_under_fire
            && own_city_count <= 2
            && advanced::AdvancedAi::early_archers_window_open(g, pid);
        // Visible hostiles at war with us: ground around them is not a goal.
        // Live vision only — a threat the seat cannot see does not steer it.
        let threats: Vec<Pos> =
            if (self.explore_commit || opening_wonder_recon) && !g.players[pid].is_barbarian {
                let war_mask = g.war_mask_cached(pid);
                if war_mask == Some(0) {
                    Vec::new()
                } else {
                    let visible = g.player_vision_frame(pid);
                    match war_mask {
                        Some(mut mask) => {
                            let by_owner = g.units.by_owner_arc();
                            let mut out = Vec::new();
                            while mask != 0 {
                                let enemy = mask.trailing_zeros() as usize;
                                mask &= mask - 1;
                                if let Some(uids) = by_owner.get(enemy) {
                                    for &euid in uids {
                                        let unit = &g.units[&euid];
                                        if g.sees(&visible, unit.pos)
                                            && g.rules.units[unit.kind].class == "military"
                                        {
                                            out.push(unit.pos);
                                        }
                                    }
                                }
                            }
                            out
                        }
                        None => g
                            .units
                            .values()
                            .filter(|unit| {
                                unit.owner != pid
                                    && g.is_at_war(pid, unit.owner)
                                    && g.sees(&visible, unit.pos)
                                    && g.rules.units[unit.kind].class == "military"
                            })
                            .map(|unit| unit.pos)
                            .collect(),
                    }
                }
            } else {
                Vec::new()
            };
        let has_threats = !threats.is_empty();
        let threatened = |pos: Pos| {
            has_threats
                && threats.iter().any(|t| {
                    explore_dist.capped(g, *t, pos, EXPLORE_COMMIT_THREAT_RADIUS)
                        <= EXPLORE_COMMIT_THREAT_RADIUS
                })
        };
        let mut reserved_cache: Option<Vec<Pos>> = None;
        // See `wonder_ring_recon`: a natural-wonder pocket beside home is
        // walked before any frontier, held goal or not. V1 clears every nearby
        // wonder's unseen pocket nearest-tile first; V2 preserves every trigger
        // and allows at most one extra tile to reveal more of that pocket.
        if self.wonder_ring_recon || self.wonder_ring_recon_2 || opening_wonder_recon {
            let reserved =
                reserved_cache.get_or_insert_with(|| self.reserved_explore_goals(g, pid, uid));
            let wonder_goal = if self.wonder_ring_recon_2 || opening_wonder_recon {
                self.wonder_ring_goal_2(g, pid, uid, dry_only, &dead, &threats, reserved)
            } else {
                self.wonder_ring_goal(g, pid, uid, dry_only, &dead, &threats, reserved)
            };
            if let Some(goal) = wonder_goal {
                if self.explore_commit {
                    self.explore_goal.borrow_mut().insert(uid, (goal, g.turn));
                }
                return Some(goal);
            }
        }
        // A held goal is kept while it is still worth walking to; see
        // `explore_commit`. Reached, revealed, written off, threatened, or
        // aged out, it is dropped here and a fresh one chosen below.
        if self.explore_commit {
            let held = self.explore_goal.borrow().get(&uid).copied();
            if let Some((goal, since)) = held {
                let wanted = g.turn.saturating_sub(since) <= EXPLORE_COMMIT_TURNS
                    && goal != origin
                    && !g.players[pid].explored.contains(&goal)
                    && !dead.contains(&goal)
                    && !threatened(goal)
                    && g.unit_can_traverse(uid, goal)
                    && (!dry_only || g.map.get(goal).is_some_and(|tile| !g.rules.is_water(tile)));
                if wanted {
                    return Some(goal);
                }
                self.explore_goal.borrow_mut().remove(&uid);
            }
        }
        // A wonder or a held goal can send a ship on its way without a
        // flood of the capital's continent.
        let island_home = self.explorer_home_landmass(g, pid, uid, dry_only);
        let reserved = reserved_cache.unwrap_or_else(|| self.reserved_explore_goals(g, pid, uid));
        // See `EXPLORE_FAILED_BEARING_PENALTY`. Cylinder and arena only: a
        // globe's storage coordinates carry no bearing.
        let unit_vector = |to: Pos| -> Option<(f64, f64)> {
            let mut delta = (to.0 - origin.0, to.1 - origin.1);
            if g.map.topology.wraps_east_west() {
                for shift in [-g.map.width, g.map.width] {
                    let wrapped = (delta.0 + shift, delta.1);
                    if crate::hex::distance((0, 0), wrapped) < crate::hex::distance((0, 0), delta) {
                        delta = wrapped;
                    }
                }
            }
            let (x, y) = (
                delta.0 as f64 + delta.1 as f64 / 2.0,
                delta.1 as f64 * 0.866,
            );
            let length = (x * x + y * y).sqrt();
            (length > 0.0).then(|| (x / length, y / length))
        };
        let failed_bearings: Vec<(f64, f64)> = if g.map.sphere().is_none() {
            dead.iter()
                .filter(|pos| g.wdist(origin, **pos) >= EXPLORE_FAILED_BEARING_MIN_DISTANCE)
                .filter_map(|pos| unit_vector(*pos))
                .collect()
        } else {
            Vec::new()
        };
        let failed_bearing = |target: Pos| -> i32 {
            if failed_bearings.is_empty() {
                return 0;
            }
            match unit_vector(target) {
                Some(heading)
                    if failed_bearings
                        .iter()
                        .any(|failed| failed.0 * heading.0 + failed.1 * heading.1 >= 0.5) =>
                {
                    EXPLORE_FAILED_BEARING_PENALTY
                }
                _ => 0,
            }
        };
        // The ordinary committed sweep stops eight rings beyond the first
        // fog, which is right once the table is known. A live Civ VI host can
        // accept a fog order yet leave the unit unmoved, and carries the target
        // retirement guard that proves that case. While that live bridge still
        // has city-states to meet, send one Scout on a continent-crossing
        // search. The destination is route-checked below, so a foreign border
        // cannot consume the whole commitment.
        let contact_sweep = self.explore_commit
            && self.explore_dead_targets
            && g.rules.units[g.units[&uid].kind].promotion_class == "recon"
            && Self::city_state_contacts_remain(g, pid);
        let lookahead = if contact_sweep {
            EXPLORE_CONTACT_SWEEP_LOOKAHEAD
        } else if self.explore_commit || island_home.is_some() {
            EXPLORE_COMMIT_LOOKAHEAD
        } else {
            EXPLORATION_FRONTIER_LOOKAHEAD
        };
        // Home was derived in the single pass above alongside `own_city_count`.
        // Inside `settle-sooner`: only fog beside ground a charted walk
        // reaches is a candidate, nearer and outward first. `None` leaves
        // every line below as it was. See `charted_fog_goal.rs`.
        let traversal = g.unit_traversal(uid);
        let movement_tables = g.movement_tables();
        let explored = &g.players[pid].explored;
        let map = &g.map;
        let wraps = map.topology.wraps_east_west();
        // Direct inline offset-bit check against `ExploredSet`'s 2D bitset
        // (`0 <= col < 128 && 0 <= row < 256`): avoids pinning strong
        // `ExploredSet` clones in TLS (which would force CoW deep-clones on
        // every reveal) and avoids scanning ~2,000 explored tiles per miss.
        let explored_bits: Option<&[u64]> = (map.sphere().is_none()
            && map.tiles.is_complete_dense()
            && matches!(
                map.topology,
                crate::world::Topology::Cylinder | crate::world::Topology::Rectangle
            )
            && map.width > 0
            && map.width <= 128
            && map.height > 0
            && map.height <= 256)
            .then(|| explored.inline_offset_bits());
        let has_reserved = !reserved.is_empty();
        let open_unexplored_tile_at = |index: usize, pos: &Pos, tile: &crate::world::Tile| {
            (dead.is_empty() || !dead.contains(pos))
                && traversal.is_some_and(|class| {
                    g.class_can_enter_index(movement_tables, class, index, tile)
                })
                && (!dry_only || !movement_tables.is_water(tile))
                && (!has_reserved
                    || !reserved.iter().any(|held| {
                        explore_dist.capped(g, *pos, *held, EXPLORE_COMMIT_SEPARATION)
                            <= EXPLORE_COMMIT_SEPARATION
                    }))
                && !threatened(*pos)
        };
        let open_tile_at = |index: usize, pos: &Pos, tile: &crate::world::Tile| {
            !explored.contains(pos) && open_unexplored_tile_at(index, pos, tile)
        };
        let tiles_slice = g.map.tiles.values().as_slice();
        let open = |pos: &Pos| {
            g.map
                .tiles
                .index_of(*pos)
                .is_some_and(|index| open_tile_at(index, pos, &tiles_slice[index]))
        };
        let mut candidates = Vec::new();
        let mut first_candidate_ring = None;
        let _memo = g.scoped_movement_query_memo();
        let mut charted = None;
        if island_home.is_none() {
            if let Some(frontier) = self.charted_fog_frontier(g, pid, uid) {
                // Every candidate in the charted path belongs to `frontier`,
                // so scan those tiles directly instead of expanding full map
                // rings and sorting wrapped coordinates to intersect with it.
                let mut open_frontier = Vec::with_capacity(frontier.len());
                let mut min_dist = i32::MAX;
                for &pos in frontier.keys() {
                    if open(&pos) {
                        let dist = explore_dist.dist(g, origin, pos);
                        if dist >= 1 {
                            min_dist = min_dist.min(dist);
                            open_frontier.push((dist, pos));
                        }
                    }
                }
                if min_dist < i32::MAX {
                    first_candidate_ring = Some(min_dist);
                    let max_dist = if self.explore_commit || island_home.is_some() {
                        min_dist + lookahead
                    } else {
                        min_dist
                    };
                    candidates.extend(
                        open_frontier
                            .into_iter()
                            .filter(|&(dist, _)| dist <= max_dist)
                            .map(|(_, pos)| pos),
                    );
                    charted = Some(frontier);
                }
            }
        }
        if charted.is_none() {
            let mut radius = 1;
            let mut examined = 0;
            let mut globe_rings = g
                .map
                .sphere()
                .and_then(|sphere| sphere.outward_ring_search(origin));
            let use_flat_ring =
                globe_rings.is_none() && g.map.topology != crate::world::Topology::Mobius;
            let dense_ring = use_flat_ring
                && g.map.tiles.is_complete_dense()
                && g.map.width > 0
                && g.map.height > 0
                && g.map.tiles.slot_slice().len() == (g.map.width * g.map.height) as usize;
            let slots = g.map.tiles.slot_slice();
            let map_width = g.map.width;
            let map_height = g.map.height;
            let mut bitset_settled = false;
            if let Some(ebits) = explored_bits
                .filter(|_| dense_ring && !contact_sweep && (0..map_height).contains(&origin.1))
            {
                let extra = if self.explore_commit || island_home.is_some() {
                    lookahead
                } else {
                    0
                };
                let width_mask = if map_width >= 128 {
                    u128::MAX
                } else {
                    (1u128 << (map_width as u32)) - 1
                };
                let mut min_dist = i32::MAX;
                let mut max_dist = i32::MAX;
                let mut found: Vec<(i32, Pos)> = Vec::new();
                let mut visit_row = |r: i32, min_dist: &mut i32, max_dist: &mut i32| {
                    let w = (r as usize) << 1;
                    let lo = ebits.get(w).copied().unwrap_or(0);
                    let hi = ebits.get(w + 1).copied().unwrap_or(0);
                    let mut rem = (!(u128::from(lo) | (u128::from(hi) << 64))) & width_mask;
                    let row_base = (r * map_width) as usize;
                    while rem != 0 {
                        let col = rem.trailing_zeros() as i32;
                        rem &= rem - 1;
                        let index = slots[row_base + col as usize] as usize;
                        let tile = &tiles_slice[index];
                        let canonical = tile.pos;
                        let dist = explore_dist.dist(g, origin, canonical);
                        if dist <= 0 || dist > *max_dist {
                            continue;
                        }
                        if open_unexplored_tile_at(index, &canonical, tile) {
                            if dist < *min_dist {
                                *min_dist = dist;
                                *max_dist = (*min_dist).saturating_add(extra);
                            }
                            found.push((dist, canonical));
                        }
                    }
                };
                visit_row(origin.1, &mut min_dist, &mut max_dist);
                let max_dr = origin.1.max(map_height - 1 - origin.1);
                for dr in 1..=max_dr {
                    if dr > max_dist {
                        break;
                    }
                    let r_up = origin.1 - dr;
                    if r_up >= 0 {
                        visit_row(r_up, &mut min_dist, &mut max_dist);
                    }
                    let r_dn = origin.1 + dr;
                    if r_dn < map_height {
                        visit_row(r_dn, &mut min_dist, &mut max_dist);
                    }
                }
                if min_dist == i32::MAX || !wraps || max_dist.saturating_mul(2) < map_width {
                    if min_dist < i32::MAX {
                        first_candidate_ring = Some(min_dist);
                        candidates.extend(
                            found
                                .into_iter()
                                .filter(|&(dist, _)| dist <= max_dist)
                                .map(|(_, pos)| pos),
                        );
                    }
                    bitset_settled = true;
                }
            }
            // Each ranking below breaks ties by position, including the sort
            // before route probes. Only the radius of the first open tile
            // matters here, so walk each ring without sorting wrapped cells.
            while !bitset_settled && examined < tiles_slice.len() {
                let count = if let Some(search) = &mut globe_rings {
                    search.visit_next_ring(|pos| {
                        if open(&pos) {
                            candidates.push(pos);
                        }
                    })
                } else if use_flat_ring {
                    let map = &g.map;
                    let row_lo = -origin.1;
                    let row_hi = map.height - 1 - origin.1;
                    let wraps = map.topology.wraps_east_west();
                    let need_dedup = wraps && radius * 2 >= map_width;
                    if !need_dedup {
                        let mut count = 0usize;
                        let mut visit_cell = |pos: Pos| {
                            if pos.1 < 0 || pos.1 >= map.height {
                                return;
                            }
                            if dense_ring {
                                let raw_col = pos.0 + (pos.1 >> 1);
                                let col = if wraps {
                                    if (0..map_width).contains(&raw_col) {
                                        raw_col
                                    } else {
                                        raw_col.rem_euclid(map_width)
                                    }
                                } else {
                                    if raw_col < 0 || raw_col >= map_width {
                                        return;
                                    }
                                    raw_col
                                };
                                count += 1;
                                if let Some(ebits) = explored_bits {
                                    let word = ((pos.1 as usize) << 1) | ((col as usize) >> 6);
                                    if ebits
                                        .get(word)
                                        .is_some_and(|&w| (w & (1u64 << (col & 63))) != 0)
                                    {
                                        return;
                                    }
                                    let index = slots[(pos.1 * map_width + col) as usize] as usize;
                                    let tile = &tiles_slice[index];
                                    let canonical = tile.pos;
                                    if open_unexplored_tile_at(index, &canonical, tile) {
                                        candidates.push(canonical);
                                    }
                                    return;
                                }
                                let index = slots[(pos.1 * map_width + col) as usize] as usize;
                                let tile = &tiles_slice[index];
                                let canonical = tile.pos;
                                if open_tile_at(index, &canonical, tile) {
                                    candidates.push(canonical);
                                }
                            } else {
                                let canonical = map.folded(pos);
                                let Some(index) = map.tiles.index_of(canonical) else {
                                    return;
                                };
                                count += 1;
                                if open_tile_at(index, &canonical, &tiles_slice[index]) {
                                    candidates.push(canonical);
                                }
                            }
                        };
                        let left_lo = 0_i32.max(row_lo);
                        let left_hi = radius.min(row_hi);
                        let q_left = origin.0 - radius;
                        for dr in left_lo..=left_hi {
                            visit_cell((q_left, origin.1 + dr));
                        }
                        for dq in (-radius + 1)..radius {
                            let lo = (-radius).max(-dq - radius);
                            let hi = radius.min(-dq + radius);
                            let q = origin.0 + dq;
                            visit_cell((q, origin.1 + lo));
                            visit_cell((q, origin.1 + hi));
                        }
                        let right_lo = (-radius).max(row_lo);
                        let right_hi = 0_i32.min(row_hi);
                        let q_right = origin.0 + radius;
                        for dr in right_lo..=right_hi {
                            visit_cell((q_right, origin.1 + dr));
                        }
                        count
                    } else {
                        EXPLORE_RING_SEEN.with(|cell| {
                            let mut guard = cell.borrow_mut();
                            let (seen_gen, seen) = &mut *guard;
                            if seen.len() < tiles_slice.len() {
                                seen.resize(tiles_slice.len(), 0);
                            }
                            *seen_gen = seen_gen.wrapping_add(1);
                            if *seen_gen == 0 {
                                seen.fill(0);
                                *seen_gen = 1;
                            }
                            let cur_gen = *seen_gen;
                            let mut count = 0usize;
                            let mut visit_cell = |pos: Pos| {
                                if pos.1 < 0 || pos.1 >= map.height {
                                    return;
                                }
                                if dense_ring {
                                    let raw_col = pos.0 + (pos.1 >> 1);
                                    let col = if (0..map_width).contains(&raw_col) {
                                        raw_col
                                    } else {
                                        raw_col.rem_euclid(map_width)
                                    };
                                    let index = slots[(pos.1 * map_width + col) as usize] as usize;
                                    if seen[index] == cur_gen {
                                        return;
                                    }
                                    seen[index] = cur_gen;
                                    count += 1;
                                    if let Some(ebits) = explored_bits {
                                        let word = ((pos.1 as usize) << 1) | ((col as usize) >> 6);
                                        if ebits
                                            .get(word)
                                            .is_some_and(|&w| (w & (1u64 << (col & 63))) != 0)
                                        {
                                            return;
                                        }
                                        let tile = &tiles_slice[index];
                                        let canonical = tile.pos;
                                        if open_unexplored_tile_at(index, &canonical, tile) {
                                            candidates.push(canonical);
                                        }
                                        return;
                                    }
                                    let tile = &tiles_slice[index];
                                    let canonical = tile.pos;
                                    if open_tile_at(index, &canonical, tile) {
                                        candidates.push(canonical);
                                    }
                                } else {
                                    let canonical = map.folded(pos);
                                    let Some(index) = map.tiles.index_of(canonical) else {
                                        return;
                                    };
                                    if seen[index] == cur_gen {
                                        return;
                                    }
                                    seen[index] = cur_gen;
                                    count += 1;
                                    if open_tile_at(index, &canonical, &tiles_slice[index]) {
                                        candidates.push(canonical);
                                    }
                                }
                            };
                            let left_lo = 0_i32.max(row_lo);
                            let left_hi = radius.min(row_hi);
                            let q_left = origin.0 - radius;
                            for dr in left_lo..=left_hi {
                                visit_cell((q_left, origin.1 + dr));
                            }
                            for dq in (-radius + 1)..radius {
                                let lo = (-radius).max(-dq - radius);
                                let hi = radius.min(-dq + radius);
                                let q = origin.0 + dq;
                                visit_cell((q, origin.1 + lo));
                                visit_cell((q, origin.1 + hi));
                            }
                            let right_lo = (-radius).max(row_lo);
                            let right_hi = 0_i32.min(row_hi);
                            let q_right = origin.0 + radius;
                            for dr in right_lo..=right_hi {
                                visit_cell((q_right, origin.1 + dr));
                            }
                            count
                        })
                    }
                } else {
                    let ring = g.wring(origin, radius);
                    let count = ring.len();
                    candidates.extend(ring.into_iter().filter(&open));
                    count
                };
                if count == 0 {
                    break;
                }
                examined += count;
                if !candidates.is_empty() {
                    first_candidate_ring.get_or_insert(radius);
                }
                let Some(first) = first_candidate_ring else {
                    radius += 1;
                    continue;
                };
                if !(self.explore_commit || island_home.is_some()) || radius >= first + lookahead {
                    break;
                }
                radius += 1;
            }
        }
        let unit_sight = if !candidates.is_empty()
            && (contact_sweep || island_home.is_some() || self.explore_commit)
        {
            g.unit_sight(uid)
        } else {
            0
        };
        let frontier_reveal_fast = |target: Pos| -> usize {
            if let Some(bits) = explored_bits {
                if unit_sight >= 0 && (!wraps || map.width > unit_sight * 2) {
                    let width = map.width;
                    let height = map.height;
                    let mut count = 0usize;
                    let dr_lo = (-unit_sight).max(-target.1);
                    let dr_hi = unit_sight.min(height - 1 - target.1);
                    for dr in dr_lo..=dr_hi {
                        let r = target.1 + dr;
                        let dq_lo = (-unit_sight).max(-unit_sight - dr);
                        let dq_hi = unit_sight.min(unit_sight - dr);
                        let len = dq_hi - dq_lo + 1;
                        let c0 = target.0 + dq_lo + (r >> 1);
                        let w = (r as usize) << 1;
                        let lo = bits.get(w).copied().unwrap_or(0);
                        let hi = bits.get(w + 1).copied().unwrap_or(0);
                        let row_bits = u128::from(lo) | (u128::from(hi) << 64);
                        let mask = if wraps {
                            let start = if (0..width).contains(&c0) {
                                c0
                            } else {
                                c0.rem_euclid(width)
                            };
                            if start + len <= width {
                                let m = if len >= 128 {
                                    u128::MAX
                                } else {
                                    (1u128 << (len as u32)) - 1
                                };
                                m << (start as u32)
                            } else {
                                let right_len = width - start;
                                let left_len = len - right_len;
                                let rm = if right_len >= 128 {
                                    u128::MAX
                                } else {
                                    (1u128 << (right_len as u32)) - 1
                                };
                                let lm = if left_len >= 128 {
                                    u128::MAX
                                } else {
                                    (1u128 << (left_len as u32)) - 1
                                };
                                (rm << (start as u32)) | lm
                            }
                        } else {
                            let lo = c0.max(0);
                            let hi = (c0 + len).min(width);
                            if lo >= hi {
                                continue;
                            }
                            let clen = hi - lo;
                            let m = if clen >= 128 {
                                u128::MAX
                            } else {
                                (1u128 << (clen as u32)) - 1
                            };
                            m << (lo as u32)
                        };
                        count += (mask & !row_bits).count_ones() as usize;
                    }
                    debug_assert_eq!(
                        count,
                        Self::frontier_reveal_value_with_sight(g, pid, unit_sight, target)
                    );
                    return count;
                }
            }
            Self::frontier_reveal_value_with_sight(g, pid, unit_sight, target)
        };
        let chosen = if contact_sweep {
            let rival_prior =
                super::scout_inference::RivalFrontierContext::new(g, pid, uid, home, explored_bits);
            // Rank exactly as the committed sweep would, but keep trying the
            // best horizons until one has a route through territory the unit
            // may actually enter. `route_step` keeps a Scout on its side of a
            // known closed border without inspecting hidden actors.
            //
            // The committed sweep's rank includes the charted-terrain rival
            // prior, and so does this one. Ranked on raw reveal alone, the
            // sweep's twenty-ring horizon sends the Scout to whichever map
            // corner shows the most fog — ocean fog counts the same as land —
            // and on the live King Tiny Pangaea (2026-09-30) it spent turns
            // 16–35 in the empty north-west corner while Portugal's Porto
            // stood twelve tiles east of the capital, first seen on turn 52.
            candidates.sort_by_cached_key(|target| {
                std::cmp::Reverse((
                    island_home.as_ref().map_or(0, |home_landmass| {
                        self.island_landfall_value_with_sight(
                            g,
                            pid,
                            unit_sight,
                            *target,
                            home_landmass,
                        )
                    }),
                    frontier_reveal_fast(*target) as i32 * 4
                        + rival_prior.prior(g, pid, *target)
                        + if charted.is_some() {
                            Self::charted_fog_bonus(g, charted.as_ref(), home, *target)
                        } else {
                            0
                        }
                        - failed_bearing(*target),
                    home.map_or(0, |home| explore_dist.dist(g, home, *target)),
                    std::cmp::Reverse(explore_dist.dist(g, origin, *target)),
                    std::cmp::Reverse(*target),
                ))
            });
            let mut reachable_component = None;
            candidates
                .iter()
                .take(EXPLORE_CONTACT_SWEEP_ROUTE_PROBES)
                .find(|target| {
                    g.route_step_with_unreachable(uid, **target, 0, &mut reachable_component)
                        .is_some()
                })
                .copied()
                // If the sampled long horizons are barred, return to the
                // ordinary local commitment rather than holding a known-bad
                // far destination for twenty turns. The candidates are still
                // in rank order, so this is the same preference the regular
                // committed sweep uses inside its normal horizon.
                .or_else(|| {
                    first_candidate_ring.and_then(|first| {
                        candidates
                            .iter()
                            .find(|target| {
                                explore_dist.dist(g, origin, **target)
                                    <= first + EXPLORE_COMMIT_LOOKAHEAD
                            })
                            .copied()
                    })
                })
        } else if let Some(home_landmass) = island_home.as_ref() {
            // Once home is nearly full, a visible foreign landfall outranks an
            // equally revealing patch of empty water. If none is visible, the
            // normal frontier term still sends the ship into fresh water.
            candidates.into_iter().max_by_key(|target| {
                (
                    self.island_landfall_value_with_sight(
                        g,
                        pid,
                        unit_sight,
                        *target,
                        home_landmass,
                    ),
                    frontier_reveal_fast(*target),
                    home.map_or(0, |home| explore_dist.dist(g, home, *target)),
                    std::cmp::Reverse(explore_dist.dist(g, origin, *target)),
                    std::cmp::Reverse(*target),
                )
            })
        } else if self.explore_commit {
            let rival_prior =
                super::scout_inference::RivalFrontierContext::new(g, pid, uid, home, explored_bits);
            // Information gain plus a bounded, charted-terrain rival prior.
            // Distance from home breaks ties so explorers fan outward.
            candidates.into_iter().max_by_key(|target| {
                (
                    frontier_reveal_fast(*target) as i32 * 4
                        + rival_prior.prior(g, pid, *target)
                        + if charted.is_some() {
                            Self::charted_fog_bonus(g, charted.as_ref(), home, *target)
                        } else {
                            0
                        }
                        - failed_bearing(*target),
                    home.map_or(0, |home| explore_dist.dist(g, home, *target)),
                    std::cmp::Reverse(explore_dist.dist(g, origin, *target)),
                    std::cmp::Reverse(*target),
                )
            })
        } else {
            candidates
                .into_iter()
                .min_by_key(|target| (explore_dist.dist(g, origin, *target), *target))
        };
        if self.explore_commit {
            if let Some(goal) = chosen {
                self.explore_goal.borrow_mut().insert(uid, (goal, g.turn));
                if let Some(walk) = charted.as_ref().and_then(|frontier| frontier.get(&goal)) {
                    think!(self.journal, Military, Detail,
                           "{} {uid} aims at the fog at {goal:?}", g.units[&uid].kind;
                           "a charted walk of {walk} reaches it, {} from home, and it uncovers \
                            {} tiles",
                           home.map_or(0, |home| g.wdist(home, goal)),
                           Self::frontier_reveal_value(g, pid, uid, goal);
                           goal);
                }
            }
        }
        chosen
    }

    fn is_village(g: &Game, pos: Pos) -> bool {
        matches!(
            g.map.get(pos).and_then(|tile| tile.improvement.as_deref()),
            Some("goody_hut" | "meteor_goody")
        )
    }

    fn is_meteor_site(g: &Game, pos: Pos) -> bool {
        g.map.get(pos).and_then(|tile| tile.improvement.as_deref()) == Some("meteor_goody")
    }

    /// A village is an explorer's prize first. A nearby ordinary military unit
    /// may collect one only as a bounded fallback, and never while escorting a
    /// civilian. Settlers, Builders, and every other civilian role are absent
    /// by construction: their dedicated movement must not turn into a distant
    /// goody-hut chase.
    fn village_collector_role(g: &Game, pid: usize, uid: u32) -> Option<u8> {
        let unit = g.units.get(&uid)?;
        let spec = &g.rules.units[unit.kind];
        if unit.owner != pid
            || unit.moves_left <= 0.0
            || unit.linked_to.is_some()
            || spec.class != "military"
            || spec.domain.as_deref() == Some("air")
        {
            return None;
        }
        Some(u8::from(Self::unit_doctrine(g, uid) != UnitDoctrine::Recon))
    }

    fn village_seek_radius(role: u8, meteor: bool) -> i32 {
        match (role, meteor) {
            (0, false) => VILLAGE_SEEK_RADIUS,
            (0, true) => METEOR_SEEK_RADIUS,
            (_, false) => VILLAGE_MILITARY_SEEK_RADIUS,
            (_, true) => METEOR_MILITARY_SEEK_RADIUS,
        }
    }

    /// Deterministic ownership of a longer village errand. Recon has first
    /// claim to an ordinary village, while a meteor goes to the closest
    /// eligible military unit: its guaranteed free unit is too valuable to
    /// leave for a farther Scout. The ID only settles an exact tie. A unit
    /// that has already spent its movement cannot keep a live collector from
    /// taking the prize now.
    fn village_collector_rank(
        g: &Game,
        pid: usize,
        uid: u32,
        village: Pos,
    ) -> Option<(u8, i32, u32)> {
        let role = Self::village_collector_role(g, pid, uid)?;
        let meteor = Self::is_meteor_site(g, village);
        let radius = Self::village_seek_radius(role, meteor);
        let distance = g.wdist(g.units[&uid].pos, village);
        (distance > 0 && distance <= radius && g.unit_can_traverse(uid, village)).then_some((
            if meteor { 0 } else { role },
            distance,
            uid,
        ))
    }

    fn village_collector_owns(g: &Game, pid: usize, uid: u32, village: Pos) -> bool {
        let Some(own) = Self::village_collector_rank(g, pid, uid, village) else {
            return false;
        };
        g.player_unit_ids(pid)
            .into_iter()
            .filter_map(|other| Self::village_collector_rank(g, pid, other, village))
            .min()
            == Some(own)
    }

    /// Return the village this military unit should collect now. A reachable,
    /// actually seen site is taken immediately by whichever unit can enter it.
    /// For a longer detour, a Scout wins ordinary villages, while a meteor
    /// outranks them and goes to the closest eligible military collector.
    pub(super) fn village_collection_target(&self, g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        if self.minor || self.barb || g.players[pid].is_barbarian {
            return None;
        }
        let role = Self::village_collector_role(g, pid, uid)?;
        let origin = g.units[&uid].pos;
        let (min_step, _) = super::finishing::cached_min_step_cost_info(g);
        let reach_bound = if min_step > 0.0 {
            Some((g.units[&uid].moves_left / min_step).floor() as i32 + 2)
        } else {
            None
        };
        if !self.village_seeking {
            if !self.hut_collection {
                return None;
            }
            let any_near_village = with_board_village_sites(g, |sites| {
                sites.iter().any(|&(pos, _)| {
                    pos != origin
                        && reach_bound
                            .is_none_or(|bound| g.wdist_capped(origin, pos, bound) <= bound)
                })
            });
            if !any_near_village {
                return None;
            }
            let reachable = g.reachable(uid);
            if !reachable.iter().any(|pos| Self::is_village(g, *pos)) {
                return None;
            }
            let visible = g.player_vision_frame(pid);
            return reachable
                .into_iter()
                .filter(|pos| g.sees(&visible, *pos))
                .filter(|pos| Self::is_village(g, *pos))
                .min_by_key(|pos| (!Self::is_meteor_site(g, *pos), g.wdist(origin, *pos), *pos));
        }
        let meteor_radius = Self::village_seek_radius(role, true);
        let village_radius = Self::village_seek_radius(role, false);
        let (any_village, any_near_village, known_meteors, known_villages) =
            with_board_village_sites(g, |sites| {
                if sites.is_empty() {
                    return (false, false, Vec::new(), Vec::new());
                }
                let explored = &g.players[pid].explored;
                let mut any_near = false;
                let mut meteors = Vec::new();
                let mut villages = Vec::new();
                for &(pos, is_meteor) in sites {
                    if pos == origin {
                        continue;
                    }
                    if !any_near
                        && reach_bound
                            .is_none_or(|bound| g.wdist_capped(origin, pos, bound) <= bound)
                    {
                        any_near = true;
                    }
                    let radius = if is_meteor {
                        meteor_radius
                    } else {
                        village_radius
                    };
                    if g.wdist_capped(origin, pos, radius) <= radius && explored.contains(&pos) {
                        if is_meteor {
                            meteors.push(pos);
                        } else {
                            villages.push(pos);
                        }
                    }
                }
                (true, any_near, meteors, villages)
            });
        if !any_village {
            return None;
        }
        if (!self.hut_collection || !any_near_village)
            && known_meteors.is_empty()
            && known_villages.is_empty()
        {
            return None;
        }

        // Production has charted the target already, so do not clone player
        // vision for every military unit with no local site. A meteor takes
        // precedence even over a reachable ordinary village: the former is a
        // guaranteed free advanced unit, while the latter is a random roll.
        // The legacy immediate-pickup arm still uses current sight below,
        // preserving its information boundary when bounded seeking is off.
        if !any_near_village {
            if let Some(meteor) = known_meteors
                .into_iter()
                .filter(|pos| Self::village_collector_owns(g, pid, uid, *pos))
                .min_by_key(|pos| (g.wdist(origin, *pos), *pos))
            {
                return Some(meteor);
            }
            return known_villages
                .into_iter()
                .filter(|pos| Self::village_collector_owns(g, pid, uid, *pos))
                .min_by_key(|pos| (g.wdist(origin, *pos), *pos));
        }
        let reachable = g.reachable(uid);
        if let Some(meteor) = known_meteors
            .into_iter()
            .filter(|pos| {
                reachable.contains(pos) || Self::village_collector_owns(g, pid, uid, *pos)
            })
            .min_by_key(|pos| (g.wdist(origin, *pos), *pos))
        {
            return Some(meteor);
        }
        if let Some(village) = reachable
            .iter()
            .copied()
            .filter(|pos| known_villages.contains(pos))
            .min_by_key(|pos| (g.wdist(origin, *pos), *pos))
        {
            return Some(village);
        }
        if self.hut_collection && reachable.iter().any(|pos| Self::is_village(g, *pos)) {
            let visible = g.player_vision_frame(pid);
            if let Some(village) = reachable
                .into_iter()
                .filter(|pos| g.sees(&visible, *pos))
                .filter(|pos| Self::is_village(g, *pos))
                .min_by_key(|pos| (!Self::is_meteor_site(g, *pos), g.wdist(origin, *pos), *pos))
            {
                return Some(village);
            }
        }

        known_villages
            .into_iter()
            .filter(|pos| Self::village_collector_owns(g, pid, uid, *pos))
            .min_by_key(|pos| (g.wdist(origin, *pos), *pos))
    }

    /// Spend this movement step on a charted tribal village before generic
    /// exploration, staging, or patrol. The target selector is intentionally
    /// military-only; civilian movement never reaches this method.
    pub(crate) fn village_collection_step(&self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let Some(village) = self.village_collection_target(g, pid, uid) else {
            return false;
        };
        self.step_toward(g, pid, uid, village)
    }

    pub(super) fn explore_step(&self, g: &mut Game, pid: usize, uid: u32) -> bool {
        if self.village_collection_step(g, pid, uid) {
            return true;
        }
        let upos = g.units[&uid].pos;
        // `unit_can_traverse` says yes to open water for every land unit the
        // moment embarkation unlocks, so from that turn on the unexplored
        // ocean is a legal exploration goal for the whole army. That is how a
        // Crossbowman leaves the capital tile and spends the next 47 turns
        // pacing between two sea hexes. A land unit explores land.
        let dry_only =
            self.come_ashore && g.rules.units[g.units[&uid].kind].domain.as_deref() != Some("sea");
        let mut goal = self.exploration_goal(g, pid, uid, dry_only);
        if self.explore_dead_targets {
            // ★★★★ A goal this unit was already sent at, from this very tile,
            // for `EXPLORE_STUCK_TURNS` turns running, is one the host will
            // not walk it to: retire it and its ring (an impassable edge is
            // rarely one plot wide) and aim elsewhere. See `explore_dead_targets`.
            if let Some(target) = goal {
                let (stuck, stale) = {
                    let mut last = self.explore_last.borrow_mut();
                    // Inside `settle-sooner`, a goal a charted walk reaches is
                    // measured along that walk. See `charted_fog_goal.rs`.
                    let distance = self
                        .charted_walk_measure(g, pid, uid, target)
                        .unwrap_or_else(|| g.wdist(upos, target));
                    match last.get_mut(&uid) {
                        // The same goal on a later turn. Standing on the same
                        // tile is one more turn of proof the order went
                        // nowhere; not coming any closer is the same proof for
                        // a unit the host moves in circles. Live King
                        // 2026-09-30T225143Z bounced its Scout between two
                        // tiles from t13 to t28, and 2026-10-01T000033Z circled
                        // four tiles from t13 to t44, each move resetting a
                        // same-tile count.
                        Some(entry) if entry.0 == target => {
                            if g.turn > entry.3 {
                                if entry.1 == upos {
                                    entry.2 += 1;
                                } else {
                                    entry.2 = 0;
                                    entry.1 = upos;
                                }
                                if distance < entry.4 {
                                    entry.4 = distance;
                                    entry.5 = 0;
                                } else {
                                    entry.5 += 1;
                                }
                                entry.3 = g.turn;
                            }
                            (entry.2, entry.5)
                        }
                        // A new goal: start counting.
                        _ => {
                            last.insert(uid, (target, upos, 0, g.turn, distance, 0));
                            (0, 0)
                        }
                    }
                };
                if stuck >= EXPLORE_STUCK_TURNS || stale >= EXPLORE_NO_PROGRESS_TURNS {
                    let stuck = stuck.max(stale);
                    self.retire_exploration_target(g, uid, target);
                    if stale >= EXPLORE_NO_PROGRESS_TURNS {
                        let expiry = g.turn + EXPLORE_DEAD_TARGET_TURNS;
                        let mut dead = self.explore_dead.borrow_mut();
                        let unit_dead = dead.entry(uid).or_default();
                        for pos in g.wdisk(target, EXPLORE_NO_PROGRESS_RING) {
                            unit_dead.insert(pos, expiry);
                        }
                    }
                    think!(self.journal, Military, Detail,
                           "{} {uid} gives up on {target:?}", g.units[&uid].kind;
                           "ordered there {stuck} turns running from {upos:?} without coming \
                            closer; the host will not walk it there, so that ground is retired \
                            for {EXPLORE_DEAD_TARGET_TURNS} turns";
                           upos);
                    goal = self.exploration_goal(g, pid, uid, dry_only);
                }
            }
        }
        if let Some(target) = goal {
            if self.step_toward(g, pid, uid, target) {
                return true;
            }
        } else {
            // Nothing hidden is reachable, and the route search below would
            // only flood the unit's whole region to prove the same thing.
            return false;
        }

        // If the chosen frontier target was unreachable, search for the
        // nearest hidden tile by an actual traversable route instead.
        let next = match g.route_step_to_hidden(uid, pid, dry_only) {
            Some(p) if g.can_move(uid, p) => p,
            _ => return false,
        };
        // The exhaustive search is the greedy walk's fallback, so it must
        // honour the same refusals — otherwise a Scout barred from retreading
        // its loop by the cheap path takes the identical step here.
        self.path_move(g, pid, uid, next)
    }

    /// Walk an embarked land unit back onto dry land, preferring our own
    /// territory.
    ///
    /// The pre-existing come-ashore rule in `peacetime_step` is welded to
    /// `modernization_step`, which returns `false` before it does anything at
    /// all when `unit_upgrade_target` is `None`. So the only embarked units
    /// ever told to land were the ones that happened to have an unlocked,
    /// affordable successor waiting; everything else stayed at sea for the
    /// rest of the game. Measured across 133 live runs, land combat units
    /// spend a mean **15%** of their unit-turns embarked (p90 48%, worst run
    /// 84%) — and **21.7% mean while one of our own cities is taking damage**,
    /// 92.8% in the worst case. An embarked unit cannot attack at all and
    /// defends at `embarked_strength`, so those turns are not merely
    /// misplaced, they are spent as a non-combatant.
    ///
    /// The nearest shore is chosen by distance and walked with `step_toward`,
    /// the same mover `modernization_step` uses to bring a unit home — the
    /// exhaustive `route_step_to_any` is only the fallback, because a
    /// water-to-land step is a disembarkation and the cheap route search
    /// handles that transition where a raw goal-set flood does not.
    pub(crate) fn disembark_step(&self, g: &mut Game, pid: usize, uid: u32) -> bool {
        if g.rules.units[g.units[&uid].kind].domain.as_deref() == Some("sea")
            || !g.is_embarked(&g.units[&uid])
        {
            return false;
        }
        // A landing site has to be one the unit can actually end its move on.
        // Occupied tiles are excluded deliberately: our own territory is
        // usually one small city whose tile the garrison already holds, and
        // aiming at it parks the castaway one hex offshore forever — closing
        // to shore distance 1 and never landing, which is the defect wearing
        // a different hat.
        let (home, any): (crate::fast_map::FastSet<Pos>, crate::fast_map::FastSet<Pos>) = {
            let _memo = g.scoped_movement_query_memo();
            let landable: Vec<(Pos, bool)> = g
                .map
                .tiles
                .iter()
                .filter(|(pos, tile)| {
                    !g.rules.is_water(tile)
                        && g.rules.is_passable(tile)
                        && g.unit_can_traverse(uid, **pos)
                        && g.unit_ids_at(**pos).is_empty()
                })
                .map(|(pos, tile)| {
                    let ours = tile
                        .owner_city
                        .and_then(|cid| g.cities.get(&cid))
                        .is_some_and(|city| city.owner == pid);
                    (*pos, ours)
                })
                .collect();
            (
                landable
                    .iter()
                    .filter(|(_, ours)| *ours)
                    .map(|(pos, _)| *pos)
                    .collect(),
                landable.iter().map(|(pos, _)| *pos).collect(),
            )
        };
        // Home first, then any shore at all — a castaway whose territory is
        // unreachable still has to get out of the water before it can do
        // anything, so the fallback runs when the preferred set fails to move
        // it, not merely when that set is empty.
        for goals in [home, any] {
            if goals.is_empty() {
                continue;
            }
            let upos = g.units[&uid].pos;
            if let Some(shore) = goals
                .iter()
                .copied()
                .min_by_key(|pos| (g.wdist(upos, *pos), *pos))
            {
                if self.step_toward(g, pid, uid, shore) && g.units[&uid].pos != upos {
                    return true;
                }
            }
            if let Some(next) = g
                .route_step_to_any(uid, &goals)
                .filter(|pos| g.can_move(uid, *pos))
            {
                if self.path_move(g, pid, uid, next) {
                    return true;
                }
            }
        }
        false
    }

    /// Move an otherwise idle military unit between useful frontier posts.
    /// Targets persist across turns, avoiding random-looking oscillation; a
    /// new post is selected only after the old one is reached or invalidated.
    pub(super) fn patrol_step(&mut self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let current = g.units[&uid].pos;
        let previous = self.patrol_targets.get(&uid).copied();
        if let Some(target) = previous {
            if target != current && self.patrol_tile(g, pid, uid, target) {
                if let Some(next) = g
                    .route_step(uid, target, 0)
                    .filter(|pos| g.can_move(uid, *pos))
                {
                    // A dense frontier can offer two adjacent posts, and a
                    // unit that keeps swapping between them is pacing, not
                    // patrolling. `path_move` declines the retread, which
                    // sends the selection below after a post it has not
                    // already worn out.
                    if self.path_move(g, pid, uid, next) {
                        return true;
                    }
                }
            }
            self.patrol_targets.remove(&uid);
        }

        let domain = g.rules.units[g.units[&uid].kind]
            .domain
            .as_deref()
            .unwrap_or("land");
        let posts = self.patrol_posts_for(g, pid, uid, domain, false);
        if posts.is_empty() {
            return false;
        }

        let start = previous
            .and_then(|target| posts.binary_search(&target).ok().map(|index| index + 1))
            .unwrap_or(uid as usize % posts.len());
        // Trying a bounded number of distributed posts avoids an expensive
        // all-map path search when a unit is isolated on another landmass.
        // If an A* probe exhausts the open set, record the unit's reachable
        // component so remaining unreachable posts skip in O(1).
        let mut reachable_component = None;
        for offset in 0..posts.len().min(24) {
            let target = posts[(start + offset) % posts.len()];
            // A post inside the footprint this unit has been circling is not a
            // destination; it is where the circling has been happening.
            if target == current || self.retreads_a_loop(uid, target) {
                continue;
            }
            let Some(next) = g
                .route_step_with_unreachable(uid, target, 0, &mut reachable_component)
                .filter(|pos| g.can_move(uid, *pos))
            else {
                continue;
            };
            if !self.path_move(g, pid, uid, next) {
                continue;
            }
            self.patrol_targets.insert(uid, target);
            return true;
        }
        false
    }

    /// The largest single blow the observed enemy could land on this unit
    /// where it stands, at the top of the engine's damage roll. Zero when the
    /// gene is off, so a caller can compare against it unconditionally.
    ///
    /// ⚠ COSTS NOTHING EXTRA WHERE IT IS CALLED, AND THE FILTER IS WHY. The
    /// envelope table is the most expensive thing this controller computes —
    /// one movement flow field per visible enemy, and #2059 turned a per-unit
    /// recompute of it into a six-fold slowdown of every simulation on the
    /// fleet. The set of units answered below is exactly `retreat_step`'s,
    /// which `healing_step` has already run on this board, so the fetch is a
    /// hit on that cache under the same key rather than a fresh table. The
    /// price of that discipline is that a support unit — a Battering Ram, a
    /// Siege Tower — keeps the constant withdrawal floor it has always had.
    ///
    /// A garrison is answered before the fetch: an attack on a City Center or
    /// an Encampment damages the district, not the formation standing in it.
    /// See `one_shot_recovery`.
    fn one_shot_killing_blow(&self, g: &Game, pid: usize, uid: u32) -> f64 {
        if !self.one_shot_recovery {
            return 0.0;
        }
        let Some(unit) = g.units.get(&uid) else {
            return 0.0;
        };
        let spec = &g.rules.units[unit.kind];
        // Air units are not on the board between missions; they rebase.
        if unit.owner != pid
            || unit.moves_left <= 0.0
            || spec.class != "military"
            || spec.domain.as_deref() == Some("air")
            || (!spec.is_melee_capable() && !spec.has_ranged_attack())
        {
            return 0.0;
        }
        let here = unit.pos;
        if g.city_at(here).is_some() || g.defending_district_at(here).is_some() {
            return 0.0;
        }
        let envelopes = self.enemy_attack_envelopes_for_tile(g, pid, here);
        Self::killing_blow(g, pid, uid, here, &envelopes)
    }

    /// Recovery ground an enemy can strike next turn is not recovery ground.
    /// Score every tile this unit can reach the way an evacuation does and
    /// take the best of them, so a unit healing under a shooter that has just
    /// arrived steps out of its reach instead of fortifying beneath it.
    ///
    /// ★★ THE ROUTE STEP CANNOT OFFER THIS MOVE. `safe_healing_step` returns
    /// the first hop of a route to distant healing ground, so the one step
    /// sideways that leaves the envelope is invisible to it, and so is every
    /// tile that is merely less exposed than this one. When it finds nothing,
    /// the caller fortifies where it stands and heals under the axe.
    /// See `one_shot_recovery`.
    #[allow(clippy::too_many_arguments)]
    fn step_out_of_reach_to_heal(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        holding: EvacuationTile,
        reachable: &[Pos],
        healing_step: Option<Pos>,
        envelopes: &std::sync::Arc<AttackEnvelopes>,
    ) -> bool {
        let Some(unit) = g.units.get(&uid) else {
            return false;
        };
        if unit.moves_left <= 0.0 {
            return false;
        }
        // Nothing can reach this tile next turn, so healing on it is right.
        if holding.incoming <= 1e-9 {
            return false;
        }
        let mut candidates: Vec<EvacuationTile> = reachable
            .iter()
            .copied()
            .filter_map(|position| Self::evacuation_tile(g, pid, uid, position, None, envelopes))
            .collect();
        if let Some(step) = healing_step {
            candidates.extend(Self::evacuation_tile(g, pid, uid, step, None, envelopes));
        }
        // ⚠ NO DANGER ANCHOR, ON PURPOSE. With one, `evacuation_tile_cmp`
        // depends on where the unit is standing, and a unit stepping to the
        // best tile from A can find A the best tile again from B. Without one
        // the order is fixed over tiles, this only ever moves to a strictly
        // better tile, and a turn cannot be spent walking in a circle.
        let Some(next) = candidates.into_iter().max_by(Self::evacuation_tile_cmp) else {
            return false;
        };
        Self::evacuation_tile_is_better(next, holding)
            && self.move_to_evacuation_tile(g, pid, uid, next.position)
    }

    pub(super) fn healing_step(&mut self, g: &mut Game, pid: usize, uid: u32) -> Option<bool> {
        // There is no recovery on a Tactics arena, because nothing heals
        // there. A unit that dropped below the withdrawal line would be put
        // into `recovering_units`, sent looking for friendly ground that does
        // not exist, and left fortified in a corner for the rest of the
        // battle waiting for hit points that never come — permanently out of
        // a fight it is still perfectly able to influence. On a battlefield a
        // damaged unit fights on, and the fact that it is damaged is exactly
        // why the enemy is coming for it. A board that heals is a campaign,
        // and recovery is exactly the thing it exists to measure.
        if g.is_arena() && !g.tactics.heal {
            self.recovering_units.remove(&uid);
            return None;
        }
        // This is deliberately before the ordinary withdrawal threshold: a
        // fresh-looking unit can still be dead to several exact enemy attack
        // envelopes next turn, and needs to evacuate before it spends this
        // turn on a low-value attack or march.
        let mut cached_killing_blow = None;
        let mut cached_here_incoming = None;
        if self.precise_evacuation {
            let (acted, kb, here_inc) = self.retreat_step_with_killing_blow(g, pid, uid);
            if let Some(acted) = acted {
                // A threat-created retreat is recovery, not merely a two-turn
                // positional dodge. Keep this unit at the safe destination until
                // the normal rejoin threshold says it has actually healed up.
                self.recovering_units.insert(uid);
                return Some(acted);
            }
            cached_killing_blow = kb;
            cached_here_incoming = here_inc;
        }
        let withdraw_at_hp = self.w.withdraw_hp.round() as i32;
        let return_at_hp = self.w.rejoin_hp.max(self.w.withdraw_hp + 5.0).round() as i32;
        // `veterans-withdraw-early`: a promoted unit leaves the line with
        // hit points in hand and rejoins only once it has them back.
        let veteran_margin = self.veteran_hp_margin(g, uid);
        let withdraw_at_hp = withdraw_at_hp + veteran_margin;
        let return_at_hp = return_at_hp.max(withdraw_at_hp + 5);

        let hp = g.units[&uid].hp;
        // ★★★ `one_shot_recovery`: THE WITHDRAWAL LINE IS THE ENEMY'S TO SET.
        // A constant cannot know that the thing across the river hits for 70,
        // so a unit on 60 reads healthy right up to the turn it is removed
        // from the board. This asks what one blow would do to this unit here,
        // treats a unit that would not survive one as already in recovery
        // whatever its hit points say, and keeps it there while the offer
        // stands — rejoining at the static line walks it back under the same
        // gun on the same hit points.
        let killing_blow = if !self.one_shot_recovery {
            0.0
        } else if let Some(kb) = cached_killing_blow {
            kb
        } else {
            self.one_shot_killing_blow(g, pid, uid)
        };
        let one_blow_from_death =
            killing_blow > 0.0 && f64::from(hp - veteran_margin) <= killing_blow;
        if hp >= return_at_hp && !one_blow_from_death {
            self.recovering_units.remove(&uid);
            return None;
        }
        if hp <= withdraw_at_hp || one_blow_from_death {
            self.recovering_units.insert(uid);
        }
        if !self.recovering_units.contains(&uid) {
            return None;
        }

        if self.precise_evacuation && g.units[&uid].moves_left > 0.0 {
            let here = g.units[&uid].pos;
            // Probe only `here` (reusing `retreat_step`'s single-tile result
            // when available) before computing local/disk envelopes.
            let here_incoming = match cached_here_incoming {
                Some(inc) => Some(inc),
                None => g.map.get(here).map(|_| {
                    let here_envelopes = self.enemy_attack_envelopes_for_tile(g, pid, here);
                    Self::evacuation_incoming_damage(g, pid, uid, here, &here_envelopes)
                }),
            };
            // Once safely inside friendly borders, spending the turn stationary
            // is faster than sacrificing another healing tick to chase a city.
            if g.unit_heal_rate(uid) >= 15 && here_incoming.is_some_and(|inc| inc <= 1e-9) {
                return Some(self.fortify_or_stop(g, pid, uid));
            }
            if let Some(here_inc) = here_incoming {
                let holding_city = g.city_at(here).is_some_and(|city| {
                    let owner = g.cities[&city].owner;
                    owner == pid || g.suzerain_of(owner) == Some(pid)
                });
                let holding = EvacuationTile {
                    position: here,
                    incoming: here_inc,
                    healing: g.healing_location(pid, here).rate(),
                    city: holding_city,
                    distance_from_danger: 0,
                };
                // ★★★ `one_shot_recovery`, the other half: GROUND UNDER AN ENEMY'S
                // NEXT TURN IS NOT RECOVERY GROUND, whatever it heals at. When
                // `here_inc <= 1e-9`, `step_out_of_reach_to_heal` is a no-op, so
                // only `safe_healing_step`'s single candidate tile needs an
                // envelope check.
                let reachable = if self.one_shot_recovery && here_inc > 1e-9 {
                    g.reachable(uid)
                } else {
                    Vec::new()
                };
                let (envelopes, next_opt) =
                    self.safe_healing_step_with_local_envelopes(g, pid, uid, here, &reachable);
                if self.one_shot_recovery
                    && here_inc > 1e-9
                    && self.step_out_of_reach_to_heal(
                        g, pid, uid, holding, &reachable, next_opt, &envelopes,
                    )
                {
                    return Some(true);
                }
                if let Some(next) = next_opt {
                    if let Some(candidate) =
                        Self::evacuation_tile(g, pid, uid, next, None, &envelopes)
                    {
                        if Self::evacuation_tile_is_better(candidate, holding) {
                            return Some(
                                self.move_to_evacuation_tile(g, pid, uid, candidate.position)
                                    || self.fortify_or_stop(g, pid, uid),
                            );
                        }
                    }
                }
            }
        }

        // If every safe recovery route is unavailable, keep the historical
        // friendly-ground recovery rather than resuming a bad attack.
        if g.unit_heal_rate(uid) >= 15 {
            return Some(self.fortify_or_stop(g, pid, uid));
        }

        // The fast hasher, not SipHash: scan the tile slice directly using
        // cached friendly masks instead of re-indexing and calling suzerain_of
        // on every plot of the map.
        let (_, friendly_healing_mask) = Self::healing_friendly_masks(g, pid);
        let is_friendly_healing = |owner: usize| match friendly_healing_mask {
            Some(mask) => owner < 64 && (mask & (1u64 << owner)) != 0,
            None => {
                owner == pid
                    || (g.players.get(owner).is_some_and(|p| p.is_minor)
                        && g.suzerain_of(owner) == Some(pid))
            }
        };
        let mut friendly_tiles = crate::fast_map::FastSet::default();
        let tiles_slice = g.map.tiles.values().as_slice();
        let mut friendly_city_bits = [0u64; 8];
        let mut friendly_city_bits_fit = true;
        let mut any_friendly_city = false;
        for city in g.cities.values() {
            if is_friendly_healing(city.owner) {
                any_friendly_city = true;
                let cid = city.id as usize;
                if cid < 512 {
                    friendly_city_bits[cid >> 6] |= 1u64 << (cid & 63);
                } else {
                    friendly_city_bits_fit = false;
                }
            }
        }
        let city_is_friendly_healing = |cid: u32| -> bool {
            if !any_friendly_city {
                return false;
            }
            let idx = cid as usize;
            if friendly_city_bits_fit && idx < 512 {
                (friendly_city_bits[idx >> 6] & (1u64 << (idx & 63))) != 0
            } else {
                g.cities
                    .get(&cid)
                    .is_some_and(|city| is_friendly_healing(city.owner))
            }
        };
        for (index, raw_tile) in tiles_slice.iter().enumerate() {
            let pos = raw_tile.pos;
            let qualifies = if g.map.tiles.index_of(pos) == Some(index) {
                raw_tile.district.is_some()
                    || g.city_at(pos).is_some()
                    || raw_tile.owner_city.is_some_and(city_is_friendly_healing)
            } else {
                g.healing_location(pid, pos).rate() >= 15
            };
            if qualifies {
                friendly_tiles.insert(pos);
            }
        }
        if let Some(next) = g
            .route_step_to_any(uid, &friendly_tiles)
            .filter(|pos| g.can_move(uid, *pos))
        {
            return Some(self.path_move(g, pid, uid, next));
        }

        // If home is unreachable (for example, an isolated naval unit), wait
        // and use the neutral/enemy rate instead of continuing a bad attack.
        Some(self.fortify_or_stop(g, pid, uid))
    }

    pub(super) fn military_step(&mut self, g: &mut Game, pid: usize, uid: u32) -> bool {
        // The barbarian seat has no city to serve as `minor_home`. Its camp
        // guard and engine-managed Scout are already moved by the world phase;
        // every other military unit is a real raider.
        if self.barb
            && self.barbarian_tactics
            && (g.barb_camp_guards.values().any(|guard| *guard == uid)
                || g.barb_scout_homes.contains_key(&uid))
        {
            return self.fortify_or_stop(g, pid, uid);
        }
        if self.minor && (!self.barb || !self.barbarian_tactics) {
            let Some(home) = Self::minor_home(g, pid) else {
                return self.fortify_or_stop(g, pid, uid);
            };
            if g.wdist(g.units[&uid].pos, home) > MINOR_DEFENSE_RADIUS {
                if let Some(next) = g
                    .route_step(uid, home, 0)
                    .filter(|next| g.can_move(uid, *next))
                {
                    return self.path_move(g, pid, uid, next) || self.fortify_or_stop(g, pid, uid);
                }
                return self.fortify_or_stop(g, pid, uid);
            }
        }
        if let Some(acted) = self.healing_step(g, pid, uid) {
            return acted;
        }
        // `healing_step` already runs `retreat_step_with_killing_blow` whenever
        // `self.precise_evacuation && !g.is_arena()` and leaves `g` and
        // `unit_memories` untouched on `None`; in every other case
        // `retreat_step` returns `None` unconditionally. Calling it again here
        // would only repeat the same envelope lookup.
        let upos = g.units[&uid].pos;
        let rules = std::sync::Arc::clone(&g.rules);
        let spec = &rules.units[g.units[&uid].kind];
        let doctrine = Self::unit_doctrine(g, uid);
        // A settler in the barbarians' hands is never declined: recapture
        // costs one move and returns a full production payment (usually our
        // own settler walking to a camp), so it must neither be refused by
        // the duplicate/unusable guard below nor trip its freeze.
        // `barb_pid`, not `is_barbarian` — Free Cities carry the flag too.
        let barb_rescue: Option<usize> = if self.barbarian_settler_capture {
            g.barb_pid
        } else {
            None
        };
        let adjacent_enemy_settler = g.nbrs(upos).into_iter().any(|position| {
            g.unit_ids_at(position).iter().any(|other| {
                g.units[other].owner != pid
                    && g.is_at_war(pid, g.units[other].owner)
                    && g.units[other].kind == "settler"
                    && barb_rescue != Some(g.units[other].owner)
            })
        });
        let decline_settlers = adjacent_enemy_settler
            && (!self.barb || !self.barbarian_tactics)
            && (self.minor
                || g.units
                    .values()
                    .any(|unit| unit.owner == pid && unit.kind == "settler")
                || !self.has_practical_settle_site(g, pid));
        if self.condemn_heretic_here(g, pid, uid) {
            return true;
        }
        if self.capture_adjacent_civilian(g, pid, uid, decline_settlers) {
            return true;
        }
        if self.pursue_capturable_civilian(g, pid, uid, decline_settlers) {
            return true;
        }
        if decline_settlers {
            // Do not let generic tactical movement bypass the same guard and
            // walk onto a Settler this civilization cannot use.
            return self.fortify_or_stop(g, pid, uid);
        }
        if !self.minor {
            if let Some(action) = self.doctrine_action(g, pid, uid) {
                return g.apply(pid, &action).is_ok();
            }
        }
        if matches!(doctrine, UnitDoctrine::AirDefense | UnitDoctrine::AirStrike) {
            return false;
        }
        let mut enemy_ids: Vec<usize> = g
            .players
            .iter()
            .filter(|o| {
                o.id != pid
                    && o.alive
                    && g.is_at_war(pid, o.id)
                    && (!self.minor
                        || (self.barb && self.barbarian_tactics)
                        || Self::minor_enemy_near_home(g, pid, o.id))
            })
            .map(|o| o.id)
            .collect();
        // A barbarian home threat is a local defense problem, not a major-war
        // campaign. Admit the seat for the attack scan and the dedicated
        // bounded responder assignment below; unclaimed wartime units still
        // use their ordinary major-war list after that assignment gets first
        // claim.
        if !self.minor && !self.barb {
            if let Some(barb) = g.barb_pid {
                if self.barbarian_tactics
                    && (self.barbarian_presence_at_home_for_controller(g, pid, HOME_CAMP_RADIUS)
                        || self.has_harmless_naval_xp_shot(g, pid, uid))
                    && !enemy_ids.contains(&barb)
                {
                    enemy_ids.push(barb);
                }
            }
        }
        if !enemy_ids.is_empty() {
            self.patrol_targets.remove(&uid);
            // Pick the best role-adjusted exchange among all attackable tiles.
            // A scout needs a clear opportunity; an assault unit presses a
            // thinner edge, and siege spends its attacks on districts.
            let radius = if spec.has_ranged_attack() {
                g.unit_attack_range(uid).max(1)
            } else {
                1
            };
            let mut best: Option<(f64, Pos, Action)> = None;
            // Hoisted out of the candidate loop below (see
            // `Game::ranged_order_is_legal`): neither frame can move while
            // this loop applies nothing, so it is built at most once here
            // rather than once per candidate tile. Built lazily — most units
            // reach no enemy tile. `player_vision_frame` hands back the
            // engine's own `Arc`, so even that one build is a refcount bump
            // rather than a `TileBits` clone.
            let mut vision_frames: Option<(
                std::sync::Arc<crate::world::TileBits>,
                std::collections::BTreeSet<usize>,
            )> = None;
            for pos in g.wdisk(upos, radius) {
                if pos == upos
                    || g.map.get(pos).is_none()
                    || !self.is_enemy_tile(g, pos, &enemy_ids)
                    || (self.minor
                        && (!self.barb || !self.barbarian_tactics)
                        && Self::minor_home(g, pid)
                            .is_none_or(|home| g.wdist(home, pos) > MINOR_DEFENSE_RADIUS))
                {
                    continue;
                }
                // This fallback can see a Free City even when the advanced
                // war plan has no country at war. Use the same occupation
                // test before pricing its attacks. A priority shot at a
                // support unit is not an attack on the city.
                let city_deferred = g.city_at(pos).is_some_and(|city| {
                    AdvancedAi::native_revolt_retaking_would_not_hold(g, pid, city)
                });
                let distance = g.wdist(upos, pos);
                let mut modes = Vec::with_capacity(2);
                // ⚠ Candidates here are scored statically, not on a clone, so
                // an order the engine refuses can win the argmax outright and
                // the unit does nothing offensive at all — the legal shot
                // that came second is shadowed, not merely delayed. Census:
                // 519 authoritative refusals in one deployment game, all from
                // this loop. Behind `legal_tactical_candidates` the engine's
                // own predicates screen the set; the frozen identities keep
                // the historical candidates (see the field's note).
                if !city_deferred
                    && spec.has_ranged_attack()
                    && distance <= g.unit_attack_range(uid)
                    && (!(self.legal_tactical_candidates || self.naval_threat_triage) || {
                        let frames = vision_frames.get_or_insert_with(|| {
                            (g.player_vision_frame(pid), g.visibility_viewers(pid))
                        });
                        g.ranged_order_is_legal(pid, uid, pos, &frames.0, &frames.1)
                    })
                {
                    modes.push((
                        true,
                        Action::Ranged {
                            unit: uid,
                            target: pos,
                        },
                    ));
                }
                if g.units[&uid].kind == "spec_ops"
                    && distance <= g.unit_attack_range(uid)
                    && g.priority_support_target_at(pid, pos).is_some()
                    && (!self.legal_tactical_candidates || {
                        let frames = vision_frames.get_or_insert_with(|| {
                            (g.player_vision_frame(pid), g.visibility_viewers(pid))
                        });
                        g.units[&uid].attacks_left > 0
                            && g.combat_target_visible_at(pid, pos, &frames.0, &frames.1)
                            && g.unit_has_line_of_sight(uid, pos)
                    })
                {
                    modes.push((
                        true,
                        Action::PriorityTarget {
                            unit: uid,
                            target: pos,
                        },
                    ));
                }
                if !city_deferred
                    && spec.is_melee_capable()
                    && distance == 1
                    && (!self.legal_tactical_candidates || g.melee_order_is_legal(pid, uid, pos))
                {
                    modes.push((
                        false,
                        Action::Attack {
                            unit: uid,
                            target: pos,
                        },
                    ));
                }
                for (ranged, action) in modes {
                    let capture =
                        !ranged && g.city_at(pos).is_some_and(|cid| g.cities[&cid].hp <= 0);
                    let utility = if matches!(action, Action::PriorityTarget { .. }) {
                        Self::priority_target_score(g, pid, pos) as f64 - 55.0
                    } else {
                        self.exchange_score(g, uid, pos, ranged)
                            - self.attack_threshold(g, uid, pos)
                            + self.harmless_naval_xp_bonus(g, pid, uid, pos, ranged)
                            + if capture { 500.0 } else { 0.0 }
                    };
                    if best
                        .as_ref()
                        .map(|(old, old_pos, _)| {
                            utility > *old || (utility == *old && pos < *old_pos)
                        })
                        .unwrap_or(true)
                    {
                        best = Some((utility, pos, action));
                    }
                }
            }
            if let Some((utility, _, action)) = best {
                if utility > 0.0 && g.apply(pid, &action).is_ok() {
                    return true;
                }
            }
            if let Some(action) = self.barbarian_raid_action(g, pid, uid) {
                if g.apply(pid, &action).is_ok() {
                    return true;
                }
            }
            if !self.barb && self.barbarian_tactics && self.barbarian_response_step(g, pid, uid) {
                return true;
            }
            // A camp outside the local-defense assignment can still be a
            // free, visible clear on this unit's next step. Combat, pillage,
            // and any emergency garrison above retain their precedence.
            if self.clear_adjacent_empty_barbarian_camp(g, pid, uid) {
                return true;
            }
            let hostile_water_unit = g
                .units
                .values()
                .any(|enemy| enemy_ids.contains(&enemy.owner) && Self::waterborne(g, enemy.id));
            if !hostile_water_unit {
                if let Some(target) = self.naval_escort_objective(g, pid, uid) {
                    if target != upos && self.step_toward(g, pid, uid, target) {
                        return true;
                    }
                    if g.units[&uid].linked_to.is_some_and(|peer| {
                        g.units
                            .get(&peer)
                            .is_some_and(|unit| unit.kind == "settler")
                    }) {
                        return self.fortify_or_stop(g, pid, uid);
                    }
                }
            }
            if !self.minor
                && doctrine == UnitDoctrine::Recon
                && self.should_explore(g, pid, uid, true)
                && self.explore_step(g, pid, uid)
            {
                return true;
            }
            // On a capture-the-flag arena the ENEMY's flag outranks every
            // march this unit could make: standing on it wins the battle
            // outright, so any unit not spending its turn on a worthwhile
            // attack above is a unit going after it. Ours is not a target —
            // a side cannot capture its own flag — so the aim is theirs.
            // `arena_enemy_flag` is `None` on every world, so they walk past.
            //
            return match g
                .arena_enemy_flag(pid, upos)
                .or_else(|| self.capture_objective_target(g, pid, uid))
                .or_else(|| self.nearest_enemy_for_unit(g, pid, uid, &enemy_ids))
            {
                Some(t) => self.tactical_step(g, pid, uid, t, &enemy_ids, radius),
                None => self.peacetime_step(g, pid, uid, true),
            };
        }
        if let Some(action) = self.barbarian_raid_action(g, pid, uid) {
            if g.apply(pid, &action).is_ok() {
                return true;
            }
        }
        self.peacetime_step(g, pid, uid, false)
    }

    /// Civilian capture is movement, not combat. Feeding an undefended
    /// Settler or Builder into `Action::Attack` is rejected by the engine and
    /// used to leave entire armies surrounding it forever. Take the free unit
    /// with a legal move, while declining a duplicate/unusable Settler.
    pub(crate) fn capture_adjacent_civilian(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        decline_settlers: bool,
    ) -> bool {
        if g.rules.units[g.units[&uid].kind].class != "military" {
            return false;
        }
        let origin = g.units[&uid].pos;
        let target = g
            .nbrs(origin)
            .into_iter()
            .filter_map(|position| {
                if self.minor
                    && (!self.barb || !self.barbarian_tactics)
                    && Self::minor_home(g, pid)
                        .is_none_or(|home| g.wdist(home, position) > MINOR_DEFENSE_RADIUS)
                {
                    return None;
                }
                let value = g
                    .unit_ids_at(position)
                    .iter()
                    .filter_map(|other| {
                        let other = &g.units[other];
                        if other.owner == pid || !g.is_at_war(pid, other.owner) {
                            return None;
                        }
                        // A barbarian-held settler outranks everything and is
                        // never declined; see `barbarian_settler_capture`.
                        let barb_rescue =
                            self.barbarian_settler_capture && g.barb_pid == Some(other.owner);
                        match other.kind.as_str() {
                            "settler" if barb_rescue => Some(4),
                            "settler" if !decline_settlers => Some(3),
                            "settler" => None,
                            "builder" => Some(2),
                            // Traders are plundered via PILLAGE_ROUTE in Civ 6,
                            // never captured by moving onto their hex.
                            "trader" => None,
                            _ if matches!(
                                g.rules.units[other.kind].class.as_str(),
                                "civilian" | "support"
                            ) =>
                            {
                                Some(1)
                            }
                            // A religious unit is condemned, not captured, and
                            // only the barbarian hunt steps onto one here; a
                            // major's answer is `AdvancedAi::condemn_step`.
                            _ if self.hunts_heretics()
                                && g.rules.units[other.kind].class == "religious" =>
                            {
                                Some(1)
                            }
                            _ => None,
                        }
                    })
                    .max()?;
                g.can_move(uid, position).then_some((value, position))
            })
            .max_by_key(|(value, position)| (*value, std::cmp::Reverse(*position)))
            .map(|(_, position)| position);
        let Some(to) = target else {
            return false;
        };
        if g.apply(pid, &Action::Move { unit: uid, to }).is_err() {
            return false;
        }
        // Arriving on a religious unit with movement left is the whole hunt.
        self.condemn_heretic_here(g, pid, uid);
        true
    }

    /// Whether this controller is the barbarian seat hunting religious units.
    fn hunts_heretics(&self) -> bool {
        self.barb && self.barbarian_tactics && self.barbarian_heretic_hunt
    }

    /// The barbarian half of the religious hunt: a raider standing on a
    /// religious unit's tile with movement left condemns it. `g.apply` holds
    /// the engine's own legality (a military mover, war, the same tile,
    /// movement left), so this only chooses the target — the weakest first,
    /// then the lowest id, for a stable replay. Nothing for a major: its
    /// answer is `AdvancedAi::condemn_step`, and the frozen anchor never
    /// carries `barbarian_tactics`.
    pub(crate) fn condemn_heretic_here(&self, g: &mut Game, pid: usize, uid: u32) -> bool {
        if !self.hunts_heretics() {
            return false;
        }
        let unit = &g.units[&uid];
        if g.rules.units[unit.kind].class != "military" || unit.moves_left <= 0.0 {
            return false;
        }
        let here = unit.pos;
        let target_unit = g
            .unit_ids_at(here)
            .iter()
            .filter(|oid| {
                let other = &g.units[oid];
                other.owner != pid
                    && g.rules.units[other.kind].class == "religious"
                    && g.is_at_war(pid, other.owner)
            })
            .min_by_key(|oid| (g.units[oid].hp, *oid));
        let Some(target_unit) = target_unit else {
            return false;
        };
        let kind = g.units[&uid].kind.as_str();
        think!(self.journal, Military, Decision,
               "{kind} {uid} condemns the heretic on its tile";
               "a religious unit is wiped by the movement a military unit \
                spends standing on it, and the barbarians spend it";
               here);
        g.apply(
            pid,
            &Action::CondemnHeretic {
                unit: uid,
                target_unit: *target_unit,
            },
        )
        .is_ok()
    }

    /// The rescue pursuit: a capturable civilian within reach is taken by
    /// walking onto it, not watched from adjacency.
    ///
    /// Adjacent-only capture lost a settler on the live seat
    /// (`civvis-20260818T222844Z` t27–t33): the pursuer stepped to the tile
    /// *beside* the settler every turn — the position a ranged attack wants,
    /// and the engine rejects attacks on an undefended civilian — while the
    /// barbarians walked it home to a camp. One step per call; the unit loop
    /// composes the walk within the turn, and the adjacent branch above
    /// finishes the capture. Settlers and builders only: a generic support
    /// pickup is not worth pulling a formation apart, and stays
    /// adjacent-only. The barbarian hunt (`barbarian_heretic_hunt`) also
    /// walks onto a religious unit, which it condemns rather than captures.
    ///
    /// Two callers, two horizons. The barbarian hunter chases a Settler or
    /// Builder its whole side can see out to `BARBARIAN_SETTLER_PURSUIT_RADIUS`
    /// inside its raid ring, and anything else within this turn's movement
    /// (see the shared-sight note in the body). A major under
    /// `barbarian_settler_capture` chases a BARBARIAN-HELD settler out to
    /// `BARBARIAN_SETTLER_PURSUIT_RADIUS` — a settler walks two tiles a turn
    /// and a camp is where it is going, so the turn after next is the last
    /// cheap one — unless the unit is the only soldier in one of our cities,
    /// which chases only what it can take this turn. Everything else a major
    /// pursues stays within this turn's reach.
    pub(crate) fn pursue_capturable_civilian(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        decline_settlers: bool,
    ) -> bool {
        // ★★★★★ THE BARBARIANS IN THIS ENGINE DO NOT HUNT CIVILIANS, AND THE
        // ONES IN CIVILIZATION VI DO NOTHING ELSE.
        //
        // MEASURED, `ai_eval live live_without_camp_reach`, 6 pairs / 36
        // seat-games each, 6 players, 150 turns, online speed:
        // **civilians lost to barbarians 0.31 and 0.25 per game**. The live
        // Civilization VI seat on the same shape lost **8 Settlers and 2
        // Builders in 104 turns** on run civvis-20260821T130446Z and **4 and 4
        // by turn 62** on civvis-20260821T133955Z. That is a factor of roughly
        // THIRTY, and it is a fidelity bug rather than a tuning question: an
        // undefended Settler is the single most valuable thing on a
        // Civilization VI map and the barbarian AI beelines for it.
        //
        // The cause is this gate. `capture_adjacent_civilian` is ungated, so a
        // barbarian takes a Settler that happens to end its turn next to one —
        // an accident. The PURSUIT, which is what actually costs the empire its
        // walkers, was gated behind `civilian_rescue`, a flag the barbarian
        // seat never carries (`BasicAi::new()` ships it off and the barbarian
        // controller is a `BasicAi`). So raiders marched at the camp's reported
        // CITY and walked past Settlers on the road.
        //
        // ⚠ THIS CHANGES EVERY SIMULATED GAME, deliberately. Any measurement
        // that priced a settler-protection treatment before this date was
        // pricing it against an opponent that did not take settlers, and read
        // as noise for that reason. The raid leash still applies below, so this
        // is a barbarian that hunts what is in its own raid ring, not one that
        // chases a walker across the map.
        let barbarian_hunter = self.barb && self.barbarian_tactics;
        let major_rescue = self.barbarian_settler_capture && !barbarian_hunter;
        if (!barbarian_hunter && !major_rescue)
            || g.rules.units[g.units[&uid].kind].class != "military"
        {
            return false;
        }
        let origin = g.units[&uid].pos;
        let reach = g.units[&uid].moves_left.floor() as i32;
        // The barbarian's contract is unchanged: no step with under two
        // movement. A major with one point left still takes the step that
        // puts it beside tomorrow's capture.
        if reach < if major_rescue { 1 } else { 2 } {
            return false;
        }
        // A unit standing on or beside one of our own settlers is plausibly
        // its escort; rescuing one civilian must not expose another.
        let beside_own_settler = g.nbrs(origin).into_iter().chain([origin]).any(|position| {
            g.unit_ids_at(position).iter().any(|other| {
                *other != uid && g.units[other].owner == pid && g.units[other].kind == "settler"
            })
        });
        if beside_own_settler {
            return false;
        }
        // The only soldier in one of our cities does not leave it for a walk
        // of several turns; it still takes a capture it can make this turn.
        let lone_garrison = g
            .city_at(origin)
            .is_some_and(|cid| g.cities[&cid].owner == pid)
            && g.unit_ids_at(origin)
                .iter()
                .filter(|other| {
                    let other = &g.units[other];
                    other.owner == pid && g.rules.units[other.kind].class == "military"
                })
                .count()
                <= 1;
        let far_horizon = if major_rescue && !lone_garrison {
            reach.max(BARBARIAN_SETTLER_PURSUIT_RADIUS)
        } else {
            reach
        };
        // ★ THE BARBARIAN SIDE SHARES ITS EYES (2026-12-13). The hunt above
        // counted only what the raider itself could reach this turn, so a
        // warrior chased a Settler exactly two tiles off and walked past one at
        // three that a camp guard or a sister raider was looking at. Civilization
        // VI's barbarians are one player with one map: what any of them sees,
        // all of them see. MEASURED on the Deity proxy (30 seeds from
        // 2026121393000, the live genome, every host-only gene on): the measured
        // seat lost 0.07 Settlers a game to barbarians, 2 games in 30, against
        // the live Deity seat's 0.61 a game, 99 of 251 runs since 2026-12-01
        // (`settlers_captured`, `tools/civ6_settler_captures.py`). Half of the
        // live captures are read as `site-in-barbarian-nest`: a raider already
        // near the site the Settler was walking to. A Settler or Builder on a
        // tile the barbarian seat sees is now hunted out to
        // `BARBARIAN_SETTLER_PURSUIT_RADIUS`, two turns of a warrior's walk,
        // still inside the raid ring. Unconditional: a simulator gap, not a
        // strategy (operator 2026-12-13, "we very much want the simulator to
        // reflect live games").
        let side_sight = barbarian_hunter.then(|| g.player_vision_frame(pid));
        let barb_rescue: Option<usize> = g.barb_pid;
        let minor_gate = (self.minor && (!self.barb || !self.barbarian_tactics))
            .then(|| Self::minor_home(g, pid));
        let goal = g
            .units
            .values()
            .filter_map(|other| {
                if other.owner == pid || !g.is_at_war(pid, other.owner) {
                    return None;
                }
                let value = match other.kind.as_str() {
                    "settler" if barb_rescue == Some(other.owner) => 4,
                    "settler" if !decline_settlers => 3,
                    "builder" => 2,
                    _ if barbarian_hunter
                        && self.barbarian_heretic_hunt
                        && g.rules.units[other.kind].class == "religious" =>
                    {
                        1
                    }
                    _ => return None,
                };
                if let Some(home) = minor_gate {
                    if home.is_none_or(|home| g.wdist(home, other.pos) > MINOR_DEFENSE_RADIUS) {
                        return None;
                    }
                }
                let distance = g.wdist(origin, other.pos);
                // Only a barbarian-held settler is worth a major's longer
                // walk; a barbarian walks as far for any Settler or Builder
                // its side can see.
                let side_sees = side_sight
                    .as_ref()
                    .is_some_and(|sight| matches!(value, 2 | 3) && g.sees(sight, other.pos));
                let horizon = if value == 4 {
                    far_horizon
                } else if side_sees {
                    reach.max(BARBARIAN_SETTLER_PURSUIT_RADIUS)
                } else {
                    reach
                };
                if distance < 2 || distance > horizon {
                    return None;
                }
                // The raid ring is what keeps a successful raid from becoming
                // an all-map chase; a hunted civilian is not an exemption from
                // it. See `barbarian_target_allowed_for_controller`.
                if !self.barbarian_target_allowed_for_controller(g, uid, other.pos) {
                    return None;
                }
                // An incidental pickup is not a city assault. Majors leave
                // civilians under known bombardment to the tactical planner;
                // barbarian raids retain their existing behavior.
                if major_rescue
                    && g.cities.values().any(|city| {
                        Self::city_centre_strikes(g, pid, city, other.pos)
                            || Self::city_encampment_strikes(g, pid, city, other.pos)
                    })
                {
                    return None;
                }
                // A civilian standing under an enemy military unit cannot be
                // captured by entering; that tile is an attack problem.
                let guarded = g.unit_ids_at(other.pos).iter().any(|oid| {
                    let blocker = &g.units[oid];
                    blocker.owner != pid && g.rules.units[blocker.kind].class == "military"
                });
                if guarded {
                    return None;
                }
                Some((
                    value,
                    std::cmp::Reverse(distance),
                    std::cmp::Reverse(other.pos),
                ))
            })
            .max()
            .map(|(_, _, std::cmp::Reverse(position))| position);
        let Some(goal) = goal else {
            return false;
        };
        let Some(next) = g
            .route_step(uid, goal, 0)
            .filter(|next| g.can_move(uid, *next))
        else {
            return false;
        };
        // A safe prize can still have a dangerous approach. Recheck each
        // issued step, since native movement may end before reaching the goal.
        if major_rescue
            && g.cities.values().any(|city| {
                Self::city_centre_strikes(g, pid, city, next)
                    || Self::city_encampment_strikes(g, pid, city, next)
            })
        {
            return false;
        }
        let kind = g.units[&uid].kind.as_str();
        think!(self.journal, Military, Decision,
               "{kind} {uid} marches to rescue a capturable civilian";
               "an undefended enemy civilian is {far_horizon} or fewer tiles away; \
                walking onto it captures it, and a settler taken back from \
                the barbarians repays its whole production";
               goal);
        if !self.path_move(g, pid, uid, next) {
            return false;
        }
        // A raider that lands on a religious unit with movement to spare
        // finishes the hunt in the same step.
        self.condemn_heretic_here(g, pid, uid);
        true
    }

    /// Minors guard home; majors explore, then garrison the nearest city.
    ///
    /// `at_war` is threaded in because `military_step` *falls through to here*
    /// when it can find no objective — which at war is the common case, since
    /// `nearest_enemy_for_unit` needs a visible enemy and a besieging stack is
    /// routinely fogged. The old call site passed a hardcoded `false`, so
    /// `should_explore`'s opening `if at_war { return false }` was dead by
    /// construction and a unit whose homeland was under attack went
    /// exploring. Off, the historical `false` is preserved exactly.
    pub(super) fn peacetime_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        at_war: bool,
    ) -> bool {
        let upos = g.units[&uid].pos;
        let at_war = at_war && self.come_ashore;
        if self.minor && (!self.barb || !self.barbarian_tactics) {
            let cities = g.player_city_ids(pid);
            if cities.is_empty() {
                return false;
            }
            let cap = g.cities[&cities[0]].pos;
            if g.wdist(upos, cap) > 2 {
                return self.step_toward(g, pid, uid, cap);
            }
            return self.fortify_or_stop(g, pid, uid);
        }
        if self.barb && self.barbarian_tactics {
            let Some(home) = Self::barbarian_home(g, uid) else {
                return self.fortify_or_stop(g, pid, uid);
            };
            if g.wdist(upos, home) > 1 {
                return self.step_toward(g, pid, uid, home);
            }
            return self.fortify_or_stop(g, pid, uid);
        }
        // `garrison-before-the-surprise`: a stronger major's soldier near a
        // city with no soldier drafts the nearest idle one home, ahead of
        // every errand below.
        if let Some(acted) = self.garrison_before_the_surprise_step(g, pid, uid) {
            return acted;
        }
        // An adjacent empty camp is a completed objective, not a route to
        // price: enter it before this otherwise peaceful unit starts a longer
        // village, escort, or patrol task.
        if self.clear_adjacent_empty_barbarian_camp(g, pid, uid) {
            return true;
        }
        // Tribal villages expire the instant another civilization reaches
        // them. Let the chosen Scout — or the bounded military fallback when
        // no Scout can take it — collect before this unit receives a generic
        // escort, improvement, or patrol assignment. Civilians never enter
        // this branch; their dedicated steps retain their local jobs.
        if self.village_seeking && self.village_collection_step(g, pid, uid) {
            return true;
        }
        if let Some(target) = self.naval_escort_objective(g, pid, uid) {
            if target != upos && self.step_toward(g, pid, uid, target) {
                return true;
            }
            if g.units[&uid].linked_to.is_some_and(|peer| {
                g.units
                    .get(&peer)
                    .is_some_and(|unit| unit.kind == "settler")
            }) {
                return self.fortify_or_stop(g, pid, uid);
            }
        }
        let special_improver = {
            let unit = &g.units[&uid];
            unit.owner == pid && unit.charges > 0 && !g.rules.units[unit.kind].builds.is_empty()
        };
        if special_improver {
            if let Some(acted) = self.special_improver_step(g, pid, uid) {
                return acted;
            }
        }
        // Coming ashore outranks exploring. A Recon unit explores for as long
        // as any unseen tile remains, which on an ocean map is forever, so
        // Scouts and Skirmishers walked off across the water and never came
        // back: 11% of every empire's land army ended its games embarked,
        // where no upgrade is offered at all. Only that case jumps the queue —
        // a unit merely away from home still explores first and modernizes
        // afterwards, because taking recon off the map early costs more than
        // the delayed upgrade is worth.
        if g.is_embarked(&g.units[&uid]) && self.modernization_step(g, pid, uid) {
            return true;
        }
        // ...and coming ashore has to outrank exploring for the units that
        // have no upgrade waiting too, which is most of them. See
        // `disembark_step`.
        if self.come_ashore && self.disembark_step(g, pid, uid) {
            return true;
        }
        if self.should_explore(g, pid, uid, at_war) && self.explore_step(g, pid, uid) {
            return true;
        }
        if self.modernization_step(g, pid, uid) {
            return true;
        }
        // `retainers-garrison-the-short-cities`: an idle soldier garrisons
        // an Amenity-short city while Retainers is slotted.
        if let Some(acted) = self.retainers_garrison_step(g, pid, uid) {
            return acted;
        }
        if self.patrol_step(g, pid, uid) {
            return true;
        }
        self.fortify_or_stop(g, pid, uid)
    }

    /// Walk a unit that has outlived its era back inside the borders, where
    /// it can be upgraded. Gold upgrades are only offered in friendly
    /// territory, so a unit that spends its whole life on frontier patrol or
    /// in no-man's-land can never modernize however rich its owner is; the
    /// modernization pass simply never sees it. Only units whose successor is
    /// already unlocked and paid for make the trip.
    ///
    /// An embarked unit is included deliberately: it is the case that most
    /// needs the trip, since no upgrade at all is offered at sea.
    pub(super) fn modernization_step(&mut self, g: &mut Game, pid: usize, uid: u32) -> bool {
        let target = {
            let unit = &g.units[&uid];
            let upos = unit.pos;
            if g.unit_upgrade_target(pid, unit.kind).is_none() {
                return false;
            }
            let at_home = g
                .map
                .get(upos)
                .and_then(|tile| tile.owner_city)
                .and_then(|cid| g.cities.get(&cid))
                .is_some_and(|city| city.owner == pid);
            if at_home {
                return false; // already somewhere the upgrade can be taken
            }
            let Some((_, gold, _)) = g.unit_upgrade_price(pid, &unit.kind) else {
                return false;
            };
            if g.players[pid].gold < gold {
                return false; // no point marching home to an empty treasury
            }
            g.player_city_ids(pid)
                .into_iter()
                .map(|cid| g.cities[&cid].pos)
                .min_by_key(|pos| (g.wdist(upos, *pos), *pos))
        };
        match target {
            Some(pos) => self.step_toward(g, pid, uid, pos),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests;
