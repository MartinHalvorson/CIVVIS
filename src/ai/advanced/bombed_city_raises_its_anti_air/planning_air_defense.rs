//! General wartime ground anti-air defense for planning seats.
//!
//! Live and simulated late-game wars repeatedly showed enemy Bombers and Jet
//! Bombers pillaging dozens of core districts or flattening capitals with zero
//! anti-air units built in response — both because `bombed-city-raises-its-anti-air`
//! was unarmed and because enemy bombers often strike from aerodromes beyond
//! our vision before ever being spotted.
//!
//! Under `plays_planning_rules()`, this module covers:
//! - Any city reached by a visible hostile bomber (`hostile_bomber_reaches`),
//! - Any city damaged or with a pillaged district in the Modern+ era during a
//!   major war when no visible hostile land/naval military unit stands within 4
//!   tiles (Fog-of-War clean detection of unseen air strikes), and
//! - Our original capital or a Spaceport city during a major war (within a
//!   modest turn bar) once a zero-resource ground anti-air unit (Anti-Air Gun
//!   or Mobile SAM) is producible.

use super::*;

const PLANNING_AA_URGENT_TURNS: f64 = 10.0;
const PLANNING_AA_HUB_TURNS: f64 = 14.0;
const AIR_STRIKE_GROUND_CONTACT_RADIUS: i32 = 4;
const MODERN_ERA_INDEX: usize = 5;

