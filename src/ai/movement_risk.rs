//! Movement pays for the enemy's next turn, not just adjacent enemies.
//! City-shot sharing is a planning allowance, never a reduction in the
//! conservative damage used to price losing an individual unit.
use super::{AttackEnvelopes, BasicAi, EnvelopeReach, COMBAT_ROLL_MAX};
use crate::game::{effective_strength, Game};
use crate::shared_sort::SharedSort;
use crate::Pos;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

mod strike_projection;
use strike_projection::{MovementReachCache, Projections};

pub(super) struct MovementRiskFrame {
    envelopes: Projections,
    target_city: Option<u32>,
    target: Pos,
    assault_positions: BTreeSet<Pos>,
    assault_units: BTreeSet<u32>,
    ready: usize,
}

thread_local! {
    static MOVEMENT_REACH: std::cell::RefCell<MovementReachCache> = std::cell::RefCell::new(MovementReachCache::default());
}

fn assign_assault_position(
    uid: u32,
    options: &BTreeMap<u32, Vec<Pos>>,
    assigned: &mut BTreeMap<Pos, u32>,
    visited: &mut BTreeSet<Pos>,
) -> bool {
    for position in &options[&uid] {
        if !visited.insert(*position) {
            continue;
        }
        let previous = assigned.get(position).copied();
        if previous.is_none_or(|other| assign_assault_position(other, options, assigned, visited)) {
            assigned.insert(*position, uid);
            return true;
        }
    }
    false
}

impl EnvelopeReach {
    /// The two forecasts can disagree on transit, siege and movement spent
    /// on the way. Keep their full union. Both callers normally supply
    /// sorted sets, so do not re-sort the combined result for every enemy.
    pub(super) fn including_strikes(raw: Option<&Arc<Self>>, mut strikes: Vec<Pos>) -> Arc<Self> {
        let Some(raw) = raw else {
            return Arc::new(Self::from_tiles(strikes));
        };
        let tiles = raw.as_slice();
        if strikes.is_empty() || tiles == strikes {
            return Arc::clone(raw);
        }
        if strikes.windows(2).any(|pair| pair[0] >= pair[1]) {
            strikes.sort_unstable();
            strikes.dedup();
        }
        let mut union = Vec::with_capacity(tiles.len() + strikes.len());
        let (mut left, mut right) = (tiles, strikes.as_slice());
        while let (Some(&a), Some(&b)) = (left.first(), right.first()) {
            union.push(a.min(b));
            if a <= b {
                left = &left[1..];
            }
            if b <= a {
                right = &right[1..];
            }
        }
        union.extend_from_slice(left);
        union.extend_from_slice(right);
        if union.len() == tiles.len() {
            Arc::clone(raw)
        } else {
            Arc::new(Self::from_shared_tiles(union.into()))
        }
    }
}

impl BasicAi {
    pub(super) fn movement_risk_frame(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        target: Pos,
    ) -> MovementRiskFrame {
        self.movement_risk_frame_for_group(g, pid, uid, target, None)
    }

