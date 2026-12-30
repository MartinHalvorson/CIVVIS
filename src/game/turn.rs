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

use super::emissions::Burner;
use super::*;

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

/// What one city's turn worked out and the empire's next city may use again:
/// nothing changed in between but the city's own food, production and culture.
#[derive(Default)]
struct CarriedAnswers {
    good: bool,
    tables: QueryTables,
}

impl CarriedAnswers {
    fn forget(&mut self) {
        if std::mem::take(&mut self.good) {
            self.tables.forget(NEXT_CITY);
        }
    }
}

#[derive(Clone, Copy)]
struct UnitResetUpdate {
    uid: u32,
    moves: f64,
    attacks: i32,
    heal: i32,
    new_fortify: i32,
    started_in_zoc: bool,
}

thread_local! {
    static UNIT_RESET_SCRATCH: std::cell::RefCell<Vec<UnitResetUpdate>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static CARRIED_ANSWERS: std::cell::RefCell<CarriedAnswers> =
        std::cell::RefCell::new(CarriedAnswers::default());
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
        let unarmed = if self.rules.units[unit.kind].class == "military" {
            0.0
        } else {
            self.government_sum(unit.owner, |effects| effects.civilian_home_start_movement)
        };
        self.unit_base_max_moves_for(unit, unit.pos)
            + self.start_territory_movement(
                unit.owner,
                &self.map.tiles[&unit.pos],
                unarmed + policy(crate::name!("friendly_start_movement")),
                policy(crate::name!("enemy_start_movement")),
            )
    }

    #[cfg(test)]
    pub(super) fn reset_player_units_for_turn(&mut self, pid: usize) {
        self.reset_player_units_after_income(pid, false);
    }

    #[inline(never)]
    fn reset_player_units_after_income(&mut self, pid: usize, lacked_iron: bool) {
        let fortify_turn_max = self.rules.parameters.fortify_turn_max;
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
            // Civilians, religious units, support units and Spies: every
            // `FORMATION_CLASS_CIVILIAN` and `_SUPPORT`.
            let unarmed_start_bonus =
                self.government_sum(pid, |effects| effects.civilian_home_start_movement);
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
                        let friendly_start_bonus = if unarmed_start_bonus != 0.0
                            && self.rules.units[u.kind].class != "military"
                        {
                            friendly_start_bonus + unarmed_start_bonus
                        } else {
                            friendly_start_bonus
                        };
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
                            && !(lacked_iron && self.needs_iron_for_healing(u))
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
                        // Only a unit told to fortify digs in: one that stands
                        // idle does not, and what a Fort gave a unit that has
                        // since attacked does not come back.
                        let digs_in = u.fortified
                            && land_mil_table.is_land_military(&self.rules, u.kind)
                            && !((u.host_embarked.is_some()
                                || pos_tile.is_some_and(|tile| mov_tables.is_water(tile)))
                                && self.is_embarked(u));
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
                        let new_fortify = if digs_in {
                            (u.fortify_turns + 1).min(fortify_turn_max)
                        } else {
                            u.fortify_turns
                        };
                        if u.moves_left.to_bits() == moves.to_bits()
                            && u.attacks_left == attacks
                            && !u.moved
                            && !u.zoc_stopped
                            && !u.escorted_zoc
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
                            new_fortify,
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
                u.escorted_zoc = false;
                u.started_turn_in_zoc = upd.started_in_zoc;
                u.hp = (u.hp + upd.heal).min(100);
                u.fortify_turns = upd.new_fortify;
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
        let mut carried = if city_count >= 2 {
            let mut m = CARRIED_ANSWERS.with(|cell| std::mem::take(&mut *cell.borrow_mut()));
            m.forget();
            Some(m)
        } else {
            None
        };
        for (slot, cid) in turn_city_ids.iter().copied().enumerate() {
            let (ys, city_upkeep, upkeep_updates) =
                self.process_city_carrying(pid, cid, carried.as_mut());
            // Beside the income and not off it: the rate a player is shown stays whole.
            self.players[pid].gold -= self.gold_kept_from_its_owner(cid, ys.gold);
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
        if let Some(mut m) = carried {
            m.forget();
            CARRIED_ANSWERS.with(|cell| {
                *cell.borrow_mut() = m;
            });
        }
        (totals, infrastructure_upkeep_total)
    }

    pub(super) fn begin_turn(&mut self, pid: usize) {
        if self.turn == 1 {
            self.settle_opening_minor(pid);
        }
        self.forget_districts_finished(pid);
        self.end_the_gifts_of_pillaged_districts(pid);
        self.ask_sunk_land_again(pid);
        self.process_anarchy(pid);
        self.process_levies(pid);
        // A Governor established this turn can cost somebody else a city-state.
        self.end_broken_levies();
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
        self.process_trade_deals();
        // Before the ordinary accumulation, so a turn's cargo is subject to
        // the same stockpile ceiling as a turn's mining rather than sitting
        // outside it.
        self.process_mass_drivers(pid);
        // Newly mined Iron cannot heal last turn's wounds. Other fuels
        // still use the balance after paying this turn's upkeep.
        let lacked_iron = self.lacks_iron_for_healing(pid);
        self.burn_the_turns_fuel(pid);
        self.process_diplomacy(pid);
        self.reconcile_closed_border_units(Some(pid));
        self.lose_what_an_enemy_stands_on(pid);
        self.process_routes(pid);
        self.exp_free_things(pid);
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
            self.reset_player_units_after_income(pid, lacked_iron);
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
        faith += self.faith_from_an_allys_religion(pid);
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
            let shared = self.cached_owner_city_science_culture_sums(partner).1 * 0.10;
            cul += self.culture_shared_by_an_ally(pid, shared);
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
            let cities = self.city_tourism(pid);
            let from_ally = cultural_alliance_partner.map_or(0.0, |partner| {
                let theirs = self.city_tourism(partner);
                theirs.iter().map(|city| city.total()).sum::<f64>() * 0.20
            });
            self.add_passive_tourism(pid, &cities, from_ally);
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
        self.finish_paid_technology(pid);
        self.study_with_culture(pid, cul);
        self.finish_paid_civic(pid);
        self.forget_districts_finished(pid);
        if !self.players[pid].is_minor && !self.is_arena() {
            self.earn_boosts_now(pid);
        }
        self.rebels_rise(pid);
    }

    /// EXPERIMENT, never merged: whether this seat gets the free things of
    /// `CIVVIS_EXP`. The seat without a handicap where the rivals have one;
    /// at a table without handicaps, half the seats by a coin of seed and seat.
    fn exp_gets(&self, pid: usize) -> bool {
        if self.planning_role != PlanningRole::Off || !self.players[pid].is_major() {
            return false;
        }
        let exempt = (0..self.players.len())
            .any(|other| self.players[other].is_major() && !self.takes_handicap(other));
        if exempt {
            return !self.takes_handicap(pid);
        }
        let mut x = self.seed.wrapping_mul(16).wrapping_add(pid as u64);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (x ^ (x >> 31)) & 1 == 1
    }

    /// EXPERIMENT, never merged: `CIVVIS_EXP=routes` gives a trade slot for
    /// every city without a Market or Lighthouse from turn 20 and a Trader for
    /// every empty slot; `CIVVIS_EXP=plaza` finishes the Government Plaza and
    /// then the Ancestral Hall as soon as a city may build them.
    fn exp_free_things(&mut self, pid: usize) {
        static MODE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let mode = MODE.get_or_init(|| std::env::var("CIVVIS_EXP").unwrap_or_default());
        let has = |name: &str| mode.split(',').any(|part| part == name);
        static LOG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *LOG.get_or_init(|| std::env::var("CIVVIS_EXP_LOG").is_ok())
            && self.planning_role == PlanningRole::Off
            && self.players[pid].is_major()
            && self.turn % 20 == 0
        {
            let mine = self.player_city_ids(pid);
            let plaza = mine.iter().any(|cid| {
                self.city_has_district_family(&self.cities[cid], crate::name!("government_plaza"))
            });
            let tier = mine.iter().any(|cid| {
                self.cities[cid].buildings.iter().any(|built| {
                    matches!(
                        built.as_str(),
                        "ancestral_hall" | "audience_chamber" | "warlords_throne"
                    )
                })
            });
            eprintln!(
                "AG|{}|{}|{pid}|{}|{:?}|{:?}|{}|{:?}",
                self.seed,
                self.turn,
                self.exp_gets(pid) as u8,
                self.players[pid].age,
                self.players[pid].dedications,
                self.players[pid].gp_claimed.values().sum::<i64>(),
                self.players[pid].gp_claimed
            );
            // What a card that doubles the hubs' and harbours' adjacency is worth now:
            // the bonus without it, whether Free Inquiry pays it again as Science,
            // and the cards in hand.
            let mut bare = [0.0_f64; 4];
            for cid in &mine {
                let city = &self.cities[cid];
                for (&district, &pos) in &city.districts {
                    let slot = match self.district_family(district).as_str() {
                        "commercial_hub" => 0,
                        "harbor" => 1,
                        "campus" => 2,
                        "theater_square" => 3,
                        _ => continue,
                    };
                    if !self.district_is_active(city, district, pos) {
                        continue;
                    }
                    let spec = &self.rules.districts[&district].yields;
                    let paid = self.district_yields_for_city(city, district, pos, None);
                    bare[slot] += match slot {
                        0 | 1 => paid.gold - spec.gold,
                        2 => paid.science - spec.science,
                        _ => paid.culture - spec.culture,
                    };
                }
            }
            let has =
                |card: &str| self.players[pid].policies.iter().any(|held| *held == card) as u8;
            eprintln!(
                "FI|{}|{}|{pid}|{}|{:.1}|{:.1}|{:.1}|{:.1}|{}|{}|{}|{}|{:?}",
                self.seed,
                self.turn,
                self.dedication_active(pid, "free_inquiry") as u8,
                bare[0],
                bare[1],
                bare[2],
                bare[3],
                has("town_charters"),
                has("naval_infrastructure"),
                has("natural_philosophy"),
                has("aesthetics"),
                self.players[pid].policies
            );
            eprintln!(
                "PZ|{}|{}|{pid}|{}|{}|{}|{}",
                self.seed,
                self.turn,
                self.exp_gets(pid) as u8,
                plaza as u8,
                tier as u8,
                self.trade_capacity(pid)
            );
        }
        if self.planning_role == PlanningRole::Off
            && self.players[pid].is_major()
            && (has("price") || LOG.get().copied().unwrap_or(false))
        {
            self.exp_note_lowest_prices(pid, has("price") && self.exp_gets(pid));
        }
        // What each city has in hand early on, and the Settlers afield.
        if LOG.get().copied().unwrap_or(false)
            && self.planning_role == PlanningRole::Off
            && self.players[pid].is_major()
            && (6..=48).contains(&self.turn)
        {
            let afield = self
                .player_unit_ids(pid)
                .into_iter()
                .filter(|uid| self.units[uid].kind == "settler")
                .count();
            let hands: Vec<String> = self
                .player_city_ids(pid)
                .iter()
                .map(|cid| {
                    let city = &self.cities[cid];
                    let item = city.queue.first().map_or_else(
                        || "-".to_string(),
                        |item| match item {
                            Item::Unit { unit } => unit.to_string(),
                            Item::Building { building } => building.to_string(),
                            Item::District { district, .. } => district.to_string(),
                            other => format!("{other:?}").chars().take(12).collect(),
                        },
                    );
                    format!(
                        "{}:{}:{:.0}",
                        item,
                        city.pop,
                        self.city_yields(*cid).production
                    )
                })
                .collect();
            eprintln!(
                "CV|{}|{}|{pid}|{}|{}|{:?}",
                self.seed,
                self.turn,
                self.players[pid]
                    .civics
                    .contains(&crate::name!("early_empire")) as u8,
                self.players[pid].civics.len(),
                self.players[pid].policies
            );
            eprintln!(
                "SQ|{}|{}|{pid}|{afield}|{}",
                self.seed,
                self.turn,
                hands.join(",")
            );
        }
        if mode.is_empty() || !self.exp_gets(pid) {
            return;
        }
        let cities = self.player_city_ids(pid);
        let Some(first) = cities.first().copied() else {
            return;
        };
        // A Golden Age when the Ancient era ends, whatever was earned.
        if has("golden") && self.world_era == 0 && self.turn >= 10 {
            let player = &mut self.players[pid];
            player.era_score = player.era_score.max(player.golden_age_threshold);
        }
        // One district project's worth, every six turns from turn 30 to 100: its
        // points, or its price in Production for the capital's build.
        if (has("gpp") || has("prod") || has("prodnew") || has("foodnew"))
            && (30..=100).contains(&self.turn)
            && self.turn % 6 == 0
        {
            let best = [
                ("commercial_hub", "commercial_hub_investment", "merchant"),
                ("campus", "campus_research_grants", "scientist"),
                ("industrial_zone", "industrial_zone_logistics", "engineer"),
            ]
            .into_iter()
            .filter(|(family, ..)| {
                cities
                    .iter()
                    .any(|cid| self.city_has_district_family(&self.cities[cid], Name::new(family)))
            })
            .map(|(_, project, kind)| {
                let held = self.players[pid].gpp.get(kind).copied().unwrap_or(0.0);
                (self.gp_cost(pid, kind) - held, project, kind)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, project, kind)) = best {
                let points = self
                    .project_completion_gpp_awards(pid, project)
                    .get(kind)
                    .copied()
                    .unwrap_or(0.0);
                let price = self.item_cost_for_city(
                    pid,
                    first,
                    &Item::Project {
                        project: Name::new(project),
                    },
                );
                if *LOG.get().unwrap_or(&false) {
                    eprintln!(
                        "GP|{}|{}|{pid}|{kind}|{points}|{price}",
                        self.seed, self.turn
                    );
                }
                if has("gpp") {
                    *self.players[pid].gpp.entry(kind.to_string()).or_insert(0.0) += points;
                } else {
                    let smallest = cities
                        .iter()
                        .copied()
                        .min_by_key(|cid| (self.cities[cid].pop, std::cmp::Reverse(*cid)))
                        .unwrap_or(first);
                    let into = if has("prod") { first } else { smallest };
                    if *LOG.get().unwrap_or(&false) {
                        eprintln!(
                            "GC|{}|{}|{pid}|{}",
                            self.seed, self.turn, self.cities[&into].pop
                        );
                    }
                    if let Some(city) = self.cities.get_mut(&into) {
                        if has("foodnew") {
                            city.food += price;
                        } else {
                            city.production += price;
                        }
                    }
                }
            }
        }
        // An early card's worth until the seat holds the card itself.
        for (arm, card, from) in [
            ("colo", "colonization", 20),
            ("urban", "urban_planning", 10),
        ] {
            if !has(arm)
                || !(from..60).contains(&self.turn)
                || self.players[pid].policies.iter().any(|held| *held == card)
            {
                continue;
            }
            let mut given = 0.0;
            for cid in &cities {
                let on_settler = matches!(
                    self.cities[cid].queue.first(),
                    Some(Item::Unit { unit }) if *unit == "settler"
                );
                let extra = match arm {
                    "colo" if on_settler => 0.5 * self.city_yields(*cid).production,
                    "urban" => 1.0,
                    _ => continue,
                };
                if let Some(city) = self.cities.get_mut(cid) {
                    city.production += extra;
                    given += extra;
                }
            }
            if *LOG.get().unwrap_or(&false) {
                eprintln!("CG|{}|{}|{pid}|{arm}|{given:.1}", self.seed, self.turn);
            }
        }
        // The price of a Settler, four times early on, spent on one kind of thing.
        if matches!(self.turn, 14 | 20 | 26 | 32) && mode.contains("inv_") {
            let settler = Item::Unit {
                unit: crate::name!("settler"),
            };
            let purse = self.item_cost_for_city(pid, first, &settler);
            if has("inv_prod") {
                if let Some(city) = self.cities.get_mut(&first) {
                    city.production += purse;
                }
                if *LOG.get().unwrap_or(&false) {
                    eprintln!("IV|{}|{}|{pid}|capital|{purse}", self.seed, self.turn);
                }
            } else {
                let kept = self.players[pid]
                    .counters
                    .get("exp_purse")
                    .copied()
                    .unwrap_or(0);
                let mut left = purse + kept as f64;
                let wanted: Vec<Item> = if has("inv_settler") {
                    vec![settler]
                } else if has("inv_builder") {
                    vec![Item::Unit {
                        unit: crate::name!("builder"),
                    }]
                } else {
                    ["monument", "granary"]
                        .into_iter()
                        .map(|name| Item::Building {
                            building: Name::new(name),
                        })
                        .collect()
                };
                for _ in 0..6 {
                    let mut by_size = self.player_city_ids(pid);
                    by_size.sort_by_key(|cid| (std::cmp::Reverse(self.cities[cid].pop), *cid));
                    let next = wanted.iter().find_map(|item| {
                        by_size
                            .iter()
                            .copied()
                            .find(|cid| self.can_produce(pid, *cid, item))
                            .map(|cid| (cid, item.clone()))
                    });
                    let Some((cid, item)) = next else {
                        break;
                    };
                    let price = self.item_cost_for_city(pid, cid, &item);
                    if price > left || !self.complete_item(pid, cid, &item) {
                        break;
                    }
                    left -= price;
                    if *LOG.get().unwrap_or(&false) {
                        eprintln!("IV|{}|{}|{pid}|{:?}|{price}", self.seed, self.turn, item);
                    }
                }
                self.players[pid]
                    .counters
                    .insert("exp_purse".to_string(), left as i64);
            }
        }
        if has("routes") && self.turn >= 20 {
            let bare = cities
                .iter()
                .filter(|cid| {
                    !self.cities[*cid].buildings.iter().any(|built| {
                        self.rules
                            .buildings
                            .get(built)
                            .is_some_and(|spec| spec.trade_route_capacity > 0)
                    })
                })
                .count() as i64;
            let counters = &mut self.players[pid].counters;
            let given = counters.get("exp_free_slots").copied().unwrap_or(0);
            *counters.entry("exp_free_slots".to_string()).or_insert(0) = bare;
            *counters
                .entry("great_person_trade_capacity".to_string())
                .or_insert(0) += bare - given;
            let idle = self
                .player_unit_ids(pid)
                .into_iter()
                .filter(|uid| self.units[uid].kind == "trader")
                .count() as i64;
            let short = self.trade_capacity(pid) - self.active_routes(pid) - idle;
            let home = self.cities[&first].pos;
            for _ in 0..short.clamp(0, 2) {
                self.place_new_unit("trader", pid, home);
            }
        }
        if has("plaza") {
            let family = crate::name!("government_plaza");
            let holder = cities
                .iter()
                .copied()
                .find(|cid| self.city_has_district_family(&self.cities[cid], family));
            if let Some(cid) = holder {
                let hall = Item::Building {
                    building: crate::name!("ancestral_hall"),
                };
                if self.can_produce(pid, cid, &hall) {
                    self.complete_item(pid, cid, &hall);
                }
                return;
            }
            for cid in cities {
                let best = self
                    .district_sites(cid, family)
                    .iter()
                    .copied()
                    .map(|pos| (self.district_yields(family, pos).total(), pos))
                    .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
                if let Some((_, pos)) = best {
                    let plaza = Item::District {
                        district: family,
                        pos,
                    };
                    if self.can_produce(pid, cid, &plaza) && self.complete_item(pid, cid, &plaza) {
                        return;
                    }
                }
            }
        }
    }

    /// EXPERIMENT, never merged: the lowest price each specialty district has
    /// had since this city's slot stood open, which is what placing it early
    /// would have locked in. `on` makes the city pay it (`exp_locked_price`).
    fn exp_note_lowest_prices(&mut self, pid: usize, on: bool) {
        if on {
            self.players[pid]
                .counters
                .insert("exp_price_on".to_string(), 1);
        }
        let kinds: Vec<(Name, f64)> = self
            .rules
            .districts
            .iter()
            .filter(|(_, spec)| spec.specialty && self.unlocked(pid, &spec.tech, &spec.civic))
            .map(|(name, _)| *name)
            .collect::<Vec<_>>()
            .into_iter()
            .map(|name| (name, self.district_cost_for_placement(pid, name.as_str())))
            .collect();
        for cid in self.player_city_ids(pid) {
            let city = &self.cities[&cid];
            let open = self.city_specialty_district_capacity(city)
                > self.city_specialty_district_count(city) + self.city_foundation_count(city, None);
            let head = format!("exp_lock|{cid}|");
            let counters = &mut self.players[pid].counters;
            if !open {
                // No slot, no price to lock: far above any real one.
                for (name, _) in &kinds {
                    counters.insert(format!("{head}{name}"), 1_000_000);
                }
                continue;
            }
            for (name, price) in &kinds {
                let low = counters
                    .entry(format!("{head}{name}"))
                    .or_insert(*price as i64);
                *low = (*low).min(*price as i64);
            }
        }
    }

    /// EXPERIMENT, never merged: see `exp_note_lowest_prices`.
    pub(in crate::game) fn exp_locked_price(
        &self,
        pid: usize,
        cid: u32,
        district: Name,
    ) -> Option<f64> {
        self.players[pid]
            .counters
            .get(&format!("exp_lock|{cid}|{district}"))
            .map(|price| *price as f64)
    }

    /// Only the turn processing that finished a district holds it back from
    /// the discount's total (`compare_every_district_family`).
    fn forget_districts_finished(&mut self, pid: usize) {
        if !self.players[pid].district_families_finished_now.is_empty() {
            self.players[pid].district_families_finished_now.clear();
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
            if target_cost > 0.0
                && !target_already_committed
                && !self.rules.parameters.strategic_resources_are_sources
            {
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
                self.give_off_carbon(pid, Name::new(resource), target_cost, Burner::Unit);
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
        self.process_city_carrying(pid, cid, None)
    }

    fn process_city_carrying(
        &mut self,
        pid: usize,
        cid: u32,
        mut carried: Option<&mut CarriedAnswers>,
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
        if let Some(Item::Wonder { wonder, pos }) = self.cities[&cid].queue.first().cloned() {
            self.begin_wonder(cid, wonder, pos);
        }
        if let Some(memo) = carried.as_deref_mut() {
            if memo.good
                && (self.cities.generation() != pre_cities_gen
                    || self.map.tiles.write_chain() != pre_wc
                    || self.players.epoch_beyond_sight() != pre_players_epoch)
            {
                memo.forget();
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
        let (ys, surplus) = if let Some(saved) = carried.as_deref_mut() {
            let reused = saved.good;
            let (ys, surplus) = {
                let _memo = self.city_yields_query_memo();
                if reused {
                    self.memo.swap(&saved.tables, NEXT_CITY);
                }
                let result = self.city_turn_yields(pid, cid);
                self.memo.swap(&saved.tables, NEXT_CITY);
                saved.good = true;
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
        self.stop_work_on_pillaged_ground(cid);
        let (repair_project, paid_before, production_multiplier, queue_non_empty) = {
            let city = &self.cities[&cid];
            let head = city.queue.first();
            let repair_project = matches!(
                head,
                Some(Item::Project { project }) if project == "repair_outer_defenses"
            );
            let production_multiplier = self.item_prod_mult(pid, cid, head);
            (
                repair_project,
                city.production - Self::leftover_production(city),
                production_multiplier,
                head.is_some(),
            )
        };
        let base_produced = ys.production;
        {
            let produced = base_produced * production_multiplier;
            if repair_project {
                if self.wall_repair_on_offer(&self.cities[&cid]) {
                    let whole = self.city_max_wall_hp(&self.cities[&cid]);
                    let broken = self.broken_wall(&self.cities[&cid]);
                    let price = self.wall_repair_price(&self.cities[&cid]);
                    let forts: Vec<_> = self.defending_districts(&self.cities[&cid]).collect();
                    let a_point_mends = self.rules.parameters.combat_heal_city_outer_defenses;
                    let city = self.cities.get_mut(&cid).unwrap();
                    city.production += produced;
                    city.leftover_production = 0.0;
                    // Ten points of wall to a point of Production
                    // (`COMBAT_HEAL_CITY_OUTER_DEFENSES`): live T12 Deity,
                    // 2026-12-23, a city making 6.9 went 144, 75, 6, 0. Every
                    // one of 62 logged repair turns begun on another item and
                    // not hit again fits (2026-12-18..24).
                    let mendable = (city.production * a_point_mends).floor() as i32;
                    let mended = mendable.min(broken);
                    let mend = |wall_hp: i32| wall_hp + mended.min((whole - wall_hp).max(0));
                    city.wall_hp = mend(city.wall_hp);
                    // Whole points of wall, and what is short of one is lost.
                    city.production = 0.0;
                    if mended == broken {
                        let plain = base_produced * production_multiplier.min(1.0);
                        city.production = Self::production_left_over(0.0, plain, price);
                        city.leftover_production = city.production;
                        city.queue.remove(0);
                        mutated_yield_inputs = true;
                    }
                    for mut fort in forts {
                        fort.wall_hp = mend(fort.wall_hp);
                        self.set_defending_district_state(cid, fort);
                    }
                }
            } else if queue_non_empty {
                let city = self.cities.get_mut(&cid).unwrap();
                city.production += produced;
                city.leftover_production = 0.0;
            } else {
                // A city without a build keeps the turn for its next one.
                let city = self.cities.get_mut(&cid).unwrap();
                city.production += base_produced;
                city.leftover_production = city.production;
            }
        }
        self.leave_a_held_site(cid);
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
        let mut finished = None;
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
                finished = Some(item);
            } else if self.cities[&cid].queue.first() == Some(&item) {
                // A completed unit waiting for an open placement tile
                // does not bank more Production every turn.
                self.cities.get_mut(&cid).unwrap().production = cost;
            }
        }
        // The build comes first and the growth after it (`33445c` in the library). A
        // placed Settler has already taken its citizen: the smaller city works for its
        // Food, even when it grows straight back.
        let surplus = if self.cities[&cid].pop < pop {
            self.city_turn_yields(pid, cid).1
        } else {
            finished
                .and_then(|item| self.surplus_with_the_new(pid, cid, &item, ys.food))
                .unwrap_or(surplus)
        };
        self.bank_city_food(cid, surplus);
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
                if self.expand_borders(cid) {
                    self.cities.get_mut(&cid).unwrap().border_tiles_grown += 1;
                }
                mutated_yield_inputs = true;
            }
        }
        if let Some(memo) = carried {
            if memo.good
                && (mutated_yield_inputs
                    || self.cities[&cid].pop != pop
                    || self.map.tiles.write_chain() != wc_mid
                    || self.cities.len() != cities_len_mid
                    || self.players.epoch_beyond_sight() != players_epoch_mid
                    || self.units.sight_epoch() != units_epoch_mid)
            {
                memo.forget();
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
        if need_city_heal {
            self.tally_city_mending(pid, heal_city);
        }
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
