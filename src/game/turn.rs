//! The turn: what happens to every player and city as a turn begins.
//!
//! `begin_turn`, which advances each player through the new turn;
//! `process_city` and `process_city_with_upkeep`, which run one city's
//! turn (growth, production, culture, borders) and the upkeep it owes;
//! modernizing a city's queued units when a better unit unlocks
//! (`modernize_unit_queue`); and the damage nuclear fallout does to units
//! standing in it (`irradiate_units`). The helpers `begin_turn` calls for
//! arena mode, exoplanets, tourism, spies and religious pressure stay with
//! their own families.
//!
//! Moved verbatim out of the main `impl Game` block in `game.rs`
//! (2026-11-05). Methods the rest of `game` calls are `pub(super)`; public
//! methods stay public; the code is otherwise unchanged.

use super::*;

/// Points of wall one point of Production mends, at every game speed: the
/// `COMBAT_HEAL_CITY_OUTER_DEFENSES` row of `GlobalParameters`.
pub(super) const WALL_MENDED_PER_PRODUCTION: f64 = 10.0;

pub(crate) struct TurnUnitLandMilitary {
    flags: Vec<bool>,
}

impl TurnUnitLandMilitary {
    fn build(rules: &Rules) -> Self {
        let mut max_id = 0usize;
        for &name in rules.units.keys() {
            max_id = max_id.max(name.id() as usize + 1);
        }
        let mut flags = vec![false; max_id];
        for (&name, spec) in &rules.units {
            flags[name.id() as usize] =
                spec.class == "military" && spec.domain.as_deref() != Some("sea");
        }
        Self { flags }
    }

    #[inline]
    fn is_land_military(&self, rules: &Rules, kind: Name) -> bool {
        self.flags
            .get(kind.id() as usize)
            .copied()
            .unwrap_or_else(|| {
                let spec = &rules.units[kind];
                spec.class == "military" && spec.domain.as_deref() != Some("sea")
            })
    }
}

#[inline]
fn with_turn_unit_land_military<R>(rules: &Rules, f: impl FnOnce(&TurnUnitLandMilitary) -> R) -> R {
    let table = rules
        .turn_unit_land_military
        .get_or_init(|| TurnUnitLandMilitary::build(rules));
    f(table)
}

/// Empire-wide `QueryCache` maps carried across consecutive cities inside
/// `begin_turn` whenever the previous city only banked food/production/culture
/// without changing population, buildings, districts, wonders, borders, tiles,
/// units, or player state. Moved in and out with O(1) `std::mem::swap` (zero
/// cloning, zero speculative precomputation of other cities' yields).
#[derive(Default)]
struct BeginTurnCityMemo {
    valid: bool,
    lux_alloc: crate::fast_map::FastMap<usize, BTreeMap<u32, i64>>,
    lux_names: crate::fast_map::FastMap<usize, BTreeSet<Name>>,
    national_parks: NationalParksByPlayer,
    regional_slots: RegionalSlotsByPlayer,
    powered: crate::fast_map::FastMap<u32, bool>,
    regional: crate::fast_map::FastMap<u32, (Yields, f64)>,
    amenities: crate::fast_map::FastMap<u32, i64>,
    wonder_effects: WonderEffectsByPlayer,
    tree_effects: crate::fast_map::FastMap<(usize, u32), f64>,
    housed_works: HousedWorksByPlayer,
    housed_pieces: HousedPiecesByPlayer,
    appeal: crate::fast_map::FastMap<Pos, i32>,
    suzerain: crate::fast_map::FastMap<usize, Option<usize>>,
}

impl BeginTurnCityMemo {
    #[inline]
    fn invalidate(&mut self) {
        if !self.valid {
            return;
        }
        self.valid = false;
        self.lux_alloc.clear();
        self.lux_names.clear();
        self.national_parks.clear();
        self.regional_slots.clear();
        self.powered.clear();
        self.regional.clear();
        self.amenities.clear();
        self.wonder_effects.clear();
        self.tree_effects.clear();
        self.housed_works.clear();
        self.housed_pieces.clear();
        self.appeal.clear();
        self.suzerain.clear();
    }

    fn swap_with(&mut self, memo: &QueryCache) {
        if let Some(map) = memo.lux_alloc.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.lux_alloc);
        }
        if let Some(map) = memo.lux_names.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.lux_names);
        }
        if let Some(map) = memo.national_parks.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.national_parks);
        }
        if let Some(map) = memo.regional_slots.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.regional_slots);
        }
        if let Some(map) = memo.powered.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.powered);
        }
        if let Some(map) = memo.regional.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.regional);
        }
        if let Some(map) = memo.amenities.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.amenities);
        }
        if let Some(map) = memo.wonder_effects.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.wonder_effects);
        }
        if let Some(map) = memo.tree_effects.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.tree_effects);
        }
        if let Some(map) = memo.housed_works.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.housed_works);
        }
        if let Some(map) = memo.housed_pieces.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.housed_pieces);
        }
        if let Some(map) = memo.appeal.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.appeal);
        }
        if let Some(map) = memo.suzerain.borrow_mut().as_mut() {
            std::mem::swap(map, &mut self.suzerain);
        }
    }
}

#[derive(Clone, Copy)]
struct UnitResetUpdate {
    uid: u32,
    moves: f64,
    attacks: i32,
    heal: i32,
    tile_fortification: i32,
    land_military: bool,
    acted: bool,
    started_in_zoc: bool,
}

thread_local! {
    static UNIT_RESET_SCRATCH: std::cell::RefCell<Vec<UnitResetUpdate>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static CITY_TURN_MEMO_SCRATCH: std::cell::RefCell<BeginTurnCityMemo> =
        std::cell::RefCell::new(BeginTurnCityMemo::default());
}

impl Game {
    /// Bleed every one of `pid`'s units that is standing in fallout.
    ///
    /// A blast that only zeroed a tile's yields would deny nothing: the crater
    /// is the last place a defender would want to stand and exactly the place
    /// it could stand for free. Charged at the start of the owner's turn, so a
    /// unit that walks in and out inside one turn pays nothing and one that
    /// holds the ground pays every turn it holds it. Fatalities go through the
    /// same removal path as any other death, so a unit killed by fallout is
    /// counted, logged and unlinked like one killed in battle.
    #[inline(never)]
    pub(super) fn irradiate_units(&mut self, pid: usize) {
        if self.map_max_fallout_until() <= self.turn {
            return;
        }
        let mut affected = Vec::new();
        let tiles_slice = self.map.tiles.values().as_slice();
        let turn = self.turn;
        self.units.with_owner_ids(pid, |ids| {
            for &uid in ids {
                let unit = &self.units[&uid];
                let irradiated = match self.map.tiles.index_of(unit.pos) {
                    Some(idx) => tiles_slice[idx].fallout_until > turn,
                    None => false,
                };
                if irradiated {
                    affected.push(uid);
                }
            }
        });
        if affected.is_empty() {
            return;
        }
        let stood = self.owners_of(&affected);
        for uid in affected {
            let Some(unit) = self.units.get(&uid) else {
                continue;
            };
            if !self.fallout_at(unit.pos) {
                continue;
            }
            let position = unit.pos;
            let hp = unit.hp - self.fallout_damage(unit);
            if hp <= 0 {
                let kind = pretty(&self.units[&uid].kind);
                self.remove_unit(uid);
                self.note_important(
                    pid,
                    "Nuclear",
                    format!("lost a {kind} to nuclear fallout"),
                    Some(position),
                );
            } else {
                self.units.update_in_place(&uid, |u| u.hp = hp);
            }
        }
        self.lost_among(stood);
    }