    pub(super) fn movement_risk_frame_for_group(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        target: Pos,
        members: Option<&[u32]>,
    ) -> MovementRiskFrame {
        let target_city = g.city_at(target).filter(|cid| {
            let city = &g.cities[cid];
            city.owner != pid
                && g.is_at_war(pid, city.owner)
                && city.wall_hp > 0
                && (g.players[pid].explored.contains(&target) || g.player_can_see(pid, target))
                && g.wdist(g.units[&uid].pos, target) <= 6
        });
        let envelopes = if target_city.is_none() && !self.envelope_cache_across_own_moves {
            if let Some(unit) = g.units.get(&uid) {
                MOVEMENT_REACH.with(|slot| {
                    slot.borrow_mut()
                        .project_for_disk(self, g, pid, unit.pos, 1, target)
                })
            } else {
                MOVEMENT_REACH.with(|slot| slot.borrow_mut().project(self, g, pid))
            }
        } else {
            MOVEMENT_REACH.with(|slot| slot.borrow_mut().project(self, g, pid))
        };
        let mut assault_positions = BTreeSet::new();
        let mut assault_units = BTreeSet::new();
        let mut ready = 0;
        if let Some(cid) = target_city {
            let city = &g.cities[&cid];
            let mut options = BTreeMap::new();
            // Reserve distinct legal endpoints. Three units that all need the
            // same gap in a mountain pass are not three simultaneous entrants.
            for friend in g.units.values() {
                if friend.owner != pid
                    || friend.hp < 60
                    || members.is_some_and(|ids| !ids.contains(&friend.id))
                    || g.wdist(friend.pos, target) > 6
                {
                    continue;
                }
                let spec = &g.rules.units[friend.kind];
                if spec.class != "military"
                    || !(spec.is_melee_capable() || spec.has_ranged_attack())
                    || g.is_embarked(friend)
                {
                    continue;
                }
                let range = if spec.has_ranged_attack() {
                    g.unit_attack_range(friend.id)
                } else {
                    1
                };
                let sea = spec.domain.as_deref() == Some("sea");
                let mut candidates: Vec<(i32, Pos)> = Vec::new();
                let mut push_if_valid = |pos: Pos| {
                    let dist = g.wdist(pos, target);
                    if dist > 0
                        && dist <= range
                        && Self::city_centre_strikes(g, pid, city, pos)
                        && g.city_at(pos).is_none()
                        && g.defending_district_at(pos).is_none()
                        && g.line_of_sight_from(pos, target)
                        && (sea || !g.map.get(pos).is_some_and(|t| g.rules.is_water(t)))
                        && Self::movement_hazard_damage(g, pid, pos) == 0.0
                        && envelopes.damage(g, pid, friend.id, pos).total * COMBAT_ROLL_MAX
                            < f64::from(friend.hp - 15)
                    {
                        candidates.push((dist, pos));
                    }
                };
                push_if_valid(friend.pos);
                for pos in g.reachable(friend.id) {
                    push_if_valid(pos);
                }
                if candidates.len() > 1 {
                    candidates.sort_unstable();
                }
                let positions: Vec<Pos> = candidates.into_iter().map(|(_, pos)| pos).collect();
                options.insert(friend.id, positions);
            }
            let mut assigned = BTreeMap::new();
            for id in options.keys() {
                assign_assault_position(*id, &options, &mut assigned, &mut BTreeSet::new());
            }
            assault_positions.extend(assigned.keys().copied());
            assault_units.extend(assigned.values().copied());
            ready = assigned.len();
            let capture_ready = assault_units.iter().any(|id| {
                g.rules.units[g.units[id].kind].is_melee_capable()
                    && g.unit_can_melee_target_domain(*id, target)
            });
            if !capture_ready || (ready < 3 && city.wall_hp > 20 && city.hp > 60) {
                ready = 0;
            }
        }
        MovementRiskFrame {
            envelopes,
            target_city,
            target,
            assault_positions,
            assault_units,
            ready,
        }
    }

