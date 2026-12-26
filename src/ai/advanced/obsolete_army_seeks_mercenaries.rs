//! `obsolete-army-seeks-mercenaries`: extends two proven modernization helpers
//! from Domination to every other planning lane:
//!
//! 1. **Mercenaries civic routing**: once Political Philosophy is adopted and
//!    at least two standing land combat units have an unlocked, resource-ready
//!    direct upgrade (`+5` combat strength or more), route through Feudalism
//!    and Military Training to Mercenaries (`Professional Army`: -50% upgrade
//!    Gold), which [`AdvancedAi::all_lane_upgrade_policy`] already slots on
//!    every lane. Runs after opening civics, tourism/window civics, and
//!    `civic_before_the_next_government` (so Religion founders still finish
//!    Theology first) and ahead of `government_ladder_goal`.
//! 2. **Bounded upgrade-return step**: an unreserved, unlinked obsolete land
//!    combat unit (`+10` strength direct upgrade, resource-ready, Gold
//!    affordable within two turns of positive income) standing outside friendly
//!    territory away from visible combat takes a bounded step (at most 8 tiles)
//!    back to friendly land so next turn's upgrade pass can modernize it.
//!
//! **Why (Series 3 Game 1 + 300-map live baseline).**
//! - In Series 3 Game 1 (`rhai5-ffa-20261226T195304Z`), non-Domination seats
//!   logged 176 unit-turns blocked by `"Must be in friendly territory."` (101
//!   on `p4`, 75 on `p1`) and hundreds of Gold-starved Archer/Warrior
//!   upgrade-turns without `Professional Army` because both
//!   `domination_upgrade_civic_goal` and `domination_upgrade_return_step` gate
//!   on `VictoryTarget::Domination`.
//! - On `rhai-5-live-whole` (300 paired maps), 102 of 112 eliminations occur on
//!   the seven non-Domination lanes (median death turn 125). Holding upgrade
//!   Gold (`obsolete-army-holds-its-upgrade-gold`) already confirmed `+7.3 pp`
//!   (`z = +2.83`); unlocking `Professional Army` halves those bills and
//!   returns stranded veterans home to upgrade.
//!
//! Exact no-op when off, on `AdvancedAi::legacy()`, on frozen rival chairs, and
//! on `VictoryTarget::Domination` (which keeps its existing rules unchanged).

use super::*;

/// Maximum distance (hex and route steps) a non-Domination land unit marches
/// back to reach friendly upgrade ground.
const ALL_LANE_UPGRADE_RETURN_RANGE: i32 = 8;

/// Minimum combat-strength gain before a non-Domination unit walks home to
/// upgrade (covers Warrior -> Swordsman +15, Archer -> Crossbowman +15,
/// Swordsman -> Man-at-Arms +10, Heavy Chariot -> Knight +22,
/// Crossbowman -> Field Cannon +20).
const ALL_LANE_UPGRADE_RETURN_MIN_GAIN: f64 = 10.0;

impl AdvancedAi {
    /// Standing land combat units on a non-Domination planning seat that have
    /// an unlocked, resource-ready direct upgrade of at least `+5` strength.
    fn all_lane_land_upgrade_count(&self, g: &Game, pid: usize) -> usize {
        g.player_unit_ids(pid)
            .into_iter()
            .filter(|uid| {
                let unit = &g.units[uid];
                let from = &g.rules.units[unit.kind];
                if from.class != "military"
                    || from.promotion_class == "recon"
                    || matches!(from.domain.as_deref(), Some("sea" | "air"))
                {
                    return false;
                }
                let Some(target) = g.unit_upgrade_target(pid, unit.kind) else {
                    return false;
                };
                let Some(to) = g.rules.units.get(target) else {
                    return false;
                };
                let Some(resources) = g.unit_upgrade_resource_price(pid, *uid, target) else {
                    return false;
                };
                if !self.air_resource_upgrade_preserves_wing(g, pid, *uid, target, resources) {
                    return false;
                }
                if to.requires_resource.is_some_and(|resource| {
                    g.strategic_stockpile(pid, resource) + f64::EPSILON < resources
                }) {
                    return false;
                }
                let gain = to.strength.max(to.ranged_attack_strength())
                    - from.strength.max(from.ranged_attack_strength());
                gain >= 5.0
            })
            .count()
    }