    /// The Movement a policy adds for the land a unit starts its turn on. A
    /// city-state counts as home for its suzerain: with the Logistics card held,
    /// units starting there had the extra point 1,141 times in 24 live games,
    /// and 0 of 3,501 did on a rival's land at peace.
    #[inline]
    fn start_territory_movement(&self, pid: usize, tile: &Tile, friendly: f64, enemy: f64) -> f64 {
        match tile.owner_city.and_then(|city| self.cities.get(&city)) {
            Some(city)
                if city.owner == pid
                    || (self.players[city.owner].is_minor
                        && self.suzerain_of(city.owner) == Some(pid)) =>
            {
                friendly
            }
            Some(_) => enemy,
            None => 0.0,
        }
    }

    /// The engine's own full Movement for a unit that starts its turn where it
    /// stands, ignoring any host reading: what `live_divergence` scores against
    /// the game's. The unit's own, as the game reports it, though a slower one
    /// is linked to it.
    pub fn unit_turn_moves_model(&self, uid: u32) -> f64 {
        let unit = &self.units[&uid];
        let policy = |effect| self.policy_effect(unit.owner, effect);
        self.unit_base_max_moves_for(unit, unit.pos)
            + self.start_territory_movement(
                unit.owner,
                &self.map.tiles[&unit.pos],
                policy(crate::name!("friendly_start_movement")),
                policy(crate::name!("enemy_start_movement")),
            )
    }

    #[inline(never)]
    pub(super) fn reset_player_units_for_turn(&mut self, pid: usize) {
        let mut updates = UNIT_RESET_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
        updates.clear();
        {
            let _memo = self.movement_query_memo();
            let player = &self.players[pid];
            let has_policy_sources = !player.policies.is_empty()
                || !player.attached_modifiers.is_empty()
                || self.query_memo.policy_reads_on.get();
            let (friendly_start_bonus, enemy_start_bonus) = if has_policy_sources {
                (
                    self.policy_effect(pid, crate::name!("friendly_start_movement")),
                    self.policy_effect(pid, crate::name!("enemy_start_movement")),
                )
            } else {
                (0.0, 0.0)
            };
            let heal_after_attack_name = crate::name!("heal_after_attack");
            let heal_on_patrol_name = crate::name!("heal_on_patrol");
            let war_mask = self.war_mask_cached(pid);
            let at_war_with_any = match war_mask {
                Some(mask) => mask != 0,
                None => {
                    (0..self.players.len()).any(|other| other != pid && self.is_at_war(pid, other))
                }
            };
            let enemy_has_cities = self.zoc_enemy_has_cities_for_mask(war_mask);
            let map_tiles = self.map.tiles.values().as_slice();
            let mov_tables = self.movement_tables();
            with_turn_unit_land_military(&self.rules, |land_mil_table| {
                self.units.with_owner_ids(pid, |turn_unit_ids| {
                    for &uid in turn_unit_ids {
                        let u = &self.units[&uid];
                        let pos_index = self.map.tiles.index_of(u.pos);
                        let pos_tile = pos_index.map(|i| &map_tiles[i]);
                        let territory_bonus =
                            if friendly_start_bonus == 0.0 && enemy_start_bonus == 0.0 {
                                0.0
                            } else {
                                self.start_territory_movement(
                                    pid,
                                    pos_tile.unwrap_or_else(|| &self.map.tiles[&u.pos]),
                                    friendly_start_bonus,
                                    enemy_start_bonus,
                                )
                            };
                        let moves = self.unit_max_moves_for(u) + territory_bonus;
                        let attacks = if u.promotions.is_empty() {
                            1
                        } else {
                            self.unit_max_attacks(uid)
                        };
                        let acted = u.acted;
                        let heal = if u.hp < 100
                            && (!acted
                                || (u.attacks_left < attacks
                                    && self.promotion_effect(u, heal_after_attack_name) > 0.0)
                                || (u.air_patrol
                                    && self.promotion_effect(u, heal_on_patrol_name) > 0.0)
                                // `MAMLUK_HEAL_EVERY_MOVE`.
                                || self.rules.units[u.kind]
                                    .effects
                                    .get_name(crate::name!("heal_after_action"))
                                    .unwrap_or(0.0)
                                    > 0.0
                                || self.rests_on_a_pa(u, pos_tile))
                        {
                            self.unit_heal_rate(uid)
                        } else {
                            0
                        };
                        let tile_fortification =
                            pos_tile.map_or(0, |tile| units::tile_fortification(&self.rules, tile));
                        let land_military = if u.fortified || !acted {
                            land_mil_table.is_land_military(&self.rules, u.kind)
                                && !((u.host_embarked.is_some()
                                    || pos_tile.is_some_and(|tile| mov_tables.is_water(tile)))
                                    && self.is_embarked(u))
                        } else {
                            false
                        };
                        // Snapshot ZOC for the new turn: none of the per-turn
                        // fields updated below affect enemy ZOC projection onto
                        // `u`, so computing it inside the active QueryMemo
                        // avoids a second pass and keeps `war_mask` hot.
                        let started_in_zoc = if !at_war_with_any && u.religion.is_none() {
                            false
                        } else if let Some(idx) = pos_index {
                            self.unit_in_enemy_zoc_with_war_mask(u, idx, war_mask, enemy_has_cities)
                        } else {
                            false
                        };
                        let new_hp = (u.hp + heal).min(100);
                        let mut new_fortify = if land_military && (u.fortified || !acted) {
                            (u.fortify_turns + 1).min(2)
                        } else if acted {
                            0
                        } else {
                            u.fortify_turns
                        };
                        new_fortify = new_fortify.max(tile_fortification);
                        if u.moves_left.to_bits() == moves.to_bits()
                            && u.attacks_left == attacks
                            && !u.moved
                            && !u.zoc_stopped
                            && u.started_turn_in_zoc == started_in_zoc
                            && u.hp == new_hp
                            && u.fortify_turns == new_fortify
                            && !u.acted
                        {
                            continue;
                        }
                        updates.push(UnitResetUpdate {
                            uid,
                            moves,
                            attacks,
                            heal,
                            tile_fortification,
                            land_military,
                            acted,
                            started_in_zoc,
                        });
                    }
                });
            });
        }
        for &upd in &updates {
            self.units.update_in_place(&upd.uid, |u| {
                u.moves_left = upd.moves;
                u.attacks_left = upd.attacks;
                u.moved = false;
                u.zoc_stopped = false;
                u.started_turn_in_zoc = upd.started_in_zoc;
                u.hp = (u.hp + upd.heal).min(100);
                if upd.land_military && (u.fortified || !upd.acted) {
                    u.fortify_turns = (u.fortify_turns + 1).min(2);
                } else if upd.acted {
                    u.fortify_turns = 0;
                }
                u.fortify_turns = u.fortify_turns.max(upd.tile_fortification);
                u.acted = false;
            });
        }
        updates.clear();
        UNIT_RESET_SCRATCH.with(|cell| {
            let mut slot = cell.borrow_mut();
            if updates.capacity() > slot.capacity() {
                *slot = updates;
            }
        });
    }

