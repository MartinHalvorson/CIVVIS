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

use std::cell::RefCell;
use std::sync::{Arc, OnceLock, Weak};

use super::*;

const ZOC_U_SEA: u8 = 1;
const ZOC_U_RELIGIOUS: u8 = 2;
const ZOC_U_EXERTS: u8 = 4;

struct ZocTables {
    owner: Weak<Rules>,
    terrain_water: Vec<bool>,
    unit_flags: Vec<u8>,
    district_zoc: Vec<bool>,
}

impl ZocTables {
    fn matches(&self, rules: &Arc<Rules>) -> bool {
        self.owner.strong_count() > 0 && std::ptr::eq(self.owner.as_ptr(), Arc::as_ptr(rules))
    }

    fn build(rules: &Arc<Rules>) -> Self {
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
            if f != 0 {
                let id = name.id() as usize;
                if id >= unit_flags.len() {
                    unit_flags.resize(id + 1, 0);
                }
                unit_flags[id] = f;
            }
        }
        let mut district_zoc = Vec::new();
        for (&name, spec) in &rules.districts {
            if spec.effects.get("zone_of_control").copied().unwrap_or(0.0) > 0.0 {
                let id = name.id() as usize;
                if id >= district_zoc.len() {
                    district_zoc.resize(id + 1, false);
                }
                district_zoc[id] = true;
            }
        }
        Self {
            owner: Arc::downgrade(rules),
            terrain_water,
            unit_flags,
            district_zoc,
        }
    }
}

thread_local! {
    static ZOC_TABLES: RefCell<Option<ZocTables>> = const { RefCell::new(None) };
}

#[inline]
fn with_zoc_tables<R>(rules: &Arc<Rules>, f: impl FnOnce(&ZocTables) -> R) -> R {
    ZOC_TABLES.with(|cell| {
        let mut slot = cell.borrow_mut();
        if !slot.as_ref().is_some_and(|cached| cached.matches(rules)) {
            *slot = Some(ZocTables::build(rules));
        }
        f(slot.as_ref().unwrap())
    })
}

struct ZocNames {
    escort_mobility: Name,
    zone_of_control: Name,
    giant_death_robot: Name,
    viking_longship: Name,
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
            viking_longship: crate::name!("viking_longship"),
            encampment: crate::name!("encampment"),
        })
    }
}

impl Game {
    pub(super) fn unit_shares_escort_movement(&self, unit: &Unit) -> bool {
        let escort_mobility = ZocNames::get().escort_mobility;
        (!unit.promotions.is_empty() && self.promotion_effect(unit, escort_mobility) > 0.0)
            || self.rules.units[unit.kind]
                .effects
                .get_name(escort_mobility)
                .unwrap_or(0.0)
                > 0.0
    }

    #[inline]
    pub(crate) fn exerts_zoc(&self, u: &Unit) -> bool {
        let spec = &self.rules.units[u.kind];
        // Embarkation does not remove a land unit's ZOC. Its native domain
        // still limits projection to land tiles, which is handled by the
        // caller when comparing the target tile's domain.
        spec.zone_of_control
            || (!u.promotions.is_empty()
                && self.promotion_effect(u, ZocNames::get().zone_of_control) > 0.0)
    }