    /// Route orders (including civilian travel) compare holding and legal
    /// alternatives under the same damage budget as tactical movement. Leave
    /// completely quiet routes on the existing inexpensive pathing fallback.
    pub(super) fn risk_aware_route_step(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        target: Pos,
        stop_range: i32,
    ) -> Option<bool> {
        if self.legacy_movement {
            return None;
        }
        let here = g.units.get(&uid)?.pos;
        if g.wdist(here, target) <= stop_range {
            return None;
        }
        // Founding consumes the settler before any enemy reply. Price the
        // real completion, not a civilian left on the founding tile overnight.
        if g.units[&uid].kind == crate::name!("settler")
            && g.can_move(uid, target)
            && Self::movement_hazard_damage(g, pid, target) == 0.0
        {
            let mut future = g.speculative_clone();
            if future
                .apply(
                    pid,
                    &crate::game::Action::Move {
                        unit: uid,
                        to: target,
                    },
                )
                .is_ok()
                && future.units[&uid].moves_left > 0.0
                && future.can_found_city(uid)
            {
                return Some(self.path_move(g, pid, uid, target));
            }
        }
        let route_escape = self.live_livelock_route_escape(uid);
        // Fast quiet-disk exit: when no livelock escape is active and no hazard,
        // hostile city/district bombardment, or hostile combatant can possibly
        // reach `here` or any adjacent tile, skip building `MovementRiskFrame`,
        // `enemy_attack_envelopes`, and per-neighbor `can_move` checks.
        if !route_escape && !self.envelope_cache_across_own_moves {
            let nbrs = g.nbrs(here);
            let any_hazard = Self::movement_hazard_damage(g, pid, here) > 0.0
                || nbrs
                    .iter()
                    .any(|&pos| Self::movement_hazard_damage(g, pid, pos) > 0.0);
            if !any_hazard
                && strike_projection::MovementReachCache::any_hostile_combatant_can_reach_disk(
                    g, pid, here, 1,
                ) == Some(false)
            {
                let mut war = crate::ai::WarMemo::new(g, pid);
                let any_hostile_city_fire = g.cities.values().any(|city| {
                    city.owner != pid
                        && (city.wall_hp > 0 || Self::may_fire_from_district(city))
                        && war.at_war_with(city.owner)
                        && ((city.wall_hp > 0 && g.wdist_capped(city.pos, here, 3) <= 3)
                            || (Self::may_fire_from_district(city)
                                && g.defending_districts(city).any(|d| {
                                    d.hp > 0
                                        && d.wall_hp > 0
                                        && !d.pillaged
                                        && g.wdist_capped(d.pos, here, 3) <= 3
                                })))
                });
                if !any_hostile_city_fire {
                    return None;
                }
            }
        }
        let risk = self.movement_risk_frame(g, pid, uid, target);
        let mut candidates: Vec<Pos> = g
            .nbrs(here)
            .into_iter()
            .filter(|pos| g.can_move(uid, *pos))
            .collect();
        if !std::iter::once(&here).chain(candidates.iter()).any(|pos| {
            Self::anything_can_reach_from(g, pid, *pos, risk.envelopes.attackers(g, pid, *pos))
        }) && !route_escape
        {
            return None;
        }
        let routed = g
            .route_step(uid, target, stop_range)
            .filter(|pos| g.can_move(uid, *pos));
        let route_escape = route_escape && routed.is_some();
        if let Some(pos) = routed {
            if !candidates.contains(&pos) {
                candidates.push(pos);
            }
        }
        let prefer_dry =
            self.come_ashore && g.rules.units[g.units[&uid].kind].domain.as_deref() != Some("sea");
        let score = |pos| {
            let distance = g.wdist(pos, target);
            // A routed detour is actual progress even if hex distance grows.
            let progress = if Some(pos) == routed {
                distance.min(g.wdist(here, target) - 1)
            } else {
                distance
            };
            -3.0 * f64::from(progress) + risk.score(g, pid, uid, pos, self.w.mv_threat)
                - if prefer_dry && g.map.get(pos).is_some_and(|t| g.rules.is_water(t)) {
                    super::WATER_MARCH_PENALTY
                } else {
                    0.0
                }
                + self.livelock_penalty(uid, pos)
                + if route_escape && Some(pos) == routed {
                    super::LIVELOCK_ESCAPE_VALUE
                } else {
                    0.0
                }
        };
        let stay = score(here);
        // Each candidate is scored once. `score` prices every enemy envelope
        // against the tile, and a comparator that asked it again on both
        // sides of every comparison was 3% of a whole game's CPU. The order
        // and the hold test read the same numbers.
        let mut scored: Vec<(Pos, f64)> = candidates
            .into_iter()
            .map(|pos| (pos, score(pos)))
            .collect();
        scored.sort_by_shared(|(a, left), (b, right)| right.total_cmp(left).then(a.cmp(b)));
        let candidates: Vec<Pos> = scored
            .into_iter()
            .take_while(|(_, value)| self.move_beats_holding(g, uid, *value, stay))
            .map(|(pos, _)| pos)
            .collect();
        for pos in candidates {
            if self.path_move(g, pid, uid, pos) {
                return Some(true);
            }
            if route_escape
                && Some(pos) == routed
                && self.tactical_apply_livelock_route_escape(g, pid, uid, pos)
            {
                return Some(true);
            }
        }
        Some(false)
    }

