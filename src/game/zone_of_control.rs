//! Zones of control: which units exert one, which ignore them, and how they
//! stop a move.
//!
//! `exerts_zoc`, `unit_ignores_zoc`, `in_enemy_zoc`, `enters_enemy_zoc` and
//! `stop_unit_by_zoc` for single units. The `formation_*` checks do the
//! same for an escorted formation (`unit_shares_escort_movement`).
//! `noncombat_action_blocked_by_zoc` covers civilian actions.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use super::*;

static NEXT_ZOC_TABLES_ID: AtomicU64 = AtomicU64::new(1);

struct ZocDistrictBoardSlot {
    tables_id: u64,
    slot_ptr: usize,
    tile_len: usize,
    tiles_state_id: u64,
    secondary_state_id: u64,
    bloom_lo: u64,
    bloom_hi: u64,
    indices: Vec<usize>,
}

const ZOC_DISTRICT_BOARD_CACHE_CAP: usize = 16;

/// Pre-resolved per-flood ZOC context: hoists a 128-bit (`idx & 63` × `(idx >> 6) & 63`)
/// register bloom filter of ZOC-exerting districts once per movement flood so
/// `enters_enemy_zoc_index_ctx` is `Copy`, never touches TLS, `Arc`, or `state_id()`,
/// and rejects ~99%+ of non-ZOC neighbors in 2 register instructions without reading tiles.
#[derive(Clone, Copy)]
pub(super) struct ZocFloodContext<'a> {
    pub(super) test: ZocTest<'a>,
    district_bloom_lo: u64,
    district_bloom_hi: u64,
}

const ZOC_BLOOM_FAST_SLOTS: usize = 256;
type ZocBloomFastEntry = (u64, u64, u64, u64);

thread_local! {
    /// 3-instruction last-hit fast path: `(tiles_state_id, tables_id, bloom_lo, bloom_hi)`.
    /// Both `tiles_state_id` (`next_tile_state_nonce`) and `tables_id`
    /// (`NEXT_ZOC_TABLES_ID`) are process-wide monotonic non-zero u64s, so a
    /// match is ABA-free for both empty and non-empty blooms without touching
    /// `RefCell` or `Arc` atomics.
    static ZOC_BLOOM_LAST: Cell<ZocBloomFastEntry> = const { Cell::new((0, 0, 0, 0)) };
    /// Heap-boxed 256-slot direct-mapped L1 bloom cache across views and clones.
    static ZOC_BLOOM_FAST: RefCell<Box<[ZocBloomFastEntry; ZOC_BLOOM_FAST_SLOTS]>> =
        RefCell::new(Box::new([(0, 0, 0, 0); ZOC_BLOOM_FAST_SLOTS]));
    static ZOC_DISTRICT_BOARD_CACHE: RefCell<Vec<ZocDistrictBoardSlot>> =
        const { RefCell::new(Vec::new()) };
}

const ZOC_U_SEA: u8 = 1;
const ZOC_U_RELIGIOUS: u8 = 2;
const ZOC_U_EXERTS: u8 = 4;
const ZOC_U_IGNORES: u8 = 8;
const ZOC_U_PASSENGER: u8 = 16;
const ZOC_U_ESCORT_MOBILITY: u8 = 32;
/// Entering a zone of control takes the unit's remaining Movement as well as
/// its next step. See [`Game::stop_unit_by_zoc`].
const ZOC_U_SPENT: u8 = 64;

pub(crate) struct ZocTables {
    id: u64,
    terrain_water: Vec<bool>,
    unit_flags: Vec<u8>,
    district_zoc: Vec<bool>,
    district_is_encampment: Vec<bool>,
    promo_zoc: Vec<f64>,
    promo_escort_mobility: Vec<f64>,
}

impl ZocTables {
    fn build(rules: &Rules) -> Self {
        let names = ZocNames::get();
        let mut terrain_water = Vec::new();
        for (&name, spec) in &rules.terrains {
            if spec.water {
                let id = name.id() as usize;
                if id >= terrain_water.len() {
                    terrain_water.resize(id + 1, false);
                }
                terrain_water[id] = true;
            }
        }
        let longship = crate::name!("viking_longship");
        let mut unit_flags = Vec::new();
        for (&name, spec) in &rules.units {
            let mut f = 0u8;
            if spec.domain.as_deref() == Some("sea") {
                f |= ZOC_U_SEA;
            }
            if spec.class == "religious" {
                f |= ZOC_U_RELIGIOUS;
            }
            if spec.zone_of_control {
                f |= ZOC_U_EXERTS;
            }
            if spec.cavalry
                || spec.promotion_class == "naval_raider"
                || spec.domain.as_deref() == Some("air")
                || name == longship
            {
                f |= ZOC_U_IGNORES;
            }
            if matches!(spec.class.as_str(), "civilian" | "support") {
                f |= ZOC_U_PASSENGER | ZOC_U_SPENT;
            }
            if spec.class == "religious" && !Game::starts_theological_combat(name) {
                f |= ZOC_U_SPENT;
            }
            if !spec.effects.is_empty()
                && spec.effects.get_name(names.escort_mobility).unwrap_or(0.0) > 0.0
            {
                f |= ZOC_U_ESCORT_MOBILITY;
            }
            if f != 0 {
                let id = name.id() as usize;
                if id >= unit_flags.len() {
                    unit_flags.resize(id + 1, 0);
                }
                unit_flags[id] = f;
            }
        }
        let mut district_zoc = Vec::new();
        let mut district_is_encampment = Vec::new();
        for (&name, spec) in &rules.districts {
            let id = name.id() as usize;
            if spec.effects.get("zone_of_control").copied().unwrap_or(0.0) > 0.0 {
                if id >= district_zoc.len() {
                    district_zoc.resize(id + 1, false);
                }
                district_zoc[id] = true;
            }
            if name == names.encampment || spec.replaces == Some(names.encampment) {
                if id >= district_is_encampment.len() {
                    district_is_encampment.resize(id + 1, false);
                }
                district_is_encampment[id] = true;
            }
        }
        let mut promo_zoc = Vec::new();
        let mut promo_escort_mobility = Vec::new();
        for (&name, spec) in &rules.promotions {
            if spec.effects.is_empty() {
                continue;
            }
            let zoc_v = spec.effects.get_name(names.zone_of_control).unwrap_or(0.0);
            if zoc_v != 0.0 {
                let id = name.id() as usize;
                if id >= promo_zoc.len() {
                    promo_zoc.resize(id + 1, 0.0);
                }
                promo_zoc[id] = zoc_v;
            }
            let esc_v = spec.effects.get_name(names.escort_mobility).unwrap_or(0.0);
            if esc_v != 0.0 {
                let id = name.id() as usize;
                if id >= promo_escort_mobility.len() {
                    promo_escort_mobility.resize(id + 1, 0.0);
                }
                promo_escort_mobility[id] = esc_v;
            }
        }
        Self {
            id: NEXT_ZOC_TABLES_ID.fetch_add(1, Ordering::Relaxed),
            terrain_water,
            unit_flags,
            district_zoc,
            district_is_encampment,
            promo_zoc,
            promo_escort_mobility,
        }
    }