    #[inline(never)]
    fn process_player_cities_for_turn(
        &mut self,
        pid: usize,
        turn_city_ids: &[u32],
    ) -> (Yields, f64) {
        let mut totals = Yields::default();
        let city_count = turn_city_ids.len();
        let mut single_upkeep = 0.0;
        let mut stack_upkeeps = [0.0f64; 32];
        let mut heap_upkeeps = if city_count > stack_upkeeps.len() {
            vec![0.0; city_count]
        } else {
            Vec::new()
        };
        let mut city_memo = if city_count >= 2 {
            let mut m = CITY_TURN_MEMO_SCRATCH.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
            m.invalidate();
            Some(m)
        } else {
            None
        };
        for (slot, cid) in turn_city_ids.iter().copied().enumerate() {
            let (ys, city_upkeep, upkeep_updates) =
                self.process_city_with_upkeep_with_memo(pid, cid, city_memo.as_mut());
            totals.science += ys.science;
            totals.culture += ys.culture;
            totals.gold += ys.gold;
            totals.faith += ys.faith;
            totals.production += ys.production;
            if city_count < 2 {
                single_upkeep = city_upkeep;
                for (changed_city, upkeep) in upkeep_updates {
                    if changed_city == cid {
                        single_upkeep = upkeep;
                    }
                }
            } else {
                let upkeeps: &mut [f64] = if heap_upkeeps.is_empty() {
                    &mut stack_upkeeps[..city_count]
                } else {
                    heap_upkeeps.as_mut_slice()
                };
                upkeeps[slot] = city_upkeep;
                if !upkeep_updates.is_empty() {
                    let processed = &turn_city_ids[..=slot];
                    for (changed_city, upkeep) in upkeep_updates {
                        // A city not reached yet will derive its post-wonder
                        // answer when its own turn runs. Only an earlier city
                        // needs a correction in the reduction ledger.
                        if let Ok(idx) = processed.binary_search(&changed_city) {
                            upkeeps[idx] = upkeep;
                        }
                    }
                }
            }
        }
        let infrastructure_upkeep_total = if city_count < 2 {
            single_upkeep
        } else if heap_upkeeps.is_empty() {
            stack_upkeeps[..city_count].iter().copied().sum::<f64>()
        } else {
            heap_upkeeps.iter().copied().sum::<f64>()
        };
        if let Some(mut m) = city_memo {
            m.invalidate();
            CITY_TURN_MEMO_SCRATCH.with(|cell| {
                *cell.borrow_mut() = m;
            });
        }
        (totals, infrastructure_upkeep_total)
    }

    /// SCRATCH `CIVVIS_MINORLOG=1`: every living city-state's army, city
    /// strength and Walls at each tenth turn from 30, once a game turn.
    fn scratch_minor_census(&mut self, pid: usize) {
        self.scratch_war_line(pid);
        if self.turn % 10 != 0
            || self.turn < 30
            || self.planning_role != super::PlanningRole::Off
            || !self.is_handicap_exempt(pid)
            || !self.players[pid].is_major()
            || std::env::var("CIVVIS_MINORLOG").is_err()
        {
            return;
        }
        for cid in self.player_city_ids(pid) {
            crate::scratch::note(self.seed, format!("OURCITY {}", self.scratch_city_line(pid, cid)));
        }
        for minor in 0..self.players.len() {
            if !self.players[minor].is_city_state() || !self.players[minor].alive {
                continue;
            }
            let units: Vec<String> = self
                .units
                .values()
                .filter(|unit| unit.owner == minor)
                .filter_map(|unit| {
                    let spec = self.rules.units.get(unit.kind.as_str())?;
                    (spec.strength > 0.0).then(|| format!("{}", unit.kind))
                })
                .collect();
            for cid in self.player_city_ids(minor) {
                let city = &self.cities[&cid];
                crate::scratch::note(self.seed, format!(
                    "MINOR seed {} t{} seat {} met {} city {:.0} walls {} pop {} techs {} soldiers {} [{}]",
                    self.seed,
                    self.turn,
                    minor,
                    self.has_met(pid, minor),
                    self.city_banner_strength(cid),
                    self.city_max_wall_hp(city),
                    city.pop,
                    self.players[minor].techs.len(),
                    units.len(),
                    units.join(","),
                ));
            }
        }
    }

    /// SCRATCH `CIVVIS_MINORLOG=1`: each turn a rival is at war with the seat
    /// under test: its soldiers within 3 tiles of our cities, all and seen.
    fn scratch_war_line(&self, pid: usize) {
        if self.planning_role != super::PlanningRole::Off
            || !self.is_handicap_exempt(pid)
            || !self.players[pid].is_major()
            || std::env::var("CIVVIS_MINORLOG").is_err()
        {
            return;
        }
        let ours: Vec<Pos> = self.player_city_ids(pid).iter().map(|cid| self.cities[cid].pos).collect();
        {
            let rivals: Vec<usize> = (0..self.players.len()).filter(|&p| p != pid && self.players[p].is_major() && self.players[p].alive).collect();
            let met: Vec<usize> = rivals.iter().copied().filter(|&p| self.has_met(pid, p)).collect();
            let busy = |p: usize| rivals.iter().any(|&o| o != p && self.is_at_war(p, o));
            let count = |set: &[usize]| {
                let mut at = [0usize; 3];
                for (i, &a) in set.iter().enumerate() {
                    for &b in &set[i + 1..] {
                        at[0] += 1;
                        at[1] += usize::from(self.is_at_war(a, b));
                        at[2] += usize::from(self.are_friends(a, b));
                    }
                }
                at
            };
            let (all, seen) = (count(&rivals), count(&met));
            crate::scratch::note(self.seed, format!(
                "RIVALS seed {} t{} alive {} met {} pairs {} war {} friends {} metpairs {} metwar {} metbusy {} foes {} foesbusy {}",
                self.seed, self.turn, rivals.len(), met.len(), all[0], all[1], all[2], seen[0], seen[1],
                met.iter().filter(|&&p| busy(p)).count(),
                met.iter().filter(|&&p| self.is_at_war(pid, p)).count(),
                met.iter().filter(|&&p| self.is_at_war(pid, p) && busy(p)).count()
            ));
        }
        if self.turn % 10 == 0 {
            for foe in 0..self.players.len() {
                if foe == pid || !self.players[foe].is_major() || !self.players[foe].alive {
                    continue;
                }
                let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
                let (mut best, mut count) = (0.0, 0);
                for unit in self.units.values().filter(|unit| unit.owner == foe) {
                    let spec = &self.rules.units[unit.kind];
                    if spec.strength > 0.0 {
                        *kinds.entry(unit.kind.to_string()).or_default() += 1;
                        best += spec.strength.max(spec.ranged_strength);
                        count += 1;
                    }
                }
                crate::scratch::note(self.seed, format!(
                    "ARMY seed {} t{} chair {} war {} power {:.0} gold {:.0} gpt {:.0} techs {} cities {} soldiers {} mean {:.1} {:?}",
                    self.seed, self.turn, foe, self.is_at_war(pid, foe), self.military_power(foe),
                    self.players[foe].gold, self.players[foe].gold_per_turn, self.players[foe].techs.len(),
                    self.player_city_ids(foe).len(), count, best / f64::from(count.max(1) as u32), kinds
                ));
            }
        }
        for foe in 0..self.players.len() {
            if foe == pid || !self.players[foe].is_major() || !self.players[foe].alive || !self.is_at_war(pid, foe) {
                continue;
            }
            let near: Vec<&Unit> = self
                .units
                .values()
                .filter(|unit| {
                    unit.owner == foe
                        && self.rules.units[unit.kind].strength > 0.0
                        && ours.iter().any(|&pos| self.wdist(unit.pos, pos) <= 3)
                })
                .collect();
            crate::scratch::note(self.seed, format!(
                "OURWAR seed {} t{} foe {} cities {} near {} seen {} army {}",
                self.seed,
                self.turn,
                foe,
                ours.len(),
                near.len(),
                near.iter().filter(|unit| self.player_can_see(pid, unit.pos)).count(),
                self.units.values().filter(|unit| unit.owner == foe && self.rules.units[unit.kind].strength > 0.0).count()
            ));
        }
    }

