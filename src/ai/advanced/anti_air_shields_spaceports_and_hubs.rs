//! Opt-in gene `anti-air-shields-spaceports-and-hubs`: once any major enters
//! the Modern/Atomic air-and-nuclear era (or visible rival aircraft/aerodromes
//! appear), proactively train fuel-free ground anti-air units (`mobile_sam`
//! preferred, else `anti_air_gun`) for uncovered Spaceport cities, the
//! capital, and the top-Production core hub, and march idle ground anti-air
//! units onto uncovered shield cities so they intercept incoming bombers and
//! nuclear strikes (`Game::silo_missile_gets_through` and
//! `Game::air_interception_strength`).
//!
//! Off by default (`anti_air_shields_spaceports_and_hubs = false`) and gated on
//! `self.plays_planning_rules()` for exact frozen/legacy rival parity.

use super::bombed_city_raises_its_anti_air::{anti_air_item, ANTI_AIR_MIN_STRENGTH};
use super::*;
use crate::shared_sort::SharedSort;
use std::collections::BTreeSet;

/// World era from which air and nuclear strikes become a live strategic threat
/// (Modern = 5, Atomic = 6, Information = 7).
const SHIELD_WORLD_ERA: usize = 5;

/// Maximum number of core shield cities protected by this gene (Spaceports
/// first, then Capital, then top-Production hub).
const MAX_SHIELD_HUBS: usize = 3;

/// Maximum build turns for a proactive hub anti-air unit.
const SHIELD_BUILD_TURNS: f64 = 14.0;

fn is_ground_aa_spec(spec: &crate::rules::UnitSpec) -> bool {
    !matches!(spec.domain.as_deref(), Some("air" | "sea"))
        && spec.anti_air_strength >= ANTI_AIR_MIN_STRENGTH
}

impl AdvancedAi {
    pub fn enable_anti_air_shields_spaceports_and_hubs(&mut self) {
        self.anti_air_shields_spaceports_and_hubs = true;
    }

    pub fn disable_anti_air_shields_spaceports_and_hubs(&mut self) {
        self.anti_air_shields_spaceports_and_hubs = false;
    }

    /// Whether the public board shows an active air/nuclear threat era: Modern
    /// world era or later, or any visible hostile/rival major aircraft or
    /// Aerodrome on observed tiles. Uses only public Civ VI board state.
    pub(super) fn air_or_nuclear_threat_active(g: &Game, pid: usize) -> bool {
        if g.world_era >= SHIELD_WORLD_ERA {
            return true;
        }
        let saw_rival_aircraft = g.units.values().any(|unit| {
            unit.owner != pid
                && unit.hp > 0
                && g.players
                    .get(unit.owner)
                    .is_some_and(|player| player.alive && player.is_major())
                && g.rules.units[unit.kind].domain.as_deref() == Some("air")
                && g.unit_detected_by(unit, pid)
        });
        if saw_rival_aircraft {
            return true;
        }
        g.cities.values().any(|city| {
            city.owner != pid
                && g.players
                    .get(city.owner)
                    .is_some_and(|player| player.alive && player.is_major())
                && city.districts.iter().any(|(district, pos)| {
                    g.district_family(*district) == "aerodrome"
                        && g.players[pid].explored.contains(pos)
                })
        })
    }