    /// Civic goal `"mercenaries"` for non-Domination planning seats with at
    /// least two standing land combat units ready for a material upgrade.
    pub(super) fn all_lane_upgrade_civic_goal(&self, g: &Game, pid: usize) -> Option<&'static str> {
        if !self.obsolete_army_seeks_mercenaries
            || !self.plays_planning_rules()
            || self.active_victory_target(g) == Some(VictoryTarget::Domination)
            || !g.players.get(pid).is_some_and(|player| player.is_major())
            || !g.rules.civics.contains_key("mercenaries")
        {
            return None;
        }
        let civics = &g.players[pid].civics;
        if !civics.contains(&crate::name!("political_philosophy"))
            || civics.contains(&crate::name!("mercenaries"))
            || civics.contains(&crate::name!("urbanization"))
        {
            return None;
        }
        (self.all_lane_land_upgrade_count(g, pid) >= 2).then_some("mercenaries")
    }

    /// Fog-of-war-clean check for visible hostile units or explored hostile
    /// fortifications near `pos`.
    fn all_lane_upgrade_return_near_combat(g: &Game, pid: usize, pos: Pos) -> bool {
        let visible = g.player_vision_frame(pid);
        let explored = &g.players[pid].explored;
        g.units.values().any(|other| {
            g.is_at_war(pid, other.owner)
                && g.sees(&visible, other.pos)
                && g.unit_visible_to(other.id, pid)
                && (g.wdist(pos, other.pos) <= 1
                    || (g.rules.units[other.kind].class == "military"
                        && g.wdist(pos, other.pos) <= 6))
        }) || g.cities.values().any(|city| {
            g.is_at_war(pid, city.owner)
                && explored.contains(&city.pos)
                && g.wdist(pos, city.pos) <= 3
        }) || g.map.tiles.values().any(|tile| {
            tile.district == Some(crate::name!("encampment"))
                && explored.contains(&tile.pos)
                && g.wdist(pos, tile.pos) <= 3
                && tile
                    .owner_city
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|city| g.is_at_war(pid, city.owner))
        })
    }

    /// Bring an obsolete, unreserved land combat unit on a non-Domination
    /// planning seat back inside friendly borders so the next turn's upgrade
    /// pass can modernize it. Respects active threats, escorts, sieges, and
    /// visible nearby combat.
    pub(super) fn all_lane_upgrade_return_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
    ) -> Option<bool> {
        if !self.obsolete_army_seeks_mercenaries
            || !self.plays_planning_rules()
            || self.active_victory_target(g) == Some(VictoryTarget::Domination)
            || !g.players.get(pid).is_some_and(|player| player.is_major())
            || plan.threatened_city.is_some()
            || self.guard_is_bound_to_any_settler(uid)
            || self.unit_is_reserved(uid)
        {
            return None;
        }
        let unit = g.units.get(&uid)?;
        let from = &g.rules.units[unit.kind];
        if unit.owner != pid
            || unit.moves_left <= 0.0
            || unit.linked_to.is_some()
            || from.class != "military"
            || from.promotion_class == "recon"
            || matches!(from.domain.as_deref(), Some("sea" | "air"))
            || g.is_embarked(unit)
            || g.map.get(unit.pos).is_some_and(|tile| {
                tile.owner_city
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|city| city.owner == pid)
            })
            || !matches!(
                g.unit_gold_upgrade_detail(pid, uid),
                Err("foreign territory" | "neutral territory")
            )
        {
            return None;
        }
        let here = unit.pos;
        let host = g
            .host_unit_facts
            .get(&uid)
            .and_then(|facts| facts.upgrade.as_ref());
        let target = host
            .and_then(|offer| offer.to)
            .or_else(|| g.unit_upgrade_target(pid, unit.kind))?;
        let to = g.rules.units.get(target)?;
        let gain = to.strength.max(to.ranged_attack_strength())
            - from.strength.max(from.ranged_attack_strength());
        if gain < ALL_LANE_UPGRADE_RETURN_MIN_GAIN {
            return None;
        }
        let gold = host.and_then(|offer| offer.cost).or_else(|| {
            g.unit_upgrade_price_in_formation(pid, unit.kind, target, unit.formation)
                .map(|quote| quote.0)
        })?;
        let resources = g.unit_upgrade_resource_price(pid, uid, target)?;
        let income = g.players[pid].gold_per_turn;
        let floor = 30.0 + (-income).max(0.0);
        if !gold.is_finite()
            || gold < 0.0
            || g.players[pid].gold + 2.0 * income.max(0.0) - gold < floor
            || to.requires_resource.is_some_and(|resource| {
                g.strategic_stockpile(pid, resource) + f64::EPSILON < resources
            })
            || !self.air_resource_upgrade_preserves_wing(g, pid, uid, target, resources)
        {
            return None;
        }
        let assigned_siege = (self.siege_train || self.siege_positive_damage_budget)
            && self.force_groups.iter().any(|group| {
                group.domain == ForceDomain::Land
                    && group.units.contains(&uid)
                    && g.city_at(group.objective).is_some_and(|cid| {
                        g.cities[&cid].owner != pid && g.is_at_war(pid, g.cities[&cid].owner)
                    })
            });
        if assigned_siege || Self::all_lane_upgrade_return_near_combat(g, pid, here) {
            return None;
        }
        let mut homes: Vec<_> = g
            .map
            .tiles
            .iter()
            .filter_map(|(pos, tile)| {
                (tile
                    .owner_city
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|city| city.owner == pid)
                    && !g.rules.is_water(tile)
                    && g.rules.is_passable(tile)
                    && g.wdist(here, *pos) <= ALL_LANE_UPGRADE_RETURN_RANGE)
                    .then_some((g.wdist(here, *pos), *pos))
            })
            .collect();
        homes.sort_unstable();
        let (home, mut next) = homes.into_iter().take(8).find_map(|(_, home)| {
            let distance = g.route_distance(uid, home, 0)?;
            if distance == 0 || distance > ALL_LANE_UPGRADE_RETURN_RANGE as usize {
                return None;
            }
            g.route_step(uid, home, 0)
                .filter(|next| {
                    g.can_move(uid, *next)
                        && !Self::all_lane_upgrade_return_near_combat(g, pid, *next)
                })
                .map(|next| (home, next))
        })?;
        let mut acted = false;
        for _ in 0..ALL_LANE_UPGRADE_RETURN_RANGE {
            if g.apply(
                pid,
                &Action::Move {
                    unit: uid,
                    to: next,
                },
            )
            .is_err()
            {
                break;
            }
            acted = true;
            if next == home {
                break;
            }
            let Some(step) = g.route_step(uid, home, 0).filter(|step| {
                g.can_move(uid, *step) && !Self::all_lane_upgrade_return_near_combat(g, pid, *step)
            }) else {
                break;
            };
            next = step;
        }
        if acted {
            self.base.fortify_or_stop(g, pid, uid);
            think!(
                self.journal(),
                Military,
                Decision,
                "Returning an obsolete unit to friendly upgrade ground";
                "obsolete-army-seeks-mercenaries: +{gain:.0} strength upgrade ({gold:.0} Gold), material ready, and bounded return route avoids visible combat";
                next
            );
        }
        Some(acted)
    }
}

#[cfg(test)]
mod tests;