    #[inline]
    fn promo_sum(table: &[f64], promotions: &std::collections::BTreeSet<Name>) -> f64 {
        if promotions.is_empty() || table.is_empty() {
            return 0.0;
        }
        let mut sum = 0.0;
        for &p in promotions {
            if let Some(&v) = table.get(p.id() as usize) {
                sum += v;
            }
        }
        sum
    }
}

#[inline]
fn zoc_tables(rules: &Rules) -> &ZocTables {
    rules.zoc_tables.get_or_init(|| ZocTables::build(rules))
}

pub(super) struct ZocNames {
    escort_mobility: Name,
    zone_of_control: Name,
    giant_death_robot: Name,
    encampment: Name,
}

impl ZocNames {
    #[inline]
    fn get() -> &'static Self {
        static NAMES: OnceLock<ZocNames> = OnceLock::new();
        NAMES.get_or_init(|| Self {
            escort_mobility: crate::name!("escort_mobility"),
            zone_of_control: crate::name!("zone_of_control"),
            giant_death_robot: crate::name!("giant_death_robot"),
            encampment: crate::name!("encampment"),
        })
    }
}

impl Game {
    pub(super) fn unit_shares_escort_movement(&self, unit: &Unit) -> bool {
        let tables = zoc_tables(&self.rules);
        let flags = tables
            .unit_flags
            .get(unit.kind.id() as usize)
            .copied()
            .unwrap_or(0);
        (flags & ZOC_U_ESCORT_MOBILITY) != 0
            || ZocTables::promo_sum(&tables.promo_escort_mobility, &unit.promotions) > 0.0
    }

    /// Unit and promotion eligibility. Domain, war and the river edge
    /// to a particular target are checked separately.
    #[inline]
    pub fn exerts_zoc(&self, u: &Unit) -> bool {
        // Embarkation does not remove a land unit's ZOC. Its native domain
        // still limits projection to land tiles, which is handled by the
        // caller when comparing the target tile's domain.
        let tables = zoc_tables(&self.rules);
        let flags = tables
            .unit_flags
            .get(u.kind.id() as usize)
            .copied()
            .unwrap_or(0);
        (flags & ZOC_U_EXERTS) != 0 || ZocTables::promo_sum(&tables.promo_zoc, &u.promotions) > 0.0
    }

    #[inline]
    pub(super) fn unit_ignores_zoc_ref(&self, unit: &Unit, tables: &ZocTables) -> bool {
        let flags = tables
            .unit_flags
            .get(unit.kind.id() as usize)
            .copied()
            .unwrap_or(0);
        if (flags & ZOC_U_IGNORES) != 0 {
            return true;
        }
        if (flags & ZOC_U_PASSENGER) == 0 {
            return false;
        }
        unit.linked_to
            .and_then(|peer| self.units.get(&peer))
            .is_some_and(|peer| {
                (tables
                    .unit_flags
                    .get(peer.kind.id() as usize)
                    .copied()
                    .unwrap_or(0)
                    & ZOC_U_IGNORES)
                    != 0
            })
    }