impl AdvancedAi {
    /// Fog-of-War clean signal that `cid` was likely bombed from an unseen
    /// airfield: during a major war in the Modern+ era, the city took recent
    /// damage or has a pillaged district while no visible hostile land or naval
    /// military unit stands within [`AIR_STRIKE_GROUND_CONTACT_RADIUS`] tiles.
    fn city_struck_from_beyond_ground_contact(g: &Game, pid: usize, cid: u32) -> bool {
        if g.world_era < MODERN_ERA_INDEX || !g.at_war_with_a_major(pid) {
            return false;
        }
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        let recently_hit = city.hp < CITY_MAX_HP
            || city.wall_hp < g.city_max_wall_hp(city)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 3);
        let has_pillaged_district = city
            .districts
            .iter()
            .any(|(_, &pos)| g.map.get(pos).is_some_and(|tile| tile.pillaged));
        if !recently_hit && !has_pillaged_district {
            return false;
        }
        let visible = g.player_vision_frame(pid);
        let hostile_ground_or_naval_near = g.units.values().any(|unit| {
            if unit.owner == pid
                || unit.hp <= 0
                || !g.is_at_war(pid, unit.owner)
                || !g.sees(&visible, unit.pos)
                || !g.unit_visible_to(unit.id, pid)
            {
                return false;
            }
            let spec = &g.rules.units[unit.kind];
            spec.class == "military"
                && spec.domain.as_deref() != Some("air")
                && g.wdist_capped(unit.pos, city.pos, AIR_STRIKE_GROUND_CONTACT_RADIUS)
                    <= AIR_STRIKE_GROUND_CONTACT_RADIUS
        });
        !hostile_ground_or_naval_near
    }

    /// Whether `cid` qualifies for planning ground anti-air cover, and whether
    /// the threat is urgent (`Some(true)` for a bomber in reach or unseen air
    /// strike; `Some(false)` for the original capital or a Spaceport city at
    /// war with a major).
    pub(in crate::ai::advanced) fn planning_air_defense_covered(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> Option<bool> {
        if !self.plays_planning_rules() || !g.at_war_with_a_major(pid) {
            return None;
        }
        let city = g.cities.get(&cid)?;
        if city.owner != pid {
            return None;
        }
        let urgent = Self::hostile_bomber_reaches(g, pid, city.pos)
            || Self::city_struck_from_beyond_ground_contact(g, pid, cid);
        if urgent {
            return Some(true);
        }
        let strategic_hub = (city.is_capital && city.original_owner == pid)
            || city.districts.contains_key(&crate::name!("spaceport"));
        strategic_hub.then_some(false)
    }

    /// Best zero-strategic-resource ground anti-air unit `cid` can build for
    /// planning air defense, or `None` if already covered or too slow.
    pub(in crate::ai::advanced) fn planning_air_defense_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> Option<(Item, f64)> {
        let urgent = self.planning_air_defense_covered(g, pid, cid)?;
        if Self::anti_air_cover(g, pid, cid).is_some() {
            return None;
        }
        if g.is_arena() && g.tactics.production == 0 {
            return None;
        }
        let max_turns = if urgent {
            PLANNING_AA_URGENT_TURNS
        } else {
            PLANNING_AA_HUB_TURNS
        };
        let left = g
            .turn_limit()
            .map_or(f64::INFINITY, |limit| limit.saturating_sub(g.turn) as f64);
        let mut production: Option<f64> = None;
        g.rules
            .units
            .iter()
            .filter(|(_, spec)| {
                spec.class == "support" && ground_anti_air(spec) && spec.requires_resource.is_none()
            })
            .filter_map(|(&unit, spec)| {
                let item = Item::Unit { unit };
                if !g.can_produce(pid, cid, &item) {
                    return None;
                }
                let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                    let prod =
                        *production.get_or_insert_with(|| g.city_yields(cid).production.max(0.5));
                    g.item_remaining_cost_for_city(pid, cid, &item) / prod
                });
                let strength = spec.anti_air_strength;
                (turns > 0.0 && turns <= max_turns && turns + 1.0 < left)
                    .then_some((item, turns, strength))
            })
            .max_by(|a, b| {
                a.2.total_cmp(&b.2)
                    .then_with(|| b.1.total_cmp(&a.1))
                    .then_with(|| format!("{:?}", b.0).cmp(&format!("{:?}", a.0)))
            })
            .map(|(item, turns, _)| (item, turns))
    }

    /// Whether an in-progress ground anti-air unit in `cid` should be kept
    /// against upkeep/siege overrides under planning rules.
    pub(in crate::ai::advanced) fn planning_air_defense_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        anti_air_item(g, item)
            && g.cities.get(&cid).and_then(|city| city.queue.first()) == Some(item)
            && self.planning_air_defense_covered(g, pid, cid).is_some()
            && Self::anti_air_cover(g, pid, cid).is_none()
            && g.can_produce(pid, cid, item)
    }

    /// Siege-switch override: when `cid` is urgently exposed to bombers, its
    /// defensive unit pick is ground anti-air until covered.
    pub(in crate::ai::advanced) fn planning_air_defense_siege_item(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> Option<Item> {
        if self.planning_air_defense_covered(g, pid, cid) != Some(true) {
            return None;
        }
        self.planning_air_defense_item(g, pid, cid)
            .map(|(item, _)| item)
    }

    /// Claim one uncovered planning air-defense city per turn (urgent bombed or
    /// bomber-reached cities first, then original capital / Spaceport hubs).
    pub(in crate::ai::advanced) fn claim_planning_air_defense(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.plays_planning_rules() || !g.at_war_with_a_major(pid) {
            return;
        }
        let mut best: Option<AntiAirPick> = None;
        for cid in g.player_city_ids(pid) {
            let Some(urgent) = self.planning_air_defense_covered(g, pid, cid) else {
                continue;
            };
            let Some((item, turns)) = self.planning_air_defense_item(g, pid, cid) else {
                continue;
            };
            if let Some(head) = g.cities[&cid].queue.first() {
                if !Self::bombed_city_may_displace(g, pid, cid, head, plan) {
                    continue;
                }
            }
            let city = &g.cities[&cid];
            let pillaged_districts = city
                .districts
                .iter()
                .filter(|(_, &pos)| g.map.get(pos).is_some_and(|tile| tile.pillaged))
                .count() as i32;
            let damage = CITY_MAX_HP.saturating_sub(city.hp)
                + g.city_max_wall_hp(city).saturating_sub(city.wall_hp)
                + pillaged_districts * 40;
            let rank = (!urgent, -damage, cid);
            if best.as_ref().is_none_or(|(old, ..)| rank < *old) {
                best = Some((rank, item, turns, urgent));
            }
        }
        let Some(((_, _, cid), item, turns, urgent)) = best else {
            return;
        };
        let head = g.cities[&cid].queue.first().cloned();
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
            let why = if urgent {
                "active bomber threat or unseen air strike"
            } else {
                "capital or Spaceport hub in a major war"
            };
            think!(self.journal(), Military, Decision,
                "{name} starts {label} for wartime air defense";
                "planning-air-defense: {why} with no anti-air cover; {turns:.0} turns{}",
                head.map_or(String::new(), |item| format!(
                    "; {} keeps its progress", Self::plain_item(&item))));
        }
    }

    /// Ground anti-air support units currently guarding a covered planning city
    /// stay posted instead of marching off with generic unit assignments.
    pub(in crate::ai::advanced) fn planning_air_defense_posts(
        &self,
        g: &Game,
        pid: usize,
    ) -> Vec<u32> {
        if !self.plays_planning_rules() || !g.at_war_with_a_major(pid) {
            return Vec::new();
        }
        g.player_city_ids(pid)
            .into_iter()
            .filter(|cid| self.planning_air_defense_covered(g, pid, *cid).is_some())
            .filter_map(|cid| Self::anti_air_cover(g, pid, cid))
            .filter(|uid| {
                g.units.get(uid).is_some_and(|unit| {
                    g.rules.units[unit.kind].class == "support" && unit.linked_to.is_none()
                })
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}