    /// SCRATCH: one city of the seat under test, its defenders and its enemies.
    pub(super) fn scratch_city_line(&self, pid: usize, cid: u32) -> String {
        let city = &self.cities[&cid];
        let foes: Vec<usize> = (0..self.players.len())
            .filter(|&p| p != pid && self.players[p].is_major() && self.players[p].alive && self.is_at_war(pid, p))
            .collect();
        let near = |owners: &dyn Fn(usize) -> bool| {
            self.units
                .values()
                .filter(|unit| {
                    owners(unit.owner)
                        && self.rules.units[unit.kind].strength > 0.0
                        && self.wdist(unit.pos, city.pos) <= 3
                })
                .count()
        };
        let sides = foes.iter().filter(|&&p| near(&|owner| owner == p) > 0).count();
        format!(
            "seed {} t{} cities {} capital {} pop {} strength {:.0} walls {} foes {} near {} from {} ours {}",
            self.seed,
            self.turn,
            self.player_city_ids(pid).len(),
            city.is_capital,
            city.pop,
            self.city_banner_strength(cid),
            self.city_max_wall_hp(city),
            foes.len(),
            near(&|owner| foes.contains(&owner)),
            sides,
            near(&|owner| owner == pid)
        )
    }

    /// SCRATCH: the gifts a measured seat gets in this game.
    fn scratch_gifts_of(&self, pid: usize) -> [bool; 10] {
        if self.planning_role != PlanningRole::Off || !self.handicap_exempt.contains(&pid) {
            return [false; 10];
        }
        crate::scratch::gifts(self.seed)
    }