    /// Up to [`MAX_SHIELD_HUBS`] priority shield cities: Spaceport cities
    /// first, then the original/current capital, then top-Production core hubs.
    pub(super) fn anti_air_shield_priority_cities(g: &Game, pid: usize) -> Vec<u32> {
        let mut ranked: Vec<(u8, f64, u32)> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| {
                let city = &g.cities[&cid];
                let tier = if Self::city_has_spaceport_commitment(g, cid) {
                    0
                } else if city.is_capital {
                    1
                } else {
                    2
                };
                let prod = g.city_yields(cid).production;
                (tier, prod, cid)
            })
            .collect();
        ranked.sort_by_shared(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| b.1.total_cmp(&a.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        ranked
            .into_iter()
            .take(MAX_SHIELD_HUBS)
            .map(|(_, _, cid)| cid)
            .collect()
    }

    fn hub_anti_air_unit_for_city(&self, g: &Game, pid: usize, cid: u32) -> Option<(Item, f64)> {
        let mut best: Option<(f64, f64, Name, Item)> = None;
        for (&name, spec) in &g.rules.units {
            if spec.class != "support"
                || !is_ground_aa_spec(spec)
                || spec.requires_resource.is_some()
            {
                continue;
            }
            let item = Item::Unit { unit: name };
            if !g.can_produce(pid, cid, &item) {
                continue;
            }
            let turns = self.production_build_turns(g, pid, cid, &item);
            if !turns.is_finite() || turns > SHIELD_BUILD_TURNS {
                continue;
            }
            if best.as_ref().is_none_or(|(aa, old_turns, old_name, _)| {
                spec.anti_air_strength > *aa
                    || (spec.anti_air_strength == *aa && (turns, name) < (*old_turns, *old_name))
            }) {
                best = Some((spec.anti_air_strength, turns, name, item));
            }
        }
        best.map(|(_, turns, _, item)| (item, turns))
    }

    fn total_ground_anti_air_committed(g: &Game, pid: usize) -> usize {
        let fielded = g
            .units
            .values()
            .filter(|unit| {
                unit.owner == pid && unit.hp > 0 && is_ground_aa_spec(&g.rules.units[unit.kind])
            })
            .count();
        let queued = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                g.cities[cid]
                    .queue
                    .first()
                    .is_some_and(|head| anti_air_item(g, head))
            })
            .count();
        fielded + queued
    }

    fn hub_anti_air_may_displace(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        head: &Item,
        plan: &StrategicPlan,
    ) -> bool {
        if anti_air_item(g, head)
            || Self::active_queue_is_defensive(g, head)
            || self.near_done_head_holds(g, pid, cid, plan, head)
            || self.capital_door_defender_holds(g, pid, cid, head)
            || self.post_peace_defender_holds(g, pid, head)
            || self.diplo_competition_holds(g, pid, cid, plan, head)
        {
            return false;
        }
        if matches!(head, Item::Project { project } if Game::is_space_race_project(project.as_str()))
        {
            return false;
        }
        if matches!(head, Item::District { district, .. } if g.district_family(*district) == "spaceport")
        {
            return false;
        }
        let cost = g.item_cost_for_city(pid, cid, head);
        let invested = g.item_invested_production(cid, head);
        !(cost > 0.0 && invested > 0.5 * cost)
    }

    /// Whether `item` at the head of `cid` is a hub anti-air unit claimed by
    /// `anti-air-shields-spaceports-and-hubs`.
    pub(super) fn hub_anti_air_holds(&self, g: &Game, pid: usize, cid: u32, item: &Item) -> bool {
        if !self.anti_air_shields_spaceports_and_hubs
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || !anti_air_item(g, item)
        {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || city.queue.first() != Some(item)
            || !Self::air_or_nuclear_threat_active(g, pid)
            || !g.can_produce(pid, cid, item)
        {
            return false;
        }
        let targets = Self::anti_air_shield_priority_cities(g, pid);
        targets.contains(&cid) && Self::anti_air_cover(g, pid, cid).is_none()
    }

    /// Proactively claim one fuel-free ground anti-air unit (`mobile_sam` or
    /// `anti_air_gun`) for the highest-priority uncovered Spaceport/Capital/hub
    /// city. Exact no-op while off or on frozen/legacy seats.
    pub(super) fn claim_hub_anti_air(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.anti_air_shields_spaceports_and_hubs
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || !Self::air_or_nuclear_threat_active(g, pid)
        {
            return;
        }
        let targets = Self::anti_air_shield_priority_cities(g, pid);
        if targets.is_empty()
            || Self::total_ground_anti_air_committed(g, pid) >= targets.len().min(MAX_SHIELD_HUBS)
        {
            return;
        }
        for cid in targets {
            if Self::anti_air_cover(g, pid, cid).is_some() {
                continue;
            }
            if self.pillaged_repair_item(g, pid, cid).is_some()
                || self.paused_district_finish_item(g, pid, cid).is_some()
            {
                continue;
            }
            let Some((item, turns)) = self.hub_anti_air_unit_for_city(g, pid, cid) else {
                continue;
            };
            if let Some(head) = g.cities[&cid].queue.first() {
                if !self.hub_anti_air_may_displace(g, pid, cid, head, plan) {
                    continue;
                }
            }
            let name = g.cities[&cid].name.clone();
            let label = Self::plain_item(&item);
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: item.clone(),
                },
            )
            .is_ok()
            {
                think!(self.journal(), Military, Decision,
                    "{name} raises a {label} to shield the hub";
                    "anti-air-shields-spaceports-and-hubs: {turns:.1} turns");
                return;
            }
        }
    }

    /// Hold posted ground anti-air units on Spaceports/Capital/hubs, and march
    /// any uncovered idle ground anti-air unit toward the highest-priority
    /// uncovered shield city.
    pub(super) fn march_and_hold_hub_anti_air_posts(&self, g: &mut Game, pid: usize) -> Vec<u32> {
        if !self.anti_air_shields_spaceports_and_hubs
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || !Self::air_or_nuclear_threat_active(g, pid)
        {
            return Vec::new();
        }
        let targets = Self::anti_air_shield_priority_cities(g, pid);
        let mut posts: BTreeSet<u32> = BTreeSet::new();
        let mut uncovered: Vec<u32> = Vec::new();
        for cid in targets {
            if let Some(uid) = Self::anti_air_cover(g, pid, cid) {
                if g.units.get(&uid).is_some_and(|unit| {
                    g.rules.units[unit.kind].class == "support" && unit.linked_to.is_none()
                }) {
                    posts.insert(uid);
                }
            } else {
                uncovered.push(cid);
            }
        }
        if !uncovered.is_empty() {
            let idle_aa: Vec<u32> = g
                .player_unit_ids(pid)
                .into_iter()
                .filter(|uid| {
                    !posts.contains(uid)
                        && g.units.get(uid).is_some_and(|unit| {
                            let spec = &g.rules.units[unit.kind];
                            unit.hp >= 50
                                && unit.moves_left > 0.0
                                && spec.class == "support"
                                && is_ground_aa_spec(spec)
                                && unit.linked_to.is_none()
                        })
                })
                .collect();
            for uid in idle_aa {
                let Some(pos) = g.units.get(&uid).map(|u| u.pos) else {
                    continue;
                };
                if let Some(target_cid) = uncovered
                    .iter()
                    .copied()
                    .min_by_key(|cid| (g.wdist(pos, g.cities[cid].pos), *cid))
                {
                    let target_pos = g.cities[&target_cid].pos;
                    if self.base.step_toward(g, pid, uid, target_pos) {
                        posts.insert(uid);
                    }
                }
            }
        }
        posts.into_iter().collect()
    }
}

#[cfg(test)]
mod tests;
