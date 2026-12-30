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

    /// PRIVATE, never pushed: `CIVVIS_EXP_FAITHLOG=1` follows the measured seat's religion.
    pub(super) fn exp_faith_on(&self, pid: usize) -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var_os("CIVVIS_EXP_FAITHLOG").is_some())
            && self.observed_by.is_none()
            && self.players[pid].is_major()
            && self.is_handicap_exempt(pid)
            && self.annexes_tiles_with_own_yields(pid)
    }

    /// Whose city a religious charge lands on, and what that city followed before it.
    pub(super) fn exp_religious_act(&self, action: &Action) -> String {
        let said = format!("{action:?}");
        let spread = said.starts_with("Spread");
        let fight = said.starts_with("Theolog") || said.starts_with("ReligiousAttack");
        if !spread && !fight && !said.starts_with("Condemn") && !said.starts_with("Evangel") && !said.starts_with("LaunchInq") {
            return String::new();
        }
        let id: u32 = said.split("unit: ").nth(1).and_then(|t| t.split(|c: char| !c.is_ascii_digit()).next()).and_then(|t| t.parse().ok()).unwrap_or(0);
        let Some(u) = self.units.get(&id) else { return said.split(' ').next().unwrap_or("").to_string() };
        let near = self.cities.values().min_by_key(|c| self.map.distance(c.pos, u.pos));
        let ours = u.religion.clone().unwrap_or_default();
        near.map_or(String::new(), |c| format!("P{:.0}v{:.0}p{} {} {} hp{} ch{} city{}of{} follows {:?}",
            c.pressure.get(ours.as_str()).copied().unwrap_or(0.0),
            c.pressure.iter().filter(|(f, _)| f.as_str() != ours.as_str()).map(|(_, v)| *v).fold(0.0_f64, f64::max), c.pop, said.split(' ').next().unwrap_or(""), u.kind, u.hp, u.charges, c.id, c.owner, self.city_religion(c)))
    }

    /// PRIVATE, never pushed: `CIVVIS_EXP_OCEAN=90` hands the measured seat Cartography that turn,
    /// `CIVVIS_EXP_EYES=90` the whole map, `CIVVIS_EXP_CT=1` logs what it knows every ten turns.
    fn exp_ocean(&mut self, pid: usize) {
        static SET: std::sync::OnceLock<[Option<u32>; 3]> = std::sync::OnceLock::new();
        let [ocean, eyes, log] = *SET.get_or_init(|| {
            ["CIVVIS_EXP_OCEAN", "CIVVIS_EXP_EYES", "CIVVIS_EXP_CT"].map(|k| std::env::var(k).ok().and_then(|v| v.parse().ok()))
        });
        if self.observed_by.is_some() || (ocean, eyes, log) == (None, None, None)
            || !self.is_handicap_exempt(pid) || !self.annexes_tiles_with_own_yields(pid) || !self.players[pid].is_major() {
            return;
        }
        let tech = crate::name!("cartography");
        if ocean == Some(self.turn) && !self.players[pid].techs.contains(&tech) {
            self.grant_free_technology(pid, tech);
        }
        if eyes.is_some_and(|t| self.turn >= t && self.turn % 10 == t % 10) {
            let all: Vec<Pos> = self.map.tiles.keys().copied().collect();
            for pos in all { self.players[pid].explored.insert(pos); }
        }
        if log.is_some() && self.turn % 10 == 0 && self.turn >= 60 {
            let faith = self.players[pid].religion.as_ref().map(|r| r.to_string()).unwrap_or_default();
            let mut rows = Vec::new();
            for q in 0..self.players.len() {
                if q == pid || !self.players[q].is_major() || !self.players[q].alive { continue; }
                let ids = self.player_city_ids(q);
                let known = ids.iter().filter(|c| self.players[pid].explored.contains(&self.cities[c].pos)).count();
                let on = ids.iter().filter(|c| self.city_religion(&self.cities[c]) == Some(faith.as_str())).count();
                rows.push(format!("{q}:{}:{known}:{on}:{}", u8::from(self.has_met(pid, q)), ids.len()));
            }
            let (mut n, mut ch) = (0, 0);
            for uid in self.player_unit_ids(pid) {
                let u = &self.units[&uid];
                if u.kind == "apostle" || u.kind == "missionary" { n += 1; ch += u.charges; }
            }
            eprintln!("CT\t{}\t{}\t{}\t{n}\t{ch}\t{}", self.seed, self.turn, u8::from(self.players[pid].techs.contains(&tech)), rows.join(" "));
        }
    }

    /// PRIVATE, never pushed: `CIVVIS_EXP_POINT=130` one Diplomatic point that turn,
    /// `CIVVIS_EXP_ASTRO=90` Astronomy that turn, for the measured seat.
    fn exp_point(&mut self, pid: usize) {
        static SET: std::sync::OnceLock<[Option<u32>; 2]> = std::sync::OnceLock::new();
        let [point, astro] = *SET.get_or_init(|| ["CIVVIS_EXP_POINT", "CIVVIS_EXP_ASTRO"].map(|k| std::env::var(k).ok().and_then(|v| v.parse().ok())));
        if self.observed_by.is_some() || !self.players[pid].is_major() || !self.is_handicap_exempt(pid) || !self.annexes_tiles_with_own_yields(pid) {
            return;
        }
        let tech = crate::name!("astronomy");
        if point == Some(self.turn) { self.players[pid].dvp += 1; }
        // PRIVATE: `CIVVIS_EXP_ALLY=1`: the Favor of a level-one alliance with every friend.
        if self.turn >= 80 && std::env::var_os("CIVVIS_EXP_ALLY").is_some() && self.players[pid].civics.contains(&crate::name!("civil_service")) {
            let friends = (0..self.players.len()).filter(|&q| q != pid && self.players[q].alive && self.players[q].is_major() && self.are_friends(pid, q)).count();
            self.players[pid].diplomatic_favor += friends as f64;
        }
        // PRIVATE: `CIVVIS_EXP_CIVIL=85`: Civil Engineering free that turn; STATUE lines when one stands.
        if std::env::var("CIVVIS_EXP_CIVIL").ok().and_then(|v| v.parse::<u32>().ok()) == Some(self.turn) {
            let civic = crate::name!("civil_engineering");
            if self.players[pid].civics.insert(civic) {
                self.players[pid].boosted_civics.remove(&civic);
                if self.players[pid].civic.as_deref() == Some(civic.as_str()) { self.players[pid].civic = None; self.players[pid].civic_progress = 0.0; }
                self.apply_tree_completion(pid, false, &civic, true);
            }
        }
        if std::env::var_os("CIVVIS_EXP_ENVOYLOG").is_some() && matches!(self.turn, 86 | 101 | 111 | 121 | 131 | 141 | 151) {
            let statue = crate::name!("statue_of_liberty");
            let owner = self.cities.values().find(|c| c.wonders.contains_key(&statue)).map(|c| if c.owner == pid { "ours" } else { "rival" });
            let harbors = self.cities.values().filter(|c| c.owner == pid && self.city_has_building_family(c, crate::name!("lighthouse"))).count();
            let ours = self.cities.values().filter(|c| c.owner == pid && matches!(c.queue.first(), Some(Item::Wonder { wonder, .. }) if *wonder == statue)).map(|c| self.city_yields(c.id).production).fold(0.0, f64::max);
            eprintln!("STATUE\t{}\t{}\t{}\t{}\t{harbors}\t{ours:.0}\t{}", self.seed, self.turn, self.players[pid].civics.contains(&crate::name!("civil_engineering")), owner.unwrap_or("none"), self.players[pid].dvp);
        }
        if astro == Some(self.turn) && !self.players[pid].techs.contains(&tech) { self.grant_free_technology(pid, tech); }
        if std::env::var_os("CIVVIS_EXP_ENVOYLOG").is_some() && matches!(self.turn, 91 | 111 | 131 | 151) {
            let plots = self.map.tiles.iter().filter(|(pos, t)| t.hills && t.owner_city.is_some_and(|c| self.cities.get(&c).is_some_and(|c| c.owner == pid && self.map.distance(c.pos, **pos) <= 3 && c.pos != **pos))
                && self.nbrs(**pos).iter().any(|n| self.map.tiles.get(n).is_some_and(|m| m.terrain.as_str().contains("mountain")))).count();
            let owner = self.cities.values().find(|c| c.wonders.contains_key(&crate::name!("potala_palace"))).map(|c| if c.owner == pid { "ours" } else { "rival" });
            let best = self.cities.values().filter(|c| c.owner == pid).map(|c| self.city_yields(c.id).production).fold(0.0, f64::max);
            eprintln!("POTALA\t{}\t{}\t{}\t{plots}\t{}\t{best:.0}", self.seed, self.turn, self.players[pid].techs.contains(&tech), owner.unwrap_or("none"));
        }
    }

    /// PRIVATE, never pushed: `CIVVIS_EXP_ENVOYLOG=1`: city-states met and led, envoys sent.
    fn exp_envoy_row(&self, pid: usize) {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ON.get_or_init(|| std::env::var_os("CIVVIS_EXP_ENVOYLOG").is_some())
            || self.observed_by.is_some() || self.turn % 20 != 11 || self.turn < 30
            || !self.players[pid].is_major() || !self.is_handicap_exempt(pid) || !self.annexes_tiles_with_own_yields(pid) {
            return;
        }
        let (mut met, mut led, mut sent, mut need) = (0, 0, 0, Vec::new());
        for m in self.players.iter().filter(|m| m.is_city_state() && m.alive && self.has_met(pid, m.id)) {
            let mine = self.envoys_at(pid, m.id);
            let best = self.players.iter().filter(|p| p.is_major() && p.id != pid).map(|p| self.envoys_at(p.id, m.id)).max().unwrap_or(0);
            met += 1; sent += mine;
            if self.suzerain_of(m.id) == Some(pid) { led += 1 } else { need.push((3.max(best + 1) - mine).max(1)); }
        }
        need.sort_unstable();
        eprintln!("ENVOY\t{}\t{}\t{met}\t{led}\t{sent}\t{}\t{:.0}\t{:.1}\t{need:?}", self.seed, self.turn, self.players[pid].envoys_free, self.players[pid].diplomatic_favor, self.favor_per_turn(pid));
    }

    fn exp_faith_row(&self, pid: usize) {
        if !self.exp_faith_on(pid) || self.turn % 5 != 0 || self.players[pid].religion.is_none() {
            return;
        }
        let ours = self.players[pid].religion.as_ref().map(|r| r.to_string()).unwrap_or_default();
        let mut units: std::collections::BTreeMap<String, (u32, i64, i64)> = Default::default();
        for uid in self.player_unit_ids(pid) {
            let u = &self.units[&uid];
            if ["missionary", "apostle", "inquisitor", "guru", "warrior_monk"].iter().any(|k| u.kind == *k) {
                let row = units.entry(u.kind.to_string()).or_default();
                row.0 += 1; row.1 += u.charges as i64; row.2 += u.hp as i64;
            }
        }
        let mut rivals = Vec::new();
        for q in 0..self.players.len() {
            if q == pid || !self.players[q].is_major() || !self.players[q].alive { continue; }
            let ids = self.player_city_ids(q);
            let on = ids.iter().filter(|c| self.city_religion(&self.cities[c]) == Some(ours.as_str())).count();
            let own = self.players[q].religion.as_ref().map(|r| r.to_string());
            let theirs = own.as_ref().map_or(0, |o| ids.iter().filter(|c| self.city_religion(&self.cities[c]) == Some(o.as_str())).count());
            rivals.push(format!("{}{}:{on}/{} own{theirs} met{} f{:.0}", if self.is_at_war(pid, q) { "WAR" } else { "" }, q, ids.len(), u8::from(self.has_met(pid, q)), self.players[q].faith) + if own.is_some() { " REL" } else { "" });
        }
        eprintln!("REL\t{}\t{}\tbank{:.0}\t{units:?}\t{}", self.seed, self.turn, self.players[pid].faith, rivals.join(" | "));
    }

    pub(super) fn begin_turn(&mut self, pid: usize) {
        self.exp_faith_row(pid);
        self.exp_ocean(pid);
        self.exp_envoy_row(pid);
        self.exp_point(pid);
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