    /// `CIVVIS_LUX`: our seat's own ask for a Luxury, settled on the board.
    fn scratch_luxury_round(&mut self, pid: usize) {
        let Some((spare, gold, percent)) = crate::scratch::lux().filter(|_| self.turn % 3 == 1) else { return };
        if self.planning_role != PlanningRole::Off || !self.handicap_exempt.contains(&pid) || !self.players[pid].alive {
            return;
        }
        let mut sellers: Vec<usize> = (0..self.players.len())
            .filter(|&p| p != pid && self.players[p].alive && !self.players[p].is_minor && !self.players[p].is_barbarian)
            .filter(|&p| self.has_met(pid, p) && !self.is_at_war(pid, p))
            .collect();
        sellers.sort_by(|a, b| self.players[*b].gold.total_cmp(&self.players[*a].gold));
        let kinds: Vec<String> = self.rules.resources.iter().filter(|(_, r)| r.class == "luxury").map(|(n, _)| n.to_string()).collect();
        let mut line = String::new();
        for seller in sellers {
            let cities = self.player_city_ids(pid);
            let short = cities.iter().filter(|c| self.city_amenity_surplus(&self.cities[*c]) < spare).count();
            let lacked: Vec<String> = kinds
                .iter()
                .filter(|k| self.resource_access_count(pid, k) <= 0 && self.resource_access_count(seller, k) > 0)
                .cloned()
                .collect();
            line += &format!(" {seller}:{}", lacked.len());
            if short == 0 || self.players[pid].gold < gold.max(60.0) {
                continue;
            }
            let mut draw = self.seed ^ (u64::from(self.turn) << 32) ^ ((seller as u64) << 16) ^ 0x1c55;
            draw = (draw ^ (draw >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            draw = (draw ^ (draw >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            draw ^= draw >> 31;
            if draw % 100 >= percent {
                continue;
            }
            for kind in lacked {
                let offer = DealItems { gold, ..Default::default() };
                let mut request = DealItems::default();
                request.resources.insert(kind.clone(), 1);
                match self.do_trade(pid, seller, &offer, &request) {
                    Ok(()) => {
                        crate::scratch::note(self.seed, format!("LUX t{} {kind} from {seller} short {short} of {}", self.turn, cities.len()));
                        break;
                    }
                    Err(e) => line += &format!("!{e}"),
                }
            }
        }
        crate::scratch::note(self.seed, format!("LXS t{} gold {:.0} seller:kinds{line}", self.turn, self.players[pid].gold));
    }

    /// SCRATCH: +3 Housing and +2 Amenities in every city, and one worked tile
    /// a city and turn improved for nothing from turn 15.
    fn scratch_growth_gifts(&mut self, pid: usize) {
        self.scratch_luxury_round(pid);
        if self.planning_role != PlanningRole::Off || !self.handicap_exempt.contains(&pid) {
            return;
        }
        // What the citizens work, and how much of it is improved.
        if self.turn >= 30 && self.turn % 10 == 0 {
            let (mut worked, mut improved, mut pillaged, mut open) = (0, 0, 0, 0);
            for cid in self.player_city_ids(pid) {
                for pos in self.city_citizen_plan(cid).worked_tiles {
                    let Some(tile) = self.map.tiles.get(&pos) else { continue };
                    worked += 1;
                    improved += i32::from(tile.improvement.is_some());
                    pillaged += i32::from(tile.improvement.is_some() && tile.pillaged);
                    open += i32::from(
                        tile.improvement.is_none()
                            && tile.district.is_none()
                            && self.valid_builder_improvements(pid, pos).iter().any(|&name| {
                                tile.feature.is_none() || !self.rules.improvements[name].removes_feature
                            }),
                    );
                }
            }
            let builders = self.units.values().filter(|u| u.owner == pid && u.kind == "builder").count();
            // What stands on the worked tiles, and what could stand on the bare ones.
            let mut stands: std::collections::BTreeMap<String, u32> = Default::default();
            let mut could: std::collections::BTreeMap<String, u32> = Default::default();
            for cid in self.player_city_ids(pid) {
                for pos in self.city_citizen_plan(cid).worked_tiles {
                    let Some(tile) = self.map.tiles.get(&pos) else { continue };
                    let ground = format!("{}{}", if tile.hills { "hill+" } else { "" }, tile.feature.map_or("open", |f| f.as_str()));
                    match tile.improvement {
                        Some(name) => *stands.entry(name.to_string()).or_default() += 1,
                        None if tile.district.is_none() => {
                            let open: Vec<String> = self.valid_builder_improvements(pid, pos).iter()
                                .map(|n| format!("{n}{}", if self.rules.improvements[*n].removes_feature { "(clears)" } else { "" })).collect();
                            *could.entry(format!("{ground}:{}", open.join("/"))).or_default() += 1;
                        }
                        None => {}
                    }
                }
            }
            crate::scratch::note(self.seed, format!("KIND t{} {}", self.turn, serde_json::json!({"stands": stands, "bare": could})));
            crate::scratch::note(self.seed, format!("WORK t{} worked {worked} improved {improved} pillaged {pillaged} open {open} builders {builders}", self.turn));
        }
        let gifts = self.scratch_gifts_of(pid);
        if !(gifts[0] || gifts[1] || gifts[2]) {
            return;
        }
        for cid in self.player_city_ids(pid) {
            if gifts[0] && !self.observed_city_housing_adjustments.contains_key(&cid) {
                Arc::make_mut(&mut self.observed_city_housing_adjustments).insert(cid, 3.0);
                crate::scratch::given(self.seed, 0, 1.0);
                self.cities.get_mut(&cid);
            }
            if gifts[1] && !self.observed_city_amenity_adjustments.contains_key(&cid) {
                Arc::make_mut(&mut self.observed_city_amenity_adjustments).insert(cid, 2);
                crate::scratch::given(self.seed, 1, 1.0);
                self.cities.get_mut(&cid);
            }
            if gifts[2] && self.turn >= 15 {
                let worked = self.city_citizen_plan(cid).worked_tiles;
                let job = worked.into_iter().find_map(|pos| {
                    let tile = self.map.tiles.get(&pos)?;
                    if tile.improvement.is_some() || tile.district.is_some() || tile.wonder.is_some() {
                        return None;
                    }
                    let open = self.valid_builder_improvements(pid, pos);
                    open.into_iter()
                        .filter(|&name| {
                            tile.feature.is_none() || !self.rules.improvements[name].removes_feature
                        })
                        .min_by_key(|name| {
                            ["mine", "lumber_mill", "farm"]
                                .iter()
                                .position(|&usual| *name == usual)
                                .map_or(0, |at| at + 1)
                        })
                        .map(|name| (pos, name))
                });
                if let Some((pos, name)) = job {
                    if crate::scratch::pays() {
                        // The next Builder's price at Online speed, a charge.
                        let charges = f64::from(self.builder_charges(pid).max(1));
                        let trained = crate::scratch::paid(self.seed, 2) / charges;
                        let item = Item::Unit { unit: crate::name!("builder") };
                        let price = (self.item_cost_for_city(pid, cid, &item) + 2.0 * trained.floor()) / charges;
                        self.cities.get_mut(&cid).unwrap().production -= price;
                        crate::scratch::note(self.seed, format!("PRICE {price:.1} t{}", self.turn));
                    }
                    crate::scratch::note(self.seed, format!("IMP {name} t{}", self.turn));
                    let tile = self.map.tiles.get_mut(&pos).unwrap();
                    tile.improvement = Some(name);
                    tile.improvement_owner = Some(pid);
                    tile.pillaged = false;
                    crate::scratch::given(self.seed, 2, 1.0);
                }
            }
        }
    }

    pub(super) fn begin_turn(&mut self, pid: usize) {
        self.scratch_minor_census(pid);
        self.scratch_growth_gifts(pid);
        self.forget_districts_finished(pid);
        self.process_anarchy(pid);
        self.process_levies(pid);
        self.show_city_state_maps(pid);
        self.process_spies(pid);
        self.advance_exoplanet(pid);
        if self.is_finished() {
            return;
        }
        self.check_boosts(pid);
        // Before the yields below are paid, so the arena's Science lands on
        // a technology rather than in overflow.
        if self.is_arena() {
            self.arena_auto_research(pid);
        }
        self.process_trade_deals(pid);
        // Before the ordinary accumulation, so a turn's cargo is subject to
        // the same stockpile ceiling as a turn's mining rather than sitting
        // outside it.
        self.process_mass_drivers(pid);
        let co2_before = self.players[pid].co2_emissions;
        self.process_strategic_resources(pid);
        // What this turn's upkeep and power plants emitted: the Climate
        // Accords score every member against the biggest polluter's.
        self.players[pid].co2_this_turn = (self.players[pid].co2_emissions - co2_before).max(0.0);
        self.process_reactors(pid);
        self.process_diplomacy(pid);
        self.reconcile_closed_border_units(Some(pid));
        self.process_routes(pid);
        self.process_great_people(pid);
        // Districts and buildings score a competition for being *maintained*,
        // so they pay once a turn like the yields above.
        self.score_competition_holdings(pid);
        self.process_pressure(pid);
        self.process_loyalty(pid);
        self.record_emergency_presence(pid);
        self.process_influence(pid);
        self.check_city_state_quests(pid);
        self.irradiate_units(pid);
        let has_units = self.units.with_owner_ids(pid, |ids| !ids.is_empty());
        if has_units {
            self.reset_player_units_for_turn(pid);
        }
        let mut stack_cids = [0u32; 32];
        let mut heap_cids: Vec<u32> = Vec::new();
        let city_count = self.cities.with_ids_for_owner(pid, |cids| {
            let n = cids.len();
            if n <= stack_cids.len() {
                stack_cids[..n].copy_from_slice(cids);
            } else {
                heap_cids.extend_from_slice(cids);
            }
            n
        });
        let turn_city_ids: &[u32] = if heap_cids.is_empty() {
            &stack_cids[..city_count]
        } else {
            heap_cids.as_slice()
        };
        let (city_totals, infrastructure_upkeep_total) =
            self.process_player_cities_for_turn(pid, turn_city_ids);
        let mut sci = city_totals.science;
        let mut cul = city_totals.culture;
        let mut gold = city_totals.gold;
        let mut faith = city_totals.faith;
        let production = city_totals.production;
        let founder_yields = self.founder_belief_yields(pid);
        sci += founder_yields.science;
        cul += founder_yields.culture;
        gold += founder_yields.gold;
        faith += founder_yields.faith;
        faith += self.leader_peaceful_founder_faith(pid);
        // Policy income paid to the player, not to a city — see
        // `player_policy_yields`.
        let policy_yields = self.player_policy_yields(pid);
        sci += policy_yields.science;
        cul += policy_yields.culture;
        gold += policy_yields.gold;
        faith += policy_yields.faith;
        let has_alliances = !self.players[pid].alliances.is_empty();
        let cultural_alliance_partner = if has_alliances {
            self.alliance_partner(pid, "cultural", 3)
        } else {
            None
        };
        if let Some(partner) = cultural_alliance_partner {
            cul += self.cached_owner_city_science_culture_sums(partner).1 * 0.10;
        }
        // ALLIANCE_SCIENCE_SHARING_FROM_ALLY is the Research tier's twin of the
        // Cultural one above, at the same Level 3 and the same 10 percent, but
        // only on turns when the two can help each other.
        if has_alliances {
            if let Some(partner) = self.alliance_partner(pid, "research", 3) {
                if self.allies_share_a_study(pid, partner) {
                    sci += self.cached_owner_city_science_culture_sums(partner).0 * 0.10;
                }
            }
        }
        // An arena is granted its economy rather than earning it. Both sides
        // receive the same flat Gold and the same Science pace whatever they
        // hold on the field, so a result is attributable to the fighting and
        // not to a better start — and a side with no city still techs and
        // still upgrades, which is what makes the no-city setting a real
        // option rather than a mute one. Culture is deliberately zero: with
        // no civics tree there is nothing for it to buy, and a policy landing
        // mid-battle would be exactly the asymmetry the mode excludes.
        if self.is_arena() {
            let granted = self.arena_side_yields(pid);
            sci = granted.science;
            gold = granted.gold;
            cul = 0.0;
            faith = 0.0;
        }
        // Anarchy: an empire between governments collects no Science,
        // Culture, Gold or Faith. Its upkeep still falls due below.
        let anarchy = self.in_anarchy(pid);
        if anarchy {
            sci = 0.0;
            cul = 0.0;
            gold = 0.0;
            faith = 0.0;
        }
        if !self.players[pid].is_minor {
            let (mut tourism, film_studio_tourism) = self.tourism_components_per_turn(pid);
            if let Some(partner) = cultural_alliance_partner {
                tourism += self.tourism_components_per_turn(partner).0 * 0.20;
            }
            let (religious_tourism, film_studio_religious) =
                self.religious_tourism_components_per_turn(pid);
            self.players[pid].culture_lifetime += cul;
            self.add_passive_tourism(
                pid,
                tourism,
                religious_tourism,
                film_studio_tourism,
                film_studio_religious,
            );
        }
        if !anarchy {
            gold += self.monopoly_bonuses(pid).0;
        }
        gold -= self.unit_gold_maintenance(pid);
        gold -= infrastructure_upkeep_total;
        gold -= self.nuclear_gold_maintenance(pid);
        // The result screen's graphs: what this turn paid, net of upkeep.
        // A planning world is a copy the search throws away, so only the
        // played world keeps the record.
        if self.planning_role == PlanningRole::Off && self.players[pid].is_major() {
            let row = TurnStats {
                turn: self.turn,
                player: pid as u16,
                cities: turn_city_ids.len().min(u16::MAX as usize) as u16,
                science: sci as f32,
                culture: cul as f32,
                production: production as f32,
                faith: faith as f32,
                gold: gold as f32,
            };
            self.chronicle.turn_stats_mut().push(row);
        }
        self.settle_gold_budget(pid, gold);
        self.players[pid].faith += faith;
        let mut completed_tech = None;
        if let Some(cost) = self.players[pid]
            .research
            .as_deref()
            .map(|tech| self.tech_cost(tech))
        {
            let p = &mut self.players[pid];
            p.research_progress += sci;
            if p.research_progress >= cost {
                let tech = p.research.take().expect("checked research is Some");
                let first = p.techs.insert(Name::new(&tech));
                p.research_overflow = p.research_progress - cost;
                p.research_progress = 0.0;
                completed_tech = Some((tech, first));
            }
        } else {
            self.players[pid].research_overflow += sci;
        }
        let tech_finished = completed_tech.is_some();
        if let Some((node, first)) = completed_tech {
            self.note(
                pid,
                "Science",
                format!("researched {}", pretty(&node)),
                None,
            );
            self.apply_tree_completion(pid, true, &node, first);
            if first {
                self.share_team_technology_boost(pid, &node);
            }
            for city in turn_city_ids.iter().copied() {
                self.modernize_unit_queue(pid, city);
            }
            self.drop_obsolete_production(pid);
        }
        let mut completed_civic = None;
        if let Some(cost) = self.players[pid]
            .civic
            .as_deref()
            .map(|cv| self.civic_cost(cv))
        {
            let p = &mut self.players[pid];
            p.civic_progress += cul;
            if p.civic_progress >= cost {
                let cv = p.civic.take().expect("checked civic is Some");
                let first = p.civics.insert(Name::new(&cv));
                p.civic_overflow = p.civic_progress - cost;
                p.civic_progress = 0.0;
                completed_civic = Some((cv, first));
            }
        } else {
            self.players[pid].civic_overflow += cul;
        }
        let civic_finished = completed_civic.is_some();
        if let Some((node, first)) = completed_civic {
            self.note(pid, "Culture", format!("adopted {}", pretty(&node)), None);
            self.apply_tree_completion(pid, false, &node, first);
        }
        if self.players[pid].is_city_state() {
            self.city_state_learns(pid, tech_finished, civic_finished);
        }
        self.forget_districts_finished(pid);
    }

    /// Only the turn processing that finished a district holds it back from
    /// the discount's total (`refresh_district_tally`).
    fn forget_districts_finished(&mut self, pid: usize) {
        if self.players[pid].districts_finished_now != 0 {
            self.players[pid].districts_finished_now = 0;
        }
    }

    /// Replace an obsolete queued unit with the newest consecutively
    /// available successor while preserving all invested Production. Any
    /// strategic material committed to the old order is refunded before the
    /// replacement's material is committed, so automatic modernization is
    /// atomic and never creates a stockpile deficit.
    pub(super) fn modernize_unit_queue(&mut self, pid: usize, cid: u32) {
        // Fast path: 99%+ of queued units are not obsolete. Check without
        // cloning `Item`, allocating a `BTreeSet`, or copying the unit name.
        let first_unit = match self.cities[&cid].queue.first() {
            Some(Item::Unit { unit } | Item::Formation { unit, .. }) => *unit,
            _ => return,
        };
        if !self.unit_is_obsolete(pid, first_unit) {
            return;
        }
        let mut seen = BTreeSet::new();
        loop {
            let Some(head) = self.cities[&cid].queue.first().cloned() else {
                return;
            };
            let (source_name, formation) = match &head {
                Item::Unit { unit } => (*unit, None),
                Item::Formation { unit, formation } => (*unit, Some(*formation)),
                _ => return,
            };
            if !seen.insert(source_name) {
                return;
            }
            if !self.unit_is_obsolete(pid, source_name) {
                return;
            }
            let Some(target) = self.unit_upgrade_target(pid, source_name) else {
                return;
            };
            let source = source_name.as_str();
            let target_item = formation.map_or_else(
                || Item::Unit {
                    unit: Name::new(&target),
                },
                |formation| Item::Formation {
                    unit: Name::new(&target),
                    formation,
                },
            );
            let old_key = Self::item_progress_key(&head);
            let target_key = Self::item_progress_key(&target_item);
            let old_commitment = self.cities[&cid]
                .strategic_resource_commitments
                .get(&old_key)
                .copied()
                .unwrap_or(0.0);
            let old_resource = self.rules.units[&source].requires_resource;
            let target_resource = self.rules.units[&target].requires_resource;
            let refundable_credit = if old_resource == target_resource {
                old_commitment
            } else {
                0.0
            };
            if !self.can_produce_unit(pid, cid, target, false, refundable_credit) {
                return;
            }
            let target_cost = self.unit_resource_cost(cid, &target_item);
            let target_already_committed = self.cities[&cid]
                .strategic_resource_commitments
                .get(&target_key)
                .is_some_and(|amount| *amount + f64::EPSILON >= target_cost);
            if let Some(resource) = target_resource.as_deref() {
                let effective_stock = self.strategic_stockpile(pid, Name::new(resource))
                    + if old_resource.as_deref() == Some(resource) {
                        old_commitment
                    } else {
                        0.0
                    };
                if !target_already_committed && effective_stock + f64::EPSILON < target_cost {
                    return;
                }
            }

            if old_commitment > 0.0 {
                self.cities
                    .get_mut(&cid)
                    .unwrap()
                    .strategic_resource_commitments
                    .remove(&old_key);
                if let Some(resource) = old_resource.as_deref() {
                    let stock = self.strategic_stockpile(pid, Name::new(resource));
                    self.players[pid]
                        .strategic_resources
                        .insert(Name::new(resource), stock + old_commitment);
                }
            }
            if target_cost > 0.0 && !target_already_committed {
                let resource = target_resource
                    .as_deref()
                    .expect("resource cost has a resource");
                let stock = self.strategic_stockpile(pid, Name::new(resource));
                self.players[pid]
                    .strategic_resources
                    .insert(Name::new(resource), stock - target_cost);
                self.cities
                    .get_mut(&cid)
                    .unwrap()
                    .strategic_resource_commitments
                    .insert(target_key.clone(), target_cost);
            }
            let resumed = self
                .cities
                .get_mut(&cid)
                .unwrap()
                .production_progress
                .remove(&target_key)
                .unwrap_or(0.0);
            let city = self.cities.get_mut(&cid).unwrap();
            city.queue[0] = target_item;
            city.production += resumed;
        }
    }

    // Kept as the compact test-facing API; the authoritative turn path uses
    // the richer result so it can reduce upkeep without a second scan.
    #[cfg(test)]
    pub(super) fn process_city(&mut self, pid: usize, cid: u32) -> Yields {
        self.process_city_with_upkeep(pid, cid).0
    }

    /// Advance one city and derive the infrastructure upkeep that belongs to
    /// its post-processing state. The third return value contains corrected
    /// answers for cities a wonder changed while this city completed.
    #[cfg(test)]
    pub(super) fn process_city_with_upkeep(
        &mut self,
        pid: usize,
        cid: u32,
    ) -> (Yields, f64, Vec<(u32, f64)>) {
        self.process_city_with_upkeep_with_memo(pid, cid, None)
    }

    fn process_city_with_upkeep_with_memo(
        &mut self,
        pid: usize,
        cid: u32,
        mut city_memo: Option<&mut BeginTurnCityMemo>,
    ) -> (Yields, f64, Vec<(u32, f64)>) {
        let mut upkeep_updates = Vec::new();
        let pre_cities_gen = self.cities.generation();
        let pre_wc = self.map.tiles.write_chain();
        let pre_players_epoch = self.players.epoch_beyond_sight();
        self.modernize_unit_queue(pid, cid);
        // Upgrade old saves lazily: legacy queued districts predate explicit
        // foundations, so establish and lock them before producing this turn.
        if let Some((district, pos)) = match self.cities[&cid].queue.first() {
            Some(Item::District { district, pos }) => Some((*district, *pos)),
            _ => None,
        } {
            self.place_district_foundation(pid, cid, &district, pos);
        }
        if let Some(memo) = city_memo.as_deref_mut() {
            if memo.valid
                && (self.cities.generation() != pre_cities_gen
                    || self.map.tiles.write_chain() != pre_wc
                    || self.players.epoch_beyond_sight() != pre_players_epoch)
            {
                memo.invalidate();
            }
        }
        let needs_strike_reset = {
            let city = &self.cities[&cid];
            city.struck
                || city.extra_strikes_used != 0
                || city.encampment_struck
                || city.encampment_extra_strikes_used != 0
                || city
                    .defending_districts
                    .iter()
                    .any(|s| s.struck || s.extra_strikes_used != 0)
        };
        let pop = if needs_strike_reset {
            let city = self.cities.get_mut(&cid).unwrap();
            city.struck = false;
            city.extra_strikes_used = 0;
            city.encampment_struck = false;
            city.encampment_extra_strikes_used = 0;
            for state in &mut city.defending_districts {
                state.struck = false;
                state.extra_strikes_used = 0;
            }
            city.pop
        } else {
            self.cities[&cid].pop
        };
        let city_ref = &self.cities[&cid];
        let pay_settler_first = pop >= 2
            && matches!(city_ref.queue.first(), Some(Item::Unit { unit }) if unit == "settler")
            && self.settler_consumes_population(pid, cid);
        let (ys, surplus) = if let Some(saved) = city_memo.as_deref_mut() {
            let reused = saved.valid;
            let (ys, surplus) = {
                let _memo = self.city_yields_query_memo();
                if reused {
                    saved.swap_with(&self.query_memo);
                }
                let result = self.city_turn_yields(pid, cid);
                saved.swap_with(&self.query_memo);
                saved.valid = true;
                result
            };
            if reused && Self::begin_turn_rate_audit_enabled() {
                let (fresh_y, fresh_s) = self.city_turn_yields(pid, cid);
                assert_eq!(
                    (
                        ys.food.to_bits(),
                        ys.production.to_bits(),
                        ys.gold.to_bits(),
                        ys.science.to_bits(),
                        ys.culture.to_bits(),
                        ys.faith.to_bits(),
                        surplus.to_bits(),
                    ),
                    (
                        fresh_y.food.to_bits(),
                        fresh_y.production.to_bits(),
                        fresh_y.gold.to_bits(),
                        fresh_y.science.to_bits(),
                        fresh_y.culture.to_bits(),
                        fresh_y.faith.to_bits(),
                        fresh_s.to_bits(),
                    ),
                    "CIVVIS_PUBLIC_RATE_AUDIT begin_turn city_turn_yields mismatch on turn {} city {}",
                    self.turn,
                    cid
                );
            }
            (ys, surplus)
        } else {
            let _memo = self.city_yields_query_memo();
            self.city_turn_yields(pid, cid)
        };
        let wc_mid = self.map.tiles.write_chain();
        let cities_len_mid = self.cities.len();
        let players_epoch_mid = self.players.epoch_beyond_sight();
        let units_epoch_mid = self.units.sight_epoch();
        let mut mutated_yield_inputs = false;
        self.give_up_a_lost_wonder(cid);
        let (
            repair_project,
            paid_before,
            production_multiplier,
            district_project_stalled,
            queue_non_empty,
        ) = {
            let city = &self.cities[&cid];
            let head = city.queue.first();
            let repair_project = matches!(
                head,
                Some(Item::Project { project }) if project == "repair_outer_defenses"
            );
            let production_multiplier = self.item_prod_mult(pid, cid, head);
            let district_project_stalled = matches!(
                head,
                Some(Item::Project { project })
                    if !self.project_has_active_district(city, &self.rules.projects[project])
            );
            (
                repair_project,
                city.production - Self::leftover_production(city),
                production_multiplier,
                district_project_stalled,
                head.is_some(),
            )
        };
        let gifts = self.scratch_gifts_of(pid);
        let surplus = if gifts[3] && surplus > 0.0 {
            crate::scratch::given(self.seed, 3, surplus * 0.25);
            surplus * 1.25
        } else {
            surplus
        };
        let base_produced = ys.production;
        // The production gifts: half of the base again on one kind of build,
        // and a fifth on all of them.
        let mut lifted = 0.0;
        if gifts[9] {
            crate::scratch::given(self.seed, 9, base_produced * 0.2);
            lifted += 0.2;
        }
        let kind = match self.cities[&cid].queue.first() {
            Some(Item::Unit { unit }) if *unit == "settler" => Some(4),
            Some(Item::Unit { unit }) => {
                (self.rules.units[*unit].class == "military").then_some(5)
            }
            Some(Item::District { .. }) => Some(6),
            Some(Item::Building { building }) => {
                let walls = self.rules.buildings[*building].outer_defense > 0;
                Some(if walls { 8 } else { 7 })
            }
            _ => None,
        };
        if let Some(kind) = kind.filter(|&kind| gifts[kind]) {
            crate::scratch::given(self.seed, kind, base_produced * 0.5);
            lifted += 0.5;
        }
        let production_multiplier = production_multiplier + lifted;
        if !pay_settler_first {
            self.bank_city_food(cid, surplus);
        }
        {
            let produced = base_produced * production_multiplier;
            if repair_project {
                if self.wall_repair_on_offer(&self.cities[&cid]) {
                    let whole = self.city_max_wall_hp(&self.cities[&cid]);
                    let broken = self.broken_wall(&self.cities[&cid]);
                    let forts: Vec<_> = self.defending_districts(&self.cities[&cid]).collect();
                    let city = self.cities.get_mut(&cid).unwrap();
                    city.production += produced;
                    city.leftover_production = 0.0;
                    // Ten points of wall to a point of Production
                    // (`COMBAT_HEAL_CITY_OUTER_DEFENSES`): live T12 Deity,
                    // 2026-12-23, a city making 6.9 went 144, 75, 6, 0. Every
                    // one of 62 logged repair turns begun on another item and
                    // not hit again fits (2026-12-18..24).
                    let mendable = (city.production * WALL_MENDED_PER_PRODUCTION).floor() as i32;
                    let mended = mendable.min(broken);
                    let mend = |wall_hp: i32| wall_hp + mended.min((whole - wall_hp).max(0));
                    city.wall_hp = mend(city.wall_hp);
                    city.production -= f64::from(mended) / WALL_MENDED_PER_PRODUCTION;
                    if mended == broken {
                        city.queue.remove(0);
                        mutated_yield_inputs = true;
                    }
                    for mut fort in forts {
                        fort.wall_hp = mend(fort.wall_hp);
                        self.set_defending_district_state(cid, fort);
                    }
                }
            } else if !district_project_stalled && queue_non_empty {
                let city = self.cities.get_mut(&cid).unwrap();
                city.production += produced;
                city.leftover_production = 0.0;
            } else if !queue_non_empty {
                // A city without a build keeps the turn for its next one.
                let city = self.cities.get_mut(&cid).unwrap();
                city.production += base_produced;
                city.leftover_production = city.production;
            }
        }
        let completion_ready = {
            let city = &self.cities[&cid];
            match city.queue.first() {
                Some(Item::Project { project }) if project == "repair_outer_defenses" => None,
                Some(item) => {
                    let stalled = matches!(item, Item::Unit { unit } if self.unit_needs_two_citizens(*unit))
                        && city.pop < 2;
                    if stalled {
                        None
                    } else {
                        let cost = self.item_cost_for_city(pid, cid, item);
                        (city.production >= cost).then(|| (item.clone(), cost))
                    }
                }
                None => None,
            }
        };
        if let Some((item, cost)) = completion_ready {
            let (completed, changed_upkeep) =
                self.complete_item_and_collect_upkeep(pid, cid, &item);
            upkeep_updates.extend(changed_upkeep);
            if completed {
                mutated_yield_inputs = true;
                let plain = base_produced * production_multiplier.min(1.0);
                let leftover = Self::production_left_over(paid_before, plain, cost);
                let city = self.cities.get_mut(&cid).unwrap();
                city.queue.remove(0);
                city.production = leftover;
                city.leftover_production = leftover;
                if let Some(next) = city.queue.first().cloned() {
                    city.production += Self::take_saved_item_progress(city, &next);
                }
            } else if self.cities[&cid].queue.first() == Some(&item) {
                // A completed unit waiting for an open placement tile
                // does not bank more Production every turn.
                self.cities.get_mut(&cid).unwrap().production = cost;
            }
        }
        if pay_settler_first {
            // A placed Settler has already taken its citizen. Civ VI now
            // works the smaller city for Food, even when it grows straight
            // back. An unfinished or blocked job keeps the original reading.
            let surplus = if self.cities[&cid].pop < pop {
                self.city_turn_yields(pid, cid).1
            } else {
                surplus
            };
            self.bank_city_food(cid, surplus);
        }
        if self.annexes_tiles_with_own_yields(pid)
            && (self.active_congress_effects.is_empty()
                || !self.active_congress_effects.iter().any(|e| {
                    e.resolution == "border_control_treaty"
                        && e.outcome == "B"
                        && e.expires > self.turn
                })
                || !self.congress_effect_active("border_control_treaty", "B", &pid.to_string()))
        {
            let player = &self.players[pid];
            let pantheon_border = if player.pantheon.is_some() {
                self.pantheon_effect(pid, crate::name!("border_growth_pct"))
            } else {
                0.0
            };
            let gov_border = if !player.governor_roster.is_empty() {
                self.governor_effect(pid, cid, crate::name!("border_growth_pct"))
            } else {
                0.0
            };
            let border_mult = 1.0 + (pantheon_border + gov_border) / 100.0;
            // Borders grow on the city's Culture (`game/border_price.rs`).
            let need_b = self.border_tile_price(self.cities[&cid].border_tiles_grown);
            let city = self.cities.get_mut(&cid).unwrap();
            city.border_culture += ys.culture * border_mult;
            if city.border_culture >= need_b {
                city.border_culture -= need_b;
                self.expand_borders(cid);
                mutated_yield_inputs = true;
            }
        }
        if let Some(memo) = city_memo {
            if memo.valid
                && (mutated_yield_inputs
                    || self.cities[&cid].pop != pop
                    || self.map.tiles.write_chain() != wc_mid
                    || self.cities.len() != cities_len_mid
                    || self.players.epoch_beyond_sight() != players_epoch_mid
                    || self.units.sight_epoch() != units_epoch_mid)
            {
                memo.invalidate();
            }
        }
        let (need_city_heal, need_encampment_heal, need_fort_heal) = {
            let city = &self.cities[&cid];
            (
                city.hp < 200 && !city.center_pillaged,
                !city.encampment_pillaged && city.encampment_hp < 100,
                city.defending_districts
                    .iter()
                    .any(|s| !s.pillaged && s.hp < 100),
            )
        };
        let heal_city = need_city_heal && !self.city_under_siege(cid);
        let heal_encampment = need_encampment_heal
            && self
                .city_district_family_position(&self.cities[&cid], crate::name!("encampment"))
                .is_some_and(|position| !self.district_under_siege(pid, position));
        if heal_city || heal_encampment {
            let city = self.cities.get_mut(&cid).unwrap();
            if heal_city {
                city.hp = (city.hp + 20).min(200); // Civ 6 heal rate
            }
            if heal_encampment {
                city.encampment_hp = (city.encampment_hp + 20).min(100);
            }
        }
        if need_fort_heal {
            let other_forts: Vec<_> = self.cities[&cid].defending_districts.clone();
            for mut state in other_forts {
                if !state.pillaged && state.hp < 100 && !self.district_under_siege(pid, state.pos) {
                    state.hp = (state.hp + 20).min(100);
                    self.set_defending_district_state(cid, state);
                }
            }
        }
        let city_upkeep = self.city_infrastructure_gold_maintenance(&self.cities[&cid]);
        (ys, city_upkeep, upkeep_updates)
    }
}