    /// Known hazards only. Random future eruptions/floods are not observations.
    /// Fires are host features: shipped GranColombia_Maya_Expansion2.xml
    /// UNIT_DAMAGE_LAND rows 341/347 give 50..101 HP; 75 is the planning mean.
    pub(super) fn movement_hazard_damage(g: &Game, pid: usize, position: Pos) -> f64 {
        let Some(tile) = g.map.get(position) else {
            return 0.0;
        };
        let burning = matches!(
            tile.feature.as_deref(),
            Some("burning_forest" | "burning_jungle")
        );
        if tile.fallout_until <= g.turn && !burning && g.storms.is_empty() {
            return 0.0;
        }
        // What reaches the plot is summed before the seat's sight is asked:
        // a plot nothing reaches is safe whether it is seen or not, and one
        // storm anywhere used to cost a sight lookup for every plot priced.
        // The frame is read once, and only if something reaches.
        let frame = std::cell::OnceCell::new();
        let sees = |at: Pos| g.sees(frame.get_or_init(|| g.player_vision_frame(pid)), at);
        let mut damage = if g.fallout_at(position) {
            f64::from(Game::FALLOUT_UNIT_DAMAGE)
        } else {
            0.0
        };
        // A storm covers four to eight tiles a turn and the wind chooses among
        // three ways at each. Below one chance in four of being struck the
        // plot is taken for safe, or a whole province would stand still.
        let storms: Vec<(&crate::game::Storm, f64)> = g
            .storms
            .iter()
            .map(|storm| (storm, g.storm_strike_chance(storm, position)))
            .filter(|(_, chance)| *chance >= 0.25)
            .collect();
        if burning || !storms.is_empty() {
            let immune = tile
                .owner_city
                .and_then(|cid| g.cities.get(&cid))
                .is_some_and(|city| {
                    g.governor_effect(city.owner, city.id, "disaster_immunity") > 0.0
                });
            if !immune {
                if burning {
                    damage += 75.0;
                }
                for (storm, chance) in storms {
                    if sees(storm.pos) {
                        damage += chance
                            * f64::from(g.storm_harm(&storm.kind, pid, position))
                            * g.rules.disasters[&storm.kind]
                                .damage(storm.severity)
                                .expected_land_damage();
                    }
                }
            }
        }
        if damage == 0.0 || !sees(position) {
            return 0.0;
        }
        damage
    }
}

impl MovementRiskFrame {
    pub(super) fn retain_enemies(&mut self, visible: impl Fn(u32) -> bool) {
        self.envelopes.retain(visible);
    }

    /// Expected damage over the next enemy turn. Exploration can accept
    /// wounds, but a lost Scout cannot make use of the ground it discovers.
    pub(super) fn lethal_reply(&self, g: &Game, pid: usize, uid: u32, tile: Pos) -> bool {
        self.envelopes.damage(g, pid, uid, tile).total >= f64::from(g.units[&uid].hp)
    }

    fn attack_reward(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        unit: &crate::game::Unit,
        spec: &crate::rules::UnitSpec,
        position: Pos,
    ) -> f64 {
        if spec.class != "military" {
            return 0.0;
        }
        let is_ranged = spec.has_ranged_attack();
        let range = if is_ranged {
            g.unit_attack_range(uid)
        } else if spec.is_melee_capable() {
            1
        } else {
            return 0.0;
        };
        let distance = g.wdist(position, self.target);
        if distance == 0 || distance > range + 1 {
            return 0.0;
        }
        let Some(enemy) = g
            .unit_ids_at(self.target)
            .iter()
            .filter_map(|id| g.units.get(id))
            .find(|enemy| {
                g.is_at_war(pid, enemy.owner)
                    && g.unit_visible_to(enemy.id, pid)
                    && self.envelopes.includes(enemy.id)
            })
        else {
            return 0.0;
        };
        if !is_ranged && !g.unit_can_melee_target_domain(uid, self.target) {
            return 0.0;
        }
        if is_ranged
            && distance <= range
            && !g.unit_has_line_of_sight_from(uid, position, self.target)
        {
            return 0.0;
        }
        let mut attacker = unit.clone();
        attacker.pos = position;
        if position != unit.pos {
            attacker.fortify_turns = 0;
            attacker.fortified = false;
        }
        if g.is_embarked(&attacker) {
            return 0.0;
        }
        let attack = if is_ranged {
            g.unit_ranged_attack_strength(&attacker)
        } else {
            g.unit_strength(&attacker, false)
        };
        let defense = g.unit_strength(enemy, true) + g.tile_defense_bonus(enemy.pos);
        let damage = crate::game::blow_centre(
            effective_strength(attack, attacker.hp),
            effective_strength(defense, enemy.hp),
        )
        .clamp(1.0, f64::from(enemy.hp.max(1)));
        // Contact and the approach that opens it both have objective value.
        // This never reduces the independent loss-of-unit penalty below.
        damage * if distance <= range { 1.0 } else { 0.55 }
    }

