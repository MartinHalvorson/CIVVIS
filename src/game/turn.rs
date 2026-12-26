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

    /// SCRATCH: our seat's Favor bank every tenth turn, and every sixth turn one
    /// lot of it sold for 30 turns of Gold at the median price RHAI paid live
    /// (4 Gold a point before turn 80, 8 from then).
    fn scratch_favor_sale(&mut self, pid: usize) {
        if self.planning_role != PlanningRole::Off || !self.handicap_exempt.contains(&pid) || !self.players[pid].alive {
            return;
        }
        let bank = self.players[pid].diplomatic_favor;
        if self.turn % 10 == 1 {
            crate::scratch::note(self.seed, format!("FVB t{} {bank:.0} gold {:.0}", self.turn, self.players[pid].gold));
        }
        if self.turn % 20 == 13 {
            let points = |p: usize| self.players[p].dvp;
            let best = (0..self.players.len()).filter(|&p| p != pid && !self.players[p].is_minor).map(points).max().unwrap_or_default();
            crate::scratch::note(self.seed, format!("DVT t{} {} {} f{bank:.0} c{}", self.turn, points(pid), best, self.player_city_ids(pid).len()));
        }
        let Some((from, until, reserve, lot)) = crate::scratch::favor() else { return };
        // The Gold of earlier sales, while the buyer lives and is at peace with us.
        for (buyer, gold, ends) in crate::scratch::debts(self.seed) {
            if self.turn < ends && self.players[buyer].alive && !self.is_at_war(pid, buyer) {
                let before = self.players[pid].gold;
                self.transfer_gold(buyer, pid, gold);
                crate::scratch::paid(self.seed, self.players[pid].gold - before);
            }
        }
        let amount = (bank - reserve).min(lot).floor();
        if self.turn % 6 != 3 || self.turn < from || self.turn > until || amount < 20.0 {
            return;
        }
        let buyer = (0..self.players.len())
            .filter(|&p| p != pid && self.players[p].alive && !self.players[p].is_minor && !self.players[p].is_barbarian)
            .filter(|&p| self.has_met(pid, p) && !self.is_at_war(pid, p))
            .max_by(|a, b| self.players[*a].gold.total_cmp(&self.players[*b].gold));
        let Some(buyer) = buyer else {
            crate::scratch::note(self.seed, format!("FVX t{} no buyer", self.turn));
            return;
        };
        let gold = (amount * if self.turn < 80 { 4.0 } else { 8.0 } / 30.0).floor().max(1.0);
        self.players[pid].diplomatic_favor -= amount;
        self.players[buyer].diplomatic_favor += amount;
        crate::scratch::owe(self.seed, (buyer, gold, self.turn + 30));
        crate::scratch::note(self.seed, format!("FVS t{} {amount:.0} for {gold:.0} of {bank:.0}", self.turn));
    }

    /// SCRATCH: the live rule's Luxury purchases, twice in six turns.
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

    /// SCRATCH: `CIVVIS_SOLE=from`: the last copy of a Luxury of our own land goes
    /// to a peaceful rival that has none, for 30 turns of Gold at the live price.
    fn scratch_last_copy_sale(&mut self, pid: usize) {
        let Some(from) = crate::scratch::sole() else { return };
        if self.planning_role != PlanningRole::Off || !self.handicap_exempt.contains(&pid) || !self.players[pid].alive {
            return;
        }
        if crate::scratch::favor().is_none() {
            for (buyer, gold, ends) in crate::scratch::debts(self.seed) {
                if self.turn < ends && self.players[buyer].alive && !self.is_at_war(pid, buyer) {
                    let before = self.players[pid].gold;
                    self.transfer_gold(buyer, pid, gold);
                    crate::scratch::paid(self.seed, self.players[pid].gold - before);
                }
            }
        }
        if self.turn % 3 != 2 || self.turn < from {
            return;
        }
        // (Gold over 30 turns, percent of rounds a rival that lacks it bids that much.)
        let (price, percent) = match self.turn {
            0..=59 => (120.0, 15),
            60..=79 => (200.0, 50),
            _ => (290.0, 80),
        };
        let kinds: Vec<String> = self.rules.resources.iter().filter(|(_, r)| r.class == "luxury").map(|(n, _)| n.to_string()).collect();
        let lots: Vec<String> = kinds
            .into_iter()
            .filter(|k| self.connected_resource_count(pid, k) > 0 && self.resource_access_count(pid, k) == 1)
            .filter(|k| !crate::scratch::sold(self.seed, k, self.turn))
            .collect();
        if lots.is_empty() {
            return;
        }
        let kind = lots[(self.turn / 3) as usize % lots.len()].clone();
        let dropped = self
            .player_city_ids(pid)
            .iter()
            .filter(|c| matches!(self.city_amenity_surplus(&self.cities[*c]), 5 | 3 | 0 | -2 | -4 | -6))
            .count()
            .min(4);
        let buyer = (0..self.players.len())
            .filter(|&p| p != pid && self.players[p].alive && !self.players[p].is_minor && !self.players[p].is_barbarian)
            .filter(|&p| self.has_met(pid, p) && !self.is_at_war(pid, p) && self.resource_access_count(p, &kind) == 0)
            .max_by(|a, b| self.players[*a].gold.total_cmp(&self.players[*b].gold));
        let mut draw = self.seed ^ (u64::from(self.turn / 12) << 32) ^ ((kind.len() as u64) << 16) ^ kind.bytes().map(u64::from).sum::<u64>() ^ 0x501e;
        draw = (draw ^ (draw >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        draw = (draw ^ (draw >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        draw ^= draw >> 31;
        let told = |how: &str| crate::scratch::note(self.seed, format!("SOL t{} {how} {kind} lots {} dropped {dropped}", self.turn, lots.len()));
        let Some(buyer) = buyer else { return told("nobuyer") };
        if price < 60.0 + 60.0 * dropped as f64 {
            return told("dear");
        }
        if draw % 100 >= percent {
            return told("lowbid");
        }
        told("SOLD");
        let mut offer = DealItems::default();
        offer.resources.insert(kind.clone(), 1);
        match self.do_trade(pid, buyer, &offer, &DealItems::default()) {
            Ok(()) => {
                crate::scratch::owe(self.seed, (buyer, (price / 30.0_f64).floor(), self.turn + 30));
                crate::scratch::sell(self.seed, kind, self.turn + 30);
            }
            Err(e) => crate::scratch::note(self.seed, format!("SOX t{} {e}", self.turn)),
        }
    }

    /// SCRATCH: `CIVVIS_DOOM=from:gold:hurt`: a city of ours (never the capital)
    /// with its walls gone and `hurt` hit points lost to an enemy goes to the
    /// major at peace with us that earns most, for `gold` over 30 turns.
    fn scratch_doomed_city_sale(&mut self, pid: usize) {
        let Some((from, gold, hurt)) = crate::scratch::doom() else { return };
        if self.planning_role != PlanningRole::Off || !self.handicap_exempt.contains(&pid) || !self.players[pid].alive {
            return;
        }
        for (buyer, gold, ends) in crate::scratch::debts(self.seed) {
            if self.turn < ends && self.players[buyer].alive && !self.is_at_war(pid, buyer) {
                let before = self.players[pid].gold;
                // The ceiling: what the buyer cannot pay comes from nowhere.
                let short = (gold - self.players[buyer].gold.max(0.0)).max(0.0);
                self.transfer_gold(buyer, pid, gold - short);
                self.players[pid].gold += short;
                crate::scratch::paid(self.seed, self.players[pid].gold - before);
            }
        }
        if self.turn < from {
            return;
        }
        let majors: Vec<usize> = (0..self.players.len())
            .filter(|&p| p != pid && self.players[p].alive && !self.players[p].is_minor && !self.players[p].is_barbarian)
            .collect();
        if !majors.iter().any(|&p| self.is_at_war(pid, p)) {
            return;
        }
        for cid in self.player_city_ids(pid) {
            let city = &self.cities[&cid];
            let (hp, wall, people) = (city.hp, city.wall_hp, city.pop);
            if city.is_capital || self.city_has_palace(city) || wall > 0 || f64::from(200 - hp) < hurt {
                continue;
            }
            let name = city.name.to_string();
            let buyer = majors
                .iter()
                .copied()
                .filter(|&p| self.has_met(pid, p) && !self.is_at_war(pid, p))
                .max_by(|a, b| self.players[*a].gold.total_cmp(&self.players[*b].gold));
            let Some(buyer) = buyer else {
                crate::scratch::note(self.seed, format!("DOX t{} {name} hp {hp} no buyer", self.turn));
                continue;
            };
            let income = self.players[buyer].gold;
            let items = DealItems { cities: vec![cid], ..DealItems::default() };
            self.transfer_city_items(pid, buyer, &items);
            crate::scratch::owe(self.seed, (buyer, gold / 30.0, self.turn + 30));
            crate::scratch::note(self.seed, format!("DOM t{} {name} hp {hp} people {people} to {buyer} income {income:.0}", self.turn));
        }
    }

    /// SCRATCH: `CIVVIS_ANNEX`: the ceiling of taking city-states.
    fn scratch_annex(&mut self, pid: usize) {
        let Some((reach, turns)) = crate::scratch::annex() else { return };
        if !turns.contains(&self.turn)
            || self.planning_role != PlanningRole::Off
            || !self.handicap_exempt.contains(&pid)
            || !self.players[pid].alive
        {
            return;
        }
        let home: Vec<Pos> = self.player_city_ids(pid).into_iter().map(|cid| self.cities[&cid].pos).collect();
        let near = self
            .cities
            .iter()
            .filter(|(_, city)| self.players[city.owner].is_city_state())
            .filter_map(|(&cid, city)| Some((home.iter().map(|&at| self.wdist(at, city.pos)).min()?, cid)))
            .min();
        let Some((far, cid)) = near.filter(|&(far, _)| far <= *reach) else {
            let far = near.map_or(-1, |(far, _)| far);
            crate::scratch::note(self.seed, format!("AXX t{} nearest {far}", self.turn));
            return;
        };
        let (name, people, old) = (self.cities[&cid].name.to_string(), self.cities[&cid].pop, self.cities[&cid].owner);
        let before = self.player_city_ids(pid).len();
        self.transfer_city(cid, pid, true);
        let kept = self.do_keep_city(pid, cid);
        let (now, alive, count) = (self.cities.get(&cid).map_or(0, |c| c.pop), self.players[old].alive, self.player_city_ids(pid).len());
        crate::scratch::note(self.seed, format!("ANX t{} {name} at {far} people {people} to {now} cities {before} to {count} minor alive {alive} {kept:?}", self.turn));
    }

    /// SCRATCH: `CIVVIS_PAL`: what a friend is worth.
    fn scratch_pal(&mut self, pid: usize) {
        let Some((from, count, gold)) = crate::scratch::pal() else { return };
        if self.turn < from
            || self.planning_role != PlanningRole::Off
            || !self.handicap_exempt.contains(&pid)
            || !self.players[pid].alive
        {
            return;
        }
        let mut bought = crate::scratch::pals(self.seed);
        for &(pal, each, until) in &bought {
            if self.turn <= until && each > 0.0 && self.players[pal].alive {
                let pays = each.min(self.players[pid].gold.max(0.0));
                self.transfer_gold(pid, pal, pays);
                crate::scratch::paid(self.seed, pays);
            }
        }
        let majors: Vec<usize> = (0..self.players.len())
            .filter(|&p| p != pid && self.players[p].alive && self.players[p].is_major())
            .collect();
        let mut friends = majors.iter().filter(|&&p| self.are_friends(pid, p)).count();
        while friends < count {
            let ours: Vec<Pos> = self.player_city_ids(pid).into_iter().map(|cid| self.cities[&cid].pos).collect();
            let near = majors
                .iter()
                .copied()
                .filter(|&p| self.has_met(pid, p) && !self.is_at_war(pid, p) && !self.are_friends(pid, p))
                .filter(|&p| self.players[p].denounced_until.get(&pid).is_none_or(|&until| until <= self.turn))
                .filter_map(|p| {
                    let theirs = self.player_city_ids(p);
                    let far = theirs.iter().flat_map(|cid| ours.iter().map(|&at| self.wdist(at, self.cities[cid].pos))).min()?;
                    Some((far, p))
                })
                .min();
            let Some((far, pal)) = near else { return };
            let known = bought.iter().any(|&(p, _, _)| p == pal);
            let until = self.turn + 30;
            self.players[pid].friends_until.insert(pal, until);
            self.players[pal].friends_until.insert(pid, until);
            if !known {
                let entry = (pal, gold / 30.0, until);
                crate::scratch::new_pal(self.seed, entry);
                bought.push(entry);
            }
            crate::scratch::note(self.seed, format!("PAL t{} {pal} at {far} {}", self.turn, if known { "again" } else { "new" }));
            friends += 1;
        }
    }

    /// SCRATCH: `CIVVIS_MEETPAL`: what winning rivals over at the meeting is worth.
    fn scratch_meetpal(&mut self, pid: usize) {
        let Some((from, percent)) = crate::scratch::meetpal() else { return };
        if self.planning_role != PlanningRole::Off || !self.handicap_exempt.contains(&pid) || !self.players[pid].alive {
            return;
        }
        let mut known = crate::scratch::pals(self.seed);
        for p in 0..self.players.len() {
            if p == pid || !self.players[p].alive || !self.players[p].is_major() || !self.has_met(pid, p) {
                continue;
            }
            if !known.iter().any(|&(q, _, _)| q == p) {
                // splitmix64 of the map and the rival: the same roll in every arm.
                let mut z = self.seed.wrapping_mul(64).wrapping_add(p as u64).wrapping_add(0x9e37_79b9_7f4a_7c15);
                z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                let won = self.turn >= from && !self.is_at_war(pid, p) && (z ^ (z >> 31)) % 100 < percent;
                let entry = (p, if won { 1.0 } else { 0.0 }, self.turn);
                crate::scratch::new_pal(self.seed, entry);
                known.push(entry);
                crate::scratch::note(self.seed, format!("MET t{} {p} {}", self.turn, if won { "won" } else { "not" }));
            }
            let won = known.iter().any(|&(q, won, _)| q == p && won > 0.0);
            if won && !self.is_at_war(pid, p) && !self.are_friends(pid, p) {
                let until = self.turn + 30;
                self.players[pid].friends_until.insert(p, until);
                self.players[p].friends_until.insert(pid, until);
            }
        }
    }

    /// SCRATCH: `CIVVIS_CAMP`: the ceiling of building Encampments.
    fn scratch_camp(&mut self, pid: usize) {
        let Some((from, count)) = crate::scratch::camp() else { return };
        if self.turn < from
            || self.planning_role != PlanningRole::Off
            || !self.handicap_exempt.contains(&pid)
            || !self.players[pid].alive
        {
            return;
        }
        let camp = crate::name!("encampment");
        let foes: Vec<Pos> = self
            .cities
            .values()
            .filter(|city| city.owner != pid && self.players[city.owner].is_major() && self.has_met(pid, city.owner))
            .map(|city| city.pos)
            .collect();
        let edge = |g: &Self, at: Pos| foes.iter().map(|&foe| g.wdist(at, foe)).min().unwrap_or(99);
        let mut ours: Vec<(i32, u32)> =
            self.player_city_ids(pid).into_iter().map(|cid| (edge(self, self.cities[&cid].pos), cid)).collect();
        ours.sort_unstable();
        for (far, cid) in ours.into_iter().take(count) {
            if self.cities[&cid].districts.iter().any(|(district, _)| self.district_is_family(*district, camp)) {
                continue;
            }
            let Some(site) = self.district_sites(cid, camp).into_iter().min_by_key(|&at| (edge(self, at), at)) else {
                continue;
            };
            if self.complete_district(pid, cid, camp, site) {
                crate::scratch::note(self.seed, format!("CMP t{} city {cid} foe {far} people {}", self.turn, self.cities[&cid].pop));
            }
        }
    }

    /// SCRATCH: enemies within four tiles of our city, plus 10 if it was struck in the
    /// last three turns; `None` when it is not ours.
    fn scratch_city_danger(&self, pid: usize, cid: u32) -> Option<i32> {
        let city = self.cities.get(&cid).filter(|city| city.owner == pid)?;
        let near = self
            .units
            .values()
            .filter(|unit| {
                self.players[unit.owner].is_major()
                    && self.is_at_war(pid, unit.owner)
                    && self.rules.units[&unit.kind].strength > 0.0
                    && self.wdist(unit.pos, city.pos) <= 4
            })
            .count() as i32;
        let struck = city.last_attacked > 0 && self.turn.saturating_sub(city.last_attacked) <= 3;
        Some(near.min(9) + if struck { 10 } else { 0 })
    }

    /// SCRATCH: `CIVVIS_VIC`: where Victor should stand: a city struck in the last
    /// three turns or with the most enemies within four tiles, else the one nearest
    /// a met rival. The first number is 0 when nothing threatens it.
    pub(crate) fn scratch_victor_post(&self, pid: usize) -> Option<(i32, u32)> {
        let foes: Vec<Pos> = self
            .cities
            .values()
            .filter(|city| city.owner != pid && self.players[city.owner].is_major() && self.has_met(pid, city.owner))
            .map(|city| city.pos)
            .collect();
        self.player_city_ids(pid)
            .into_iter()
            .map(|cid| {
                let city = &self.cities[&cid];
                let danger = self.scratch_city_danger(pid, cid).unwrap_or(0);
                let far = foes.iter().map(|&foe| self.wdist(city.pos, foe)).min().unwrap_or(99);
                (danger, -far, std::cmp::Reverse(cid))
            })
            .max()
            .map(|(danger, _, cid)| (danger, cid.0))
    }

    /// SCRATCH: `CIVVIS_VIC`: gives him in the free arm; moves him to the danger in both.
    fn scratch_victor(&mut self, pid: usize) {
        let Some((free, from)) = crate::scratch::vic() else { return };
        if self.turn < from
            || self.planning_role != PlanningRole::Off
            || !self.handicap_exempt.contains(&pid)
            || !self.players[pid].alive
        {
            return;
        }
        let Some((danger, post)) = self.scratch_victor_post(pid) else { return };
        let name = crate::name!("victor");
        if matches!(self.turn, 40 | 60 | 80 | 100) {
            let roster = &self.players[pid].governor_roster;
            let all: Vec<String> = roster.iter().map(|(who, state)| format!("{who}{}", state.promotions.len())).collect();
            crate::scratch::note(self.seed, format!("ROS t{} {}", self.turn, all.join(" ")));
        }
        let Some(state) = self.players[pid].governor_roster.get(&name).cloned() else {
            if free {
                let state = GovernorState {
                    city: Some(post),
                    assigned_turn: self.turn,
                    disabled_until: 0,
                    promotions: ["garrison_commander".to_string()].into_iter().collect(),
                };
                self.players[pid].governor_roster.insert(name.to_string(), state);
                crate::scratch::note(self.seed, format!("VIC t{} given city {post} danger {danger}", self.turn));
            }
            return;
        };
        if state.city == Some(post) || state.disabled_until > self.turn {
            return;
        }
        let own = state.city.and_then(|at| self.scratch_city_danger(pid, at));
        let moves = match own {
            None => true,
            Some(own) => own < 10 && danger > own && (own == 0 || danger >= 10),
        };
        if moves && self.do_reassign_governor(pid, "victor", post).is_ok() {
            crate::scratch::note(self.seed, format!("VIC t{} moved to {post} danger {danger}", self.turn));
        }
    }

    /// SCRATCH: `CIVVIS_SETTLER`: one Settler for nothing, on the first turn from then
    /// on that no other civilian stands in the capital.
    fn scratch_settler(&mut self, pid: usize) {
        let Some(from) = crate::scratch::settler() else { return };
        if self.turn < from
            || self.turn > from + 10
            || self.planning_role != PlanningRole::Off
            || !self.handicap_exempt.contains(&pid)
            || !self.players[pid].alive
            || crate::scratch::pals(self.seed).iter().any(|&(who, _, _)| who == 999)
        {
            return;
        }
        let Some(at) = self.player_city_ids(pid).into_iter().next().map(|cid| self.cities[&cid].pos) else { return };
        let taken = self.units.values().any(|unit| unit.pos == at && self.rules.units[&unit.kind].class != "military");
        if !taken {
            self.spawn_unit("settler", pid, at);
            crate::scratch::new_pal(self.seed, (999, 0.0, self.turn));
            crate::scratch::note(self.seed, format!("SET t{} given", self.turn));
        }
    }

    /// SCRATCH: the gifts a measured seat gets in this game.
    fn scratch_gifts_of(&self, pid: usize) -> [bool; 10] {
        if self.planning_role != PlanningRole::Off || !self.handicap_exempt.contains(&pid) {
            return [false; 10];
        }
        crate::scratch::gifts(self.seed)
    }

    /// SCRATCH: +3 Housing and +2 Amenities in every city, and one worked tile
    /// a city and turn improved for nothing from turn 15.
    fn scratch_growth_gifts(&mut self, pid: usize) {
        if let Some((more, from, to)) = crate::scratch::amen() {
            if self.planning_role == PlanningRole::Off && self.handicap_exempt.contains(&pid) {
                let on = (from..=to).contains(&self.turn);
                for cid in self.player_city_ids(pid) {
                    let held = Arc::make_mut(&mut self.observed_city_amenity_adjustments);
                    if on {
                        held.insert(cid, more);
                    } else {
                        held.remove(&cid);
                    }
                    self.cities.get_mut(&cid);
                }
            }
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
        if self.planning_role == PlanningRole::Off {
            let fork = crate::scratch::fork();
            if fork.turn > 0 && self.turn == fork.turn && self.scratch_forked != self.turn {
                self.scratch_forked = self.turn;
                self.rng = crate::rng::Rng::new(crate::scratch::reroll(self.seed, self.turn));
            }
        }
        self.scratch_growth_gifts(pid);
        self.scratch_settler(pid);
        self.scratch_victor(pid);
        self.scratch_camp(pid);
        self.scratch_meetpal(pid);
        self.scratch_pal(pid);
        self.scratch_annex(pid);
        self.scratch_doomed_city_sale(pid);
        self.scratch_favor_sale(pid);
        if self.planning_role == PlanningRole::Off {
            self.scratch_know_capital(pid);
            self.scratch_find_log(pid);
        }
        self.scratch_last_copy_sale(pid);
        self.scratch_luxury_round(pid);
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
        (sci, cul) = self.with_empire_percent(pid, sci, cul);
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
        self.study_with_science(pid, sci);
        let mut completed_tech = None;
        if let Some(cost) = self.players[pid]
            .research
            .as_deref()
            .map(|tech| self.tech_cost(tech))
        {
            let p = &mut self.players[pid];
            if p.research_progress >= cost {
                let tech = p.research.take().expect("checked research is Some");
                let first = p.techs.insert(Name::new(&tech));
                p.research_overflow += p.research_progress - cost;
                p.research_progress = 0.0;
                completed_tech = Some((tech, first));
            }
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
        self.study_with_culture(pid, cul);
        let mut completed_civic = None;
        if let Some(cost) = self.players[pid]
            .civic
            .as_deref()
            .map(|cv| self.civic_cost(cv))
        {
            let p = &mut self.players[pid];
            if p.civic_progress >= cost {
                let cv = p.civic.take().expect("checked civic is Some");
                let first = p.civics.insert(Name::new(&cv));
                p.civic_overflow += p.civic_progress - cost;
                p.civic_progress = 0.0;
                completed_civic = Some((cv, first));
            }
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
            if !self.can_take_over_order(pid, cid, target, refundable_credit) {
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