    /// Cavalry, Naval Raiders, the Viking Longship, and air units ignore
    /// incoming ZOC. Civilian/support passengers inherit that ability from
    /// an escort, matching linked-formation behavior in Civ VI.
    pub(crate) fn unit_ignores_zoc(&self, uid: u32) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return false;
        };
        let longship = ZocNames::get().viking_longship;
        let spec = &self.rules.units[unit.kind];
        let innate = spec.cavalry
            || spec.promotion_class == "naval_raider"
            || spec.domain.as_deref() == Some("air")
            || unit.kind == longship;
        if innate {
            return true;
        }
        if !matches!(spec.class.as_str(), "civilian" | "support") {
            return false;
        }
        unit.linked_to
            .and_then(|peer| self.units.get(&peer))
            .is_some_and(|peer| {
                let peer_spec = &self.rules.units[peer.kind];
                peer_spec.cavalry
                    || peer_spec.promotion_class == "naval_raider"
                    || peer_spec.domain.as_deref() == Some("air")
                    || peer.kind == longship
            })
    }

    fn formation_zoc_stopped(&self, uid: u32) -> bool {
        let Some(unit) = self.units.get(&uid) else {
            return true;
        };
        unit.zoc_stopped
            || (self.is_linked_leader(uid)
                && unit
                    .linked_to
                    .and_then(|peer| self.units.get(&peer))
                    .is_some_and(|peer| peer.zoc_stopped))
    }

    pub(super) fn formation_movement_locked_by_zoc(&self, uid: u32) -> bool {
        if self.formation_zoc_stopped(uid) {
            return true;
        }
        self.action_locked_by_zoc(uid)
            || (self.is_linked_leader(uid)
                && self.units[&uid]
                    .linked_to
                    .is_some_and(|peer| self.action_locked_by_zoc(peer)))
    }

    /// The half of [`Self::formation_movement_locked_by_zoc`] one unit can
    /// answer for itself: it began the turn in a zone of control, has acted
    /// there without moving, and is still inside one.
    fn action_locked_by_zoc(&self, id: u32) -> bool {
        self.units.get(&id).is_some_and(|unit| {
            unit.started_turn_in_zoc
                && unit.acted
                && !unit.moved
                && !self.unit_ignores_zoc(id)
                && self.in_enemy_zoc_for(id, unit.pos)
        })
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
        self.is_linked_leader(uid)
            && unit.linked_to.is_some_and(|peer| {
                self.units.get(&peer).is_some_and(|peer| peer.zoc_stopped)
                    || self.action_locked_by_zoc(peer)
            })
    }

    /// Which units of a formation a tile has to be tested against, decided
    /// without naming one. See [`ZocTest`].
    pub(super) fn formation_zoc_test(&self, uid: u32) -> ZocTest<'_> {
        let subject = |id| {
            self.units
                .get(&id)
                .filter(|_| !self.unit_ignores_zoc(id))
                .map(|u| self.zoc_mover(u))
        };
        let mover = subject(uid);
        let peer = self
            .units
            .get(&uid)
            .filter(|_| self.is_linked_leader(uid))
            .and_then(|unit| unit.linked_to)
            .and_then(subject);
        ZocTest {
            mover,
            // Two ordinary escorts of one owner ask exactly the same question.
            peer: peer.filter(|other| Some(*other) != mover),
        }
    }

    fn zoc_mover<'a>(&self, unit: &'a Unit) -> ZocMover<'a> {
        ZocMover {
            owner: unit.owner,
            religion: unit
                .religion
                .as_deref()
                .filter(|_| self.rules.units[unit.kind].class == "religious"),
        }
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
            .is_some_and(|mover| self.in_enemy_zoc_at(mover, index))
            || test
                .peer
                .is_some_and(|peer| self.in_enemy_zoc_at(peer, index))
    }

    pub(super) fn formation_enters_enemy_zoc(&self, uid: u32, pos: Pos) -> bool {
        self.enters_enemy_zoc(&self.formation_zoc_test(uid), pos)
    }

    pub(super) fn stop_unit_by_zoc(&mut self, uid: u32) {
        let Some(unit) = self.units.get(&uid) else {
            return;
        };
        let loses_all_movement = matches!(
            self.rules.units[unit.kind].class.as_str(),
            "civilian" | "support"
        );
        let unit = self.units.get_mut(&uid).unwrap();
        unit.zoc_stopped = true;
        if loses_all_movement {
            unit.moves_left = 0.0;
        }
    }

    pub(super) fn noncombat_action_blocked_by_zoc(&self, uid: u32) -> bool {
        self.units.get(&uid).is_some_and(|unit| {
            unit.zoc_stopped
                && matches!(
                    self.rules.units[unit.kind].class.as_str(),
                    "civilian" | "support"
                )
        })
    }

    /// City Centers and every district whose rules data grants ZOC (the
    /// Encampment family and Oppidum in stock Civ VI) project across both
    /// domains and across rivers until pillaged. Short-circuit on owner and war
    /// status before probing district rules so own and peaceful districts skip
    /// the spec lookup.
    fn enemy_defensible_district_at(&self, mover_owner: usize, index: usize, tile: &Tile) -> bool {
        if let Some(cid) = self.city_by_pos.get_index(index) {
            return self.cities.get(&cid).is_some_and(|city| {
                city.owner != mover_owner && self.is_at_war(mover_owner, city.owner)
            });
        }
        let Some(district) = tile.district else {
            return false;
        };
        let Some(cid) = tile.owner_city else {
            return false;
        };
        let Some(city) = self.cities.get(&cid) else {
            return false;
        };
        if city.owner == mover_owner || !self.is_at_war(mover_owner, city.owner) {
            return false;
        }
        let names = ZocNames::get();
        let has_zoc = self
            .rules
            .districts
            .get_interned(district)
            .is_some_and(|spec| spec.effects.get("zone_of_control").copied().unwrap_or(0.0) > 0.0);
        if !has_zoc {
            return false;
        }
        let pillaged = if self.district_is_family(district, names.encampment) {
            city.encampment_pillaged
        } else {
            tile.pillaged
        };
        !pillaged
    }

    /// Is `pos` inside a military enemy zone of control for player `pid`?
    /// ZOC exists from turn one: it is not unlocked by a technology or civic.
    /// Units only project into their native domain and rivers block projection;
    /// defensible districts project into every adjacent land or water tile.
    pub fn in_enemy_zoc(&self, pid: usize, pos: Pos) -> bool {
        let mover = ZocMover {
            owner: pid,
            religion: None,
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
    fn in_enemy_zoc_at(&self, mover: ZocMover<'_>, index: usize) -> bool {
        let tiles = self.map.tiles.values().as_slice();
        let target = &tiles[index];
        let names = ZocNames::get();
        let gdr = names.giant_death_robot;
        let zoc_eff = names.zone_of_control;
        let city_slots = self.city_by_pos.slots().as_slice();
        with_zoc_tables(&self.rules, |tables| {
            let water = tables
                .terrain_water
                .get(target.terrain.id() as usize)
                .copied()
                .unwrap_or(false);
            for &n in self.map.neighbor_indices(index).as_slice() {
                let n = n as usize;
                let tile = &tiles[n];
                let occupants = self.occ.get_index(n);
                if !occupants.is_empty() {
                    for oid in occupants {
                        let other = &self.units[oid];
                        if other.owner == mover.owner {
                            continue;
                        }
                        if mover.religion.is_none() && !self.is_at_war(mover.owner, other.owner) {
                            continue;
                        }
                        let uf = tables
                            .unit_flags
                            .get(other.kind.id() as usize)
                            .copied()
                            .unwrap_or(0);
                        let other_water = uf & ZOC_U_SEA != 0;
                        if other.kind != gdr && other_water != water {
                            continue;
                        }
                        let exerted = if let Some(religion) = mover.religion {
                            let religious_zoc = (uf & ZOC_U_RELIGIOUS != 0)
                                && other
                                    .religion
                                    .as_deref()
                                    .is_some_and(|faith| faith != religion);
                            religious_zoc
                                || (((uf & ZOC_U_EXERTS != 0)
                                    || (!other.promotions.is_empty()
                                        && self.promotion_effect(other, zoc_eff) > 0.0))
                                    && self.is_at_war(mover.owner, other.owner))
                        } else {
                            (uf & ZOC_U_EXERTS != 0)
                                || (!other.promotions.is_empty()
                                    && self.promotion_effect(other, zoc_eff) > 0.0)
                        };
                        if !exerted {
                            continue;
                        }
                        let crosses = tile.river_edges != [false; 6]
                            && !water
                            && !tables
                                .terrain_water
                                .get(tile.terrain.id() as usize)
                                .copied()
                                .unwrap_or(false)
                            && self
                                .map
                                .direction_to(tile.pos, target.pos)
                                .is_some_and(|d| tile.river_edges[d]);
                        if !crosses {
                            return true;
                        }
                    }
                }
                let maybe_defensible = pos_map::CityIndex::names_a_city(city_slots.get(n))
                    || tile.district.is_some_and(|d| {
                        tables
                            .district_zoc
                            .get(d.id() as usize)
                            .copied()
                            .unwrap_or(false)
                    });
                if maybe_defensible && self.enemy_defensible_district_at(mover.owner, n, tile) {
                    return true;
                }
            }
            false
        })
    }
}

#[cfg(test)]
mod tests;