    /// Cavalry, Naval Raiders, the Viking Longship, and air units ignore
    /// incoming ZOC. Civilian/support passengers inherit that ability from
    /// an escort, matching linked-formation behavior in Civ VI.
    pub fn unit_ignores_zoc(&self, uid: u32) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        self.unit_ignores_zoc_ref(unit, zoc_tables(&self.rules))
    }

    #[inline]
    fn action_locked_by_zoc_ref(&self, unit: &Unit) -> bool {
        if !(unit.started_turn_in_zoc && unit.acted && !unit.moved) {
            return false;
        }
        let tables = zoc_tables(&self.rules);
        if self.unit_ignores_zoc_ref(unit, tables) {
            return false;
        }
        let Some(index) = self.map.tiles.index_of(unit.pos) else {
            return false;
        };
        let mover = self.zoc_mover(unit);
        self.in_enemy_zoc_at_with(mover, index, tables, ZocNames::get())
    }

    #[inline]
    pub(super) fn formation_movement_locked_by_zoc_for(&self, unit: &Unit) -> bool {
        if unit.zoc_stopped {
            return true;
        }
        if unit.started_turn_in_zoc
            && unit.acted
            && !unit.moved
            && self.action_locked_by_zoc_ref(unit)
        {
            return true;
        }
        self.passengers(unit).any(|peer| {
            peer.zoc_stopped
                || (peer.started_turn_in_zoc
                    && peer.acted
                    && !peer.moved
                    && self.action_locked_by_zoc_ref(peer))
        })
    }

    pub(super) fn formation_movement_locked_by_zoc(&self, uid: u32) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return true;
        };
        self.formation_movement_locked_by_zoc_for(unit)
    }

    /// [`Self::formation_movement_locked_by_zoc`] as it will read when this
    /// unit's own next turn begins: with `uid`'s own `zoc_stopped`,
    /// `started_turn_in_zoc`, `acted` and `moved` all cleared, and nothing
    /// else changed.
    ///
    /// Those four are everything a turn's start resets that the lock reads
    /// off the unit itself, so with them cleared the unit's own two terms are
    /// false and what is left is its linked peer's, read as the peer stands.
    /// This is the lock a caller used to learn by writing those four fields
    /// on a copy of the game and asking the ordinary question; see
    /// [`Game::approach_arrivals_on_a_fresh_turn`].
    pub(super) fn formation_movement_locked_on_a_fresh_turn(&self, uid: u32) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return true;
        };
        self.passengers(unit)
            .any(|peer| peer.zoc_stopped || self.action_locked_by_zoc_ref(peer))
    }

    /// Which units of a formation a tile has to be tested against, decided
    /// without naming one. See [`ZocTest`].
    #[cfg(test)]
    pub(super) fn formation_zoc_test(&self, uid: u32) -> ZocTest<'_> {
        let Some(unit) = self.units.get(&uid) else {
            return ZocTest {
                mover: None,
                peer: None,
                tables: zoc_tables(&self.rules),
                names: ZocNames::get(),
            };
        };
        self.formation_zoc_test_for(unit)
    }

    pub(super) fn formation_zoc_test_for<'a>(&'a self, unit: &'a Unit) -> ZocTest<'a> {
        let tables = zoc_tables(&self.rules);
        let names = ZocNames::get();
        let mover = (!self.unit_ignores_zoc_ref(unit, tables))
            .then(|| self.zoc_mover_with_mask(unit, tables))
            .filter(|m| m.religion.is_some() || m.war_mask != Some(0));
        let peer = self
            .passengers(unit)
            .find(|peer| !self.unit_ignores_zoc_ref(peer, tables))
            .map(|peer| self.zoc_mover_with_mask(peer, tables))
            .filter(|m| m.religion.is_some() || m.war_mask != Some(0));
        ZocTest {
            mover,
            // Two ordinary escorts of one owner ask exactly the same question.
            peer: peer.filter(|other| Some(*other) != mover),
            tables,
            names,
        }
    }

    #[inline]
    pub(super) fn zoc_enemy_has_cities_for_mask(&self, war_mask: Option<u64>) -> bool {
        self.zoc_enemy_has_cities(war_mask)
    }

    #[inline]
    pub(super) fn unit_in_enemy_zoc_with_war_mask(
        &self,
        unit: &Unit,
        tile_index: usize,
        war_mask: Option<u64>,
        enemy_has_cities: bool,
    ) -> bool {
        let tables = zoc_tables(&self.rules);
        if self.unit_ignores_zoc_ref(unit, tables) {
            return false;
        }
        let religious = (tables
            .unit_flags
            .get(unit.kind.id() as usize)
            .copied()
            .unwrap_or(0)
            & ZOC_U_RELIGIOUS)
            != 0;
        let religion = unit.religion.as_deref().filter(|_| religious);
        if religion.is_none() && war_mask == Some(0) {
            return false;
        }
        let mover = ZocMover {
            owner: unit.owner,
            religion,
            war_mask,
            enemy_has_cities,
        };
        self.in_enemy_zoc_at_with(mover, tile_index, tables, ZocNames::get())
    }

    #[inline]
    fn zoc_enemy_has_cities(&self, war_mask: Option<u64>) -> bool {
        if self.cities.is_empty() {
            return false;
        }
        match war_mask {
            Some(mask) => {
                let owners = self.cities.owners_mask();
                (owners & (1u64 << 63)) != 0 || (mask & owners) != 0
            }
            None => true,
        }
    }

    #[inline]
    fn zoc_mover_is_at_war(&self, mover: ZocMover<'_>, other: usize) -> bool {
        match mover.war_mask {
            Some(mask) if other < self.players.len() => (mask & (1u64 << other)) != 0,
            _ => self.is_at_war(mover.owner, other),
        }
    }

    fn zoc_mover<'a>(&self, unit: &'a Unit) -> ZocMover<'a> {
        let religious = (zoc_tables(&self.rules)
            .unit_flags
            .get(unit.kind.id() as usize)
            .copied()
            .unwrap_or(0)
            & ZOC_U_RELIGIOUS)
            != 0;
        let war_mask = self
            .memo
            .war_mask_last
            .get()
            .and_then(|(cached, mask)| (cached == unit.owner).then_some(mask));
        let enemy_has_cities = self.zoc_enemy_has_cities(war_mask);
        ZocMover {
            owner: unit.owner,
            religion: unit.religion.as_deref().filter(|_| religious),
            war_mask,
            enemy_has_cities,
        }
    }

    fn zoc_mover_with_mask<'a>(&self, unit: &'a Unit, tables: &ZocTables) -> ZocMover<'a> {
        let religious = (tables
            .unit_flags
            .get(unit.kind.id() as usize)
            .copied()
            .unwrap_or(0)
            & ZOC_U_RELIGIOUS)
            != 0;
        let war_mask = self.war_mask_cached(unit.owner);
        let enemy_has_cities = self.zoc_enemy_has_cities(war_mask);
        ZocMover {
            owner: unit.owner,
            religion: unit.religion.as_deref().filter(|_| religious),
            war_mask,
            enemy_has_cities,
        }
    }

    pub(super) fn formation_zoc_flood_context_for<'a>(
        &'a self,
        unit: &'a Unit,
    ) -> ZocFloodContext<'a> {
        let test = self.formation_zoc_test_for(unit);
        self.formation_zoc_flood_context_from_test(test)
    }

    #[inline]
    fn formation_zoc_flood_context_from_test<'a>(&self, test: ZocTest<'a>) -> ZocFloodContext<'a> {
        let any_enemy_cities = test.mover.is_some_and(|m| m.enemy_has_cities)
            || test.peer.is_some_and(|p| p.enemy_has_cities);
        let (district_bloom_lo, district_bloom_hi) = if any_enemy_cities {
            self.zoc_district_bloom(test.tables)
        } else {
            (0, 0)
        };
        ZocFloodContext {
            test,
            district_bloom_lo,
            district_bloom_hi,
        }
    }

    #[inline]
    pub(super) fn enters_enemy_zoc_index_ctx(
        &self,
        ctx: &ZocFloodContext<'_>,
        index: usize,
    ) -> bool {
        ctx.test.mover.is_some_and(|mover| {
            self.in_enemy_zoc_at_resolved(
                mover,
                index,
                ctx.test.tables,
                ctx.test.names,
                ctx.district_bloom_lo,
                ctx.district_bloom_hi,
            )
        }) || ctx.test.peer.is_some_and(|peer| {
            self.in_enemy_zoc_at_resolved(
                peer,
                index,
                ctx.test.tables,
                ctx.test.names,
                ctx.district_bloom_lo,
                ctx.district_bloom_hi,
            )
        })
    }

    /// The tile half of [`Game::formation_enters_enemy_zoc`], once the
    /// formation half is settled.
    pub(super) fn enters_enemy_zoc(&self, test: &ZocTest<'_>, pos: Pos) -> bool {
        self.map
            .tiles
            .index_of(pos)
            .is_some_and(|index| self.enters_enemy_zoc_index(test, index))
    }

    #[inline]
    pub(super) fn enters_enemy_zoc_index(&self, test: &ZocTest<'_>, index: usize) -> bool {
        test.mover
            .is_some_and(|mover| self.in_enemy_zoc_at_with(mover, index, test.tables, test.names))
            || test
                .peer
                .is_some_and(|peer| self.in_enemy_zoc_at_with(peer, index, test.tables, test.names))
    }

    pub(super) fn formation_enters_enemy_zoc(&self, uid: u32, pos: Pos) -> bool {
        let Some(index) = self.map.tiles.index_of(pos) else {
            return false;
        };
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        let tables = zoc_tables(&self.rules);
        let names = ZocNames::get();
        let mover = (!self.unit_ignores_zoc_ref(unit, tables)).then(|| self.zoc_mover(unit));
        if mover.is_some_and(|m| self.in_enemy_zoc_at_with(m, index, tables, names)) {
            return true;
        }
        self.passengers(unit)
            .find(|peer| !self.unit_ignores_zoc_ref(peer, tables))
            .map(|peer| self.zoc_mover(peer))
            .filter(|other| Some(*other) != mover)
            .is_some_and(|peer| self.in_enemy_zoc_at_with(peer, index, tables, names))
    }

    /// A unit that can open a fight keeps the Movement it has left, so it may
    /// still strike from where the zone stopped it. A unit that cannot has none
    /// left: civilians, support units, and the religious units that may not
    /// start theological combat. In 28 live games a Missionary stepping beside
    /// a rival faith's spreader read 0 Movement on arrival 428 times of 443,
    /// where an Apostle or Inquisitor kept its own 168 times of 180, and the
    /// host then refused the Missionary's Spread for want of Movement.
    pub(super) fn stop_unit_by_zoc(&mut self, uid: u32) {
        let Some(unit) = self.units.get(&uid) else {
            return;
        };
        let loses_all_movement = (zoc_tables(&self.rules)
            .unit_flags
            .get(unit.kind.id() as usize)
            .copied()
            .unwrap_or(0)
            & ZOC_U_SPENT)
            != 0;
        self.units.update_in_place(&uid, |unit| {
            unit.zoc_stopped = true;
            if loses_all_movement {
                unit.moves_left = 0.0;
            }
        });
    }

    /// Whether a zone of control on `to` would take all the Movement `uid` has
    /// left: the unit cannot open a fight ([`Self::stop_unit_by_zoc`]) and the
    /// tile is in a zone it answers to. Says nothing about whether the step is
    /// legal or what the terrain costs.
    pub(crate) fn zone_spends_all_movement_at(&self, uid: u32, to: Pos) -> bool {
        self.units.get(&uid).is_some_and(|unit| {
            zoc_tables(&self.rules)
                .unit_flags
                .get(unit.kind.id() as usize)
                .copied()
                .unwrap_or(0)
                & ZOC_U_SPENT
                != 0
        }) && self.formation_enters_enemy_zoc(uid, to)
    }

    /// Premier Season 6, “Link/unlink to bypass zone of control”. Record
    /// the exemption on arrival, while the projecting unit and terrain are
    /// known. A later declaration, new enemy or new link is no evidence.
    pub(super) fn note_escorted_zone_entry(&mut self, uid: u32) {
        if self.base_ruleset != BaseRuleset::CplPractice || !self.host_observed.is_empty() {
            return;
        }
        let u = &self.units[&uid];
        let tables = zoc_tables(&self.rules);
        let flags = tables
            .unit_flags
            .get(u.kind.id() as usize)
            .copied()
            .unwrap_or(0);
        if !u.escorted_zoc
            && flags & (ZOC_U_PASSENGER | ZOC_U_IGNORES) == ZOC_U_PASSENGER
            && self.unit_ignores_zoc_ref(u, tables)
            && self.in_enemy_zoc_for(uid, u.pos)
        {
            self.units.update_in_place(&uid, |u| u.escorted_zoc = true);
        }
    }

    pub(super) fn noncombat_action_blocked_by_zoc(&self, uid: u32) -> bool {
        self.units.get(&uid).is_some_and(|unit| {
            unit.zoc_stopped
                // A league detachment stops walking. It spends no movement
                // points and leaves otherwise legal work on this tile alone.
                && !(unit.escorted_zoc && unit.moves_left > 0.0)
                && (zoc_tables(&self.rules)
                    .unit_flags
                    .get(unit.kind.id() as usize)
                    .copied()
                    .unwrap_or(0)
                    & ZOC_U_PASSENGER)
                    != 0
        })
    }

    /// Every district whose rules data grants ZOC (the Encampment family and
    /// Oppidum in stock Civ VI) projects across both domains and across rivers
    /// until pillaged. Caller has already verified `tables.district_zoc` for
    /// `district`.
    #[inline]
    fn enemy_defensible_district_at(
        &self,
        mover: ZocMover<'_>,
        district: Name,
        tile: &Tile,
        tables: &ZocTables,
    ) -> bool {
        let Some(cid) = tile.owner_city else {
            return false;
        };
        let Some(city_owner) = self.cities.owner_of(cid) else {
            return false;
        };
        if city_owner == mover.owner || !self.zoc_mover_is_at_war(mover, city_owner) {
            return false;
        }
        let is_encampment = tables
            .district_is_encampment
            .get(district.id() as usize)
            .copied()
            .unwrap_or(false);
        if is_encampment {
            self.cities
                .get(&cid)
                .is_some_and(|city| !city.encampment_pillaged)
        } else {
            !tile.pillaged
        }
    }

    /// Is `pos` inside a military enemy zone of control for player `pid`?
    /// ZOC exists from turn one: it is not unlocked by a technology or civic.
    /// Units only project into their native domain and rivers block projection;
    /// defensible districts project into every adjacent land or water tile.
    pub fn in_enemy_zoc(&self, pid: usize, pos: Pos) -> bool {
        let war_mask = self.war_mask_cached(pid);
        let mover = ZocMover {
            owner: pid,
            religion: None,
            war_mask,
            enemy_has_cities: self.zoc_enemy_has_cities(war_mask),
        };
        self.map
            .tiles
            .index_of(pos)
            .is_some_and(|index| self.in_enemy_zoc_at(mover, index))
    }

    pub(super) fn in_enemy_zoc_for(&self, uid: u32, pos: Pos) -> bool {
        let mover = self.zoc_mover(&self.units[&uid]);
        self.map
            .tiles
            .index_of(pos)
            .is_some_and(|index| self.in_enemy_zoc_at(mover, index))
    }

    /// The flood already knows the destination's tile index. Its adjacency
    /// entries address the tile, occupancy and city arrays directly.
    #[inline]
    fn in_enemy_zoc_at(&self, mover: ZocMover<'_>, index: usize) -> bool {
        self.in_enemy_zoc_at_with(mover, index, zoc_tables(&self.rules), ZocNames::get())
    }

    /// 128-bit (`idx & 63` × `(idx >> 6) & 63`) register bloom of every tile on
    /// this board whose `tile.district` grants zone of control (`tables.district_zoc`).
    #[inline]
    fn zoc_district_bloom(&self, tables: &ZocTables) -> (u64, u64) {
        let cur_state_id = self.map.tiles.state_id();
        if cur_state_id == 0 {
            return (u64::MAX, u64::MAX);
        }
        let (last_state, last_tables, bloom_lo, bloom_hi) = ZOC_BLOOM_LAST.get();
        if last_state == cur_state_id && last_tables == tables.id {
            return (bloom_lo, bloom_hi);
        }
        self.zoc_district_bloom_slow(cur_state_id, tables)
    }

    #[cold]
    #[inline(never)]
    fn zoc_district_bloom_slow(&self, cur_state_id: u64, tables: &ZocTables) -> (u64, u64) {
        let tables_id = tables.id;
        let fast_idx = ((cur_state_id ^ tables_id.wrapping_mul(0x9E37_79B9_7F4A_7C15)) as usize)
            & (ZOC_BLOOM_FAST_SLOTS - 1);
        if let Some((bloom_lo, bloom_hi)) = ZOC_BLOOM_FAST.with(|cell| {
            let slot = cell.borrow()[fast_idx];
            (slot.0 == cur_state_id && slot.1 == tables_id).then_some((slot.2, slot.3))
        }) {
            ZOC_BLOOM_LAST.set((cur_state_id, tables_id, bloom_lo, bloom_hi));
            return (bloom_lo, bloom_hi);
        }
        let slot_ptr = Arc::as_ptr(self.map.tiles.slot_arc()) as usize;
        let tiles = self.map.tiles.values().as_slice();
        let tile_len = tiles.len();
        let (bloom_lo, bloom_hi) = ZOC_DISTRICT_BOARD_CACHE.with(|cell| {
            let mut slots = cell.borrow_mut();
            // Pass 1: exact `(tables_id, tiles_state_id)` hit across all cached views/boards.
            if let Some(pos) = slots.iter().position(|s| {
                s.tables_id == tables_id
                    && (s.tiles_state_id == cur_state_id || s.secondary_state_id == cur_state_id)
            }) {
                if pos != 0 {
                    slots[..=pos].rotate_right(1);
                }
                let slot = &slots[0];
                return (slot.bloom_lo, slot.bloom_hi);
            }
            // Pass 2: incremental delta from the shortest matching write chain
            // without overwriting another view's or ancestor branch's slot.
            let mut best_chain: Option<(usize, usize)> = None;
            for (pos, s) in slots.iter().enumerate() {
                if s.tables_id != tables_id || s.slot_ptr != slot_ptr || s.tile_len != tile_len {
                    continue;
                }
                if let Some(written) = self.map.tiles.single_writes_since_state(s.tiles_state_id) {
                    let len = written.len();
                    if len <= 256 && best_chain.is_none_or(|(_, best_len)| len < best_len) {
                        best_chain = Some((pos, len));
                        if len <= 1 {
                            break;
                        }
                    }
                }
            }
            if let Some((pos, _)) = best_chain {
                let parent_state_id = slots[pos].tiles_state_id;
                if let Some(written) = self.map.tiles.single_writes_since_state(parent_state_id) {
                    let mut changed = false;
                    {
                        let existing = &slots[pos].indices;
                        for &(_, _, pos_opt) in written {
                            let Some(wi) = pos_opt.and_then(|p| self.map.tiles.index_of(p)) else {
                                continue;
                            };
                            let has_zoc = tiles[wi].district.is_some_and(|d| {
                                tables
                                    .district_zoc
                                    .get(d.id() as usize)
                                    .copied()
                                    .unwrap_or(false)
                            });
                            if has_zoc != existing.contains(&wi) {
                                changed = true;
                                break;
                            }
                        }
                    }
                    if !changed {
                        let slot = &mut slots[pos];
                        slot.secondary_state_id = slot.tiles_state_id;
                        slot.tiles_state_id = cur_state_id;
                        let res = (slot.bloom_lo, slot.bloom_hi);
                        if pos != 0 {
                            slots[..=pos].rotate_right(1);
                        }
                        return res;
                    }
                    let mut indices = slots[pos].indices.clone();
                    for &(_, _, pos_opt) in written {
                        let Some(wi) = pos_opt.and_then(|p| self.map.tiles.index_of(p)) else {
                            continue;
                        };
                        let has_zoc = tiles[wi].district.is_some_and(|d| {
                            tables
                                .district_zoc
                                .get(d.id() as usize)
                                .copied()
                                .unwrap_or(false)
                        });
                        if has_zoc {
                            if !indices.contains(&wi) {
                                indices.push(wi);
                            }
                        } else if let Some(at) = indices.iter().position(|&idx| idx == wi) {
                            indices.swap_remove(at);
                        }
                    }
                    let mut bloom_lo = 0u64;
                    let mut bloom_hi = 0u64;
                    for &idx in &indices {
                        bloom_lo |= 1u64 << (idx & 63);
                        bloom_hi |= 1u64 << ((idx >> 6) & 63);
                    }
                    if slots.len() >= ZOC_DISTRICT_BOARD_CACHE_CAP {
                        slots.pop();
                    }
                    slots.insert(
                        0,
                        ZocDistrictBoardSlot {
                            tables_id,
                            slot_ptr,
                            tile_len,
                            tiles_state_id: cur_state_id,
                            secondary_state_id: 0,
                            bloom_lo,
                            bloom_hi,
                            indices,
                        },
                    );
                    return (bloom_lo, bloom_hi);
                }
            }
            let mut indices = Vec::new();
            let mut bloom_lo = 0u64;
            let mut bloom_hi = 0u64;
            for (i, t) in tiles.iter().enumerate() {
                if t.district.is_some_and(|d| {
                    tables
                        .district_zoc
                        .get(d.id() as usize)
                        .copied()
                        .unwrap_or(false)
                }) {
                    indices.push(i);
                    bloom_lo |= 1u64 << (i & 63);
                    bloom_hi |= 1u64 << ((i >> 6) & 63);
                }
            }
            if slots.len() >= ZOC_DISTRICT_BOARD_CACHE_CAP {
                slots.pop();
            }
            slots.insert(
                0,
                ZocDistrictBoardSlot {
                    tables_id,
                    slot_ptr,
                    tile_len,
                    tiles_state_id: cur_state_id,
                    secondary_state_id: 0,
                    bloom_lo,
                    bloom_hi,
                    indices,
                },
            );
            (bloom_lo, bloom_hi)
        });
        ZOC_BLOOM_FAST.with(|cell| {
            cell.borrow_mut()[fast_idx] = (cur_state_id, tables_id, bloom_lo, bloom_hi);
        });
        ZOC_BLOOM_LAST.set((cur_state_id, tables_id, bloom_lo, bloom_hi));
        (bloom_lo, bloom_hi)
    }

    fn in_enemy_zoc_at_with(
        &self,
        mover: ZocMover<'_>,
        index: usize,
        tables: &ZocTables,
        names: &ZocNames,
    ) -> bool {
        if mover.religion.is_none() && mover.war_mask == Some(0) {
            return false;
        }
        // Single-tile queries inspect at most 6 neighbors: reuse the 3-instruction
        // last-hit bloom when warm, and otherwise read `tiles[n].district` directly
        // rather than scanning 3,400 tiles to populate a whole-board bloom table.
        let (bloom_lo, bloom_hi) = if mover.enemy_has_cities {
            let cur_state_id = self.map.tiles.state_id();
            if cur_state_id == 0 {
                (u64::MAX, u64::MAX)
            } else {
                let (last_state, last_tables, bloom_lo, bloom_hi) = ZOC_BLOOM_LAST.get();
                if last_state == cur_state_id && last_tables == tables.id {
                    (bloom_lo, bloom_hi)
                } else {
                    (u64::MAX, u64::MAX)
                }
            }
        } else {
            (0, 0)
        };
        self.in_enemy_zoc_at_resolved(mover, index, tables, names, bloom_lo, bloom_hi)
    }

    #[cold]
    #[inline(never)]
    fn enemy_city_or_district_zoc_at(
        &self,
        mover: ZocMover<'_>,
        n: usize,
        city_slot: Option<&u32>,
        tiles: &[Tile],
        tables: &ZocTables,
    ) -> bool {
        if pos_map::CityIndex::names_a_city(city_slot) {
            let cid = *city_slot.unwrap();
            return self
                .cities
                .owner_of(cid)
                .is_some_and(|owner| match mover.war_mask {
                    Some(mask) => (mask & (1u64 << owner)) != 0,
                    None => owner != mover.owner && self.is_at_war(mover.owner, owner),
                });
        }
        let tile = &tiles[n];
        if let Some(district) = tile.district {
            if tables
                .district_zoc
                .get(district.id() as usize)
                .copied()
                .unwrap_or(false)
                && self.enemy_defensible_district_at(mover, district, tile, tables)
            {
                return true;
            }
        }
        false
    }

    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn in_enemy_zoc_at_unmasked(
        &self,
        mover: ZocMover<'_>,
        index: usize,
        neighbors: &[u32],
        tiles: &[Tile],
        city_slots: &[u32],
        tables: &ZocTables,
        gdr: Name,
        district_bloom_lo: u64,
        district_bloom_hi: u64,
    ) -> bool {
        let mut target_water: Option<bool> = None;
        let check_districts = district_bloom_lo != 0;
        for &n in neighbors {
            let n = n as usize;
            let occupants = self.occ.get_index(n);
            if !occupants.is_empty() {
                for oid in occupants {
                    let other = &self.units[oid];
                    if other.owner == mover.owner || !self.is_at_war(mover.owner, other.owner) {
                        continue;
                    }
                    let uf = tables
                        .unit_flags
                        .get(other.kind.id() as usize)
                        .copied()
                        .unwrap_or(0);
                    if (uf & ZOC_U_EXERTS) == 0 && other.promotions.is_empty() {
                        continue;
                    }
                    let water = *target_water.get_or_insert_with(|| {
                        tables
                            .terrain_water
                            .get(tiles[index].terrain.id() as usize)
                            .copied()
                            .unwrap_or(false)
                    });
                    let other_water = uf & ZOC_U_SEA != 0;
                    if other.kind != gdr && other_water != water {
                        continue;
                    }
                    if (uf & ZOC_U_EXERTS) == 0
                        && ZocTables::promo_sum(&tables.promo_zoc, &other.promotions) <= 0.0
                    {
                        continue;
                    }
                    let crosses = !water && {
                        let tile = &tiles[n];
                        tile.river_edges != [false; 6]
                            && !tables
                                .terrain_water
                                .get(tile.terrain.id() as usize)
                                .copied()
                                .unwrap_or(false)
                            && self
                                .map
                                .direction_to(tile.pos, tiles[index].pos)
                                .is_some_and(|d| tile.river_edges[d])
                    };
                    if !crosses {
                        return true;
                    }
                }
            }
            if mover.enemy_has_cities {
                let slot = city_slots.get(n);
                if (pos_map::CityIndex::names_a_city(slot)
                    || (check_districts
                        && (district_bloom_lo & (1u64 << (n & 63))) != 0
                        && (district_bloom_hi & (1u64 << ((n >> 6) & 63))) != 0))
                    && self.enemy_city_or_district_zoc_at(mover, n, slot, tiles, tables)
                {
                    return true;
                }
            }
        }
        false
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn in_enemy_zoc_at_religious(
        &self,
        mover: ZocMover<'_>,
        religion: &str,
        index: usize,
        neighbors: &[u32],
        tiles: &[Tile],
        city_slots: &[u32],
        tables: &ZocTables,
        gdr: Name,
        district_bloom_lo: u64,
        district_bloom_hi: u64,
    ) -> bool {
        let mut target_water: Option<bool> = None;
        let check_districts = district_bloom_lo != 0;
        for &n in neighbors {
            let n = n as usize;
            let occupants = self.occ.get_index(n);
            if !occupants.is_empty() {
                for oid in occupants {
                    let other = &self.units[oid];
                    if other.owner == mover.owner {
                        continue;
                    }
                    let uf = tables
                        .unit_flags
                        .get(other.kind.id() as usize)
                        .copied()
                        .unwrap_or(0);
                    let water = *target_water.get_or_insert_with(|| {
                        tables
                            .terrain_water
                            .get(tiles[index].terrain.id() as usize)
                            .copied()
                            .unwrap_or(false)
                    });
                    let other_water = uf & ZOC_U_SEA != 0;
                    if other.kind != gdr && other_water != water {
                        continue;
                    }
                    let religious_zoc = (uf & ZOC_U_RELIGIOUS != 0)
                        && other
                            .religion
                            .as_deref()
                            .is_some_and(|faith| faith != religion);
                    let exerted = religious_zoc
                        || (((uf & ZOC_U_EXERTS != 0)
                            || ZocTables::promo_sum(&tables.promo_zoc, &other.promotions) > 0.0)
                            && self.zoc_mover_is_at_war(mover, other.owner));
                    if !exerted {
                        continue;
                    }
                    if !self.zoc_crosses_river(water, n, index, tiles, tables) {
                        return true;
                    }
                }
            }
            if mover.enemy_has_cities {
                let slot = city_slots.get(n);
                if (pos_map::CityIndex::names_a_city(slot)
                    || (check_districts
                        && (district_bloom_lo & (1u64 << (n & 63))) != 0
                        && (district_bloom_hi & (1u64 << ((n >> 6) & 63))) != 0))
                    && self.enemy_city_or_district_zoc_at(mover, n, slot, tiles, tables)
                {
                    return true;
                }
            }
        }
        false
    }

    #[inline]
    fn zoc_crosses_river(
        &self,
        target_water: bool,
        neighbor_idx: usize,
        target_idx: usize,
        tiles: &[Tile],
        tables: &ZocTables,
    ) -> bool {
        if target_water {
            return false;
        }
        let tile = &tiles[neighbor_idx];
        tile.river_edges != [false; 6]
            && self.zoc_crosses_river_slow(tile, tiles[target_idx].pos, tables)
    }

    #[cold]
    #[inline(never)]
    fn zoc_crosses_river_slow(&self, tile: &Tile, target_pos: Pos, tables: &ZocTables) -> bool {
        !tables
            .terrain_water
            .get(tile.terrain.id() as usize)
            .copied()
            .unwrap_or(false)
            && self
                .map
                .direction_to(tile.pos, target_pos)
                .is_some_and(|d| tile.river_edges[d])
    }

    #[cold]
    #[inline(never)]
    fn zoc_hostile_unit_blocks_tile(
        &self,
        other: &Unit,
        neighbor_tile: &Tile,
        target_tile: &Tile,
        tables: &ZocTables,
        gdr: Name,
        target_water: &mut Option<bool>,
    ) -> bool {
        let uf = tables
            .unit_flags
            .get(other.kind.id() as usize)
            .copied()
            .unwrap_or(0);
        if (uf & ZOC_U_EXERTS) == 0 && other.promotions.is_empty() {
            return false;
        }
        let water = *target_water.get_or_insert_with(|| {
            tables
                .terrain_water
                .get(target_tile.terrain.id() as usize)
                .copied()
                .unwrap_or(false)
        });
        let other_water = uf & ZOC_U_SEA != 0;
        if other.kind != gdr && other_water != water {
            return false;
        }
        if (uf & ZOC_U_EXERTS) == 0
            && ZocTables::promo_sum(&tables.promo_zoc, &other.promotions) <= 0.0
        {
            return false;
        }
        water
            || neighbor_tile.river_edges == [false; 6]
            || !self.zoc_crosses_river_slow(neighbor_tile, target_tile.pos, tables)
    }

    #[allow(clippy::too_many_arguments)]
    fn in_enemy_zoc_at_resolved(
        &self,
        mover: ZocMover<'_>,
        index: usize,
        tables: &ZocTables,
        names: &ZocNames,
        district_bloom_lo: u64,
        district_bloom_hi: u64,
    ) -> bool {
        if mover.religion.is_none() && mover.war_mask == Some(0) {
            return false;
        }
        let tiles = self.map.tiles.values().as_slice();
        let gdr = names.giant_death_robot;
        let city_slots = self.city_by_pos.slots().as_slice();
        let fallback_nbrs;
        let neighbors = match self.map.cached_neighbor_indices() {
            Some(adj) => adj[index].as_slice(),
            None => {
                fallback_nbrs = self.map.neighbor_indices(index);
                fallback_nbrs.as_slice()
            }
        };
        if let Some(religion) = mover.religion {
            return self.in_enemy_zoc_at_religious(
                mover,
                religion,
                index,
                neighbors,
                tiles,
                city_slots,
                tables,
                gdr,
                district_bloom_lo,
                district_bloom_hi,
            );
        }
        let Some(war_mask) = mover.war_mask else {
            return self.in_enemy_zoc_at_unmasked(
                mover,
                index,
                neighbors,
                tiles,
                city_slots,
                tables,
                gdr,
                district_bloom_lo,
                district_bloom_hi,
            );
        };
        let mut target_water: Option<bool> = None;
        let enemy_has_cities = mover.enemy_has_cities;
        let check_districts = district_bloom_lo != 0;
        let dense_city_slots = city_slots.len() >= tiles.len();
        for &n in neighbors {
            let n = n as usize;
            let occupants = self.occ.get_index(n);
            if !occupants.is_empty() {
                for oid in occupants {
                    let other = &self.units[oid];
                    // `war_mask` always clears `mover.owner`'s own bit, so a
                    // single bit-test rejects own units and non-hostiles alike
                    // before spilling into the cold hostile-unit helper.
                    if (war_mask & (1u64 << other.owner)) == 0 {
                        continue;
                    }
                    if self.zoc_hostile_unit_blocks_tile(
                        other,
                        &tiles[n],
                        &tiles[index],
                        tables,
                        gdr,
                        &mut target_water,
                    ) {
                        return true;
                    }
                }
            }
            if enemy_has_cities {
                let slot = if dense_city_slots {
                    Some(&city_slots[n])
                } else {
                    city_slots.get(n)
                };
                if (pos_map::CityIndex::names_a_city(slot)
                    || (check_districts
                        && (district_bloom_lo & (1u64 << (n & 63))) != 0
                        && (district_bloom_hi & (1u64 << ((n >> 6) & 63))) != 0))
                    && self.enemy_city_or_district_zoc_at(mover, n, slot, tiles, tables)
                {
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