    pub(super) fn score(&self, g: &Game, pid: usize, uid: u32, position: Pos, weight: f64) -> f64 {
        let unit = &g.units[&uid];
        let spec = &g.rules.units[unit.kind];
        let is_military = spec.class == "military";
        let hazard = BasicAi::movement_hazard_damage(g, pid, position);
        let mut incoming = self.envelopes.damage(g, pid, uid, position);
        if !is_military {
            // A stacked escort that can accompany this step takes the blows
            // first. Do not mistake the protected civilian for a lone unit;
            // a guard that can be killed is not protection from capture.
            if let Some(guard) = g
                .unit_ids_at(unit.pos)
                .iter()
                .filter_map(|id| g.units.get(id))
                .find(|guard| {
                    guard.owner == pid
                        && g.rules.units[guard.kind].class == "military"
                        && (guard.pos == position || g.reachable(guard.id).contains(&position))
                })
            {
                let cover = self.envelopes.damage(g, pid, guard.id, position);
                if cover.total * COMBAT_ROLL_MAX < f64::from(guard.hp - 15) {
                    incoming.total = cover.total * 0.1 + hazard * 0.9;
                    incoming.worst = (cover.worst * 0.1).max(hazard);
                }
            }
        }
        let total = incoming.total;
        let mut charged = total;
        let mut opening = 0.0;
        if self.ready > 0 && unit.hp >= 60 && self.assault_units.contains(&uid) {
            if let Some(city) = self.target_city.and_then(|cid| g.cities.get(&cid)) {
                if BasicAi::city_centre_strikes(g, pid, city, position)
                    && g.city_at(position).is_none()
                    && g.defending_district_at(position).is_none()
                {
                    let mut standing = unit.clone();
                    standing.pos = position;
                    if position != unit.pos {
                        standing.fortify_turns = 0;
                        standing.fortified = false;
                    }
                    let defense = effective_strength(
                        g.unit_strength(&standing, true) + g.tile_defense_bonus(position),
                        standing.hp,
                    );
                    let shot =
                        crate::game::expected_damage(g.city_ranged_strength(city.id), defense);
                    // Only the objective city's one shot is shared. Another
                    // city and its encampment keep their independent budgets.
                    charged -= shot * (1.0 - 1.0 / self.ready.min(6) as f64);
                    if self
                        .assault_positions
                        .iter()
                        .any(|endpoint| g.wdist(position, *endpoint) <= 1)
                    {
                        opening = 6.0;
                    }
                }
            }
        }
        let hp = f64::from(unit.hp.max(1));
        let wounds = 1.0 + (100.0 - hp).max(0.0) / 100.0;
        // Focus fire remains possible: never divide the loss penalty by the
        // number of friends. The highest roll of a single shot stays fatal.
        let worst = (incoming.worst * COMBAT_ROLL_MAX).max(hazard);
        let loss = ((total - hp * 0.65).max(0.0) / hp).powi(2) * 100.0
            + if worst >= hp { 100.0 } else { 0.0 };
        let escort = if position == self.target
            && is_military
            && g.unit_ids_at(position).iter().any(|id| {
                let civilian = &g.units[id];
                civilian.owner == pid && g.rules.units[civilian.kind].class != "military"
            }) {
            20.0
        } else {
            0.0
        };
        opening + escort + self.attack_reward(g, pid, uid, unit, spec, position)
            - weight.max(0.0) * charged.max(0.0) * wounds
            - loss
    }
}

#[cfg(test)]
mod tests;
