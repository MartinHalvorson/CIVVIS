//! An opt-in research alarm for the army that can fight field units now.
//!
//! Indonesia061004Z researched toward Machinery through Engineering, then
//! left that goal. At turn70 its Horseman had11HP, while nearby barbarians
//! included Men-at-Arms and Crossbowmen. The old quality comparison counts
//! that Horseman at its full36 strength, and a Catapult at35 bombard strength.
//! This is a mechanism witness, not evidence a different research order wins.
//!
//! The new alarm keeps the old radius, visibility and quality threshold, but
//! applies the engine's wound penalty and its bombard penalty against land
//! units. With battlefront observation, the Science urgency gate requires a
//! visible raider's actual City-Center attack reach, rather than also demanding
//! 1.25 times the city's own strength: that second comparison otherwise masks
//! the field gap. Priority ordering, upgrade paths, resource requirements,
//! production and Gold reserves retain their own rules. No new sticky goal.
//!
//! Native Gaul 172312Z t109 had a real Field Cannon problem, but the
//! alarm sent it toward Rifling through four prerequisites. At the host's
//! current rate the remaining 1,688 Science was about 43 turns. The five
//! choices through Rifling occupied t109–139 while the Galley could not
//! yet cross Ocean. Price the entire upgrade path, not just its next step.
//! Short first replies stay eligible, with extra time when a barbarian
//! can still strike an already damaged City Center. The production and
//! purchase answers still fight the current incursion.

use super::*;
use crate::ai::{BARBARIAN_MILITARY_GAP_MARGIN, BARBARIAN_MILITARY_GAP_RATIO, HOME_THREAT_RADIUS};
use crate::game::{effective_strength, Unit};

/// Enough time to deliver a meaningful regional upgrade, not to finish a
/// second research branch. These are twelve and sixteen turns on Online.
#[allow(non_snake_case)]
#[inline(always)]
fn FIELD_REPLY_STANDARD_TURNS() -> u32 { crate::ai::knobs::u(676, 18) }
#[allow(non_snake_case)]
#[inline(always)]
fn DAMAGED_CITY_REPLY_STANDARD_TURNS() -> u32 { crate::ai::knobs::u(399, 24) }

impl AdvancedAi {
    pub(super) fn barbarian_field_attack_is_imminent(g: &Game, pid: usize) -> bool {
        Self::barbarian_field_reaches_cities(g, pid, &g.player_city_ids(pid))
    }

    fn barbarian_field_reaches_cities(g: &Game, pid: usize, cities: &[u32]) -> bool {
        let Some(barb) = g.barb_pid else { return false };
        if cities.is_empty() {
            return false;
        }
        g.units.values().any(|unit| {
            unit.owner == barb
                && BasicAi::is_barbarian_raider(g, unit)
                && g.player_can_see(pid, unit.pos)
                && g.unit_visible_to(unit.id, pid)
                && cities.iter().any(|cid| {
                    g.wdist(g.cities[cid].pos, unit.pos) <= HOME_THREAT_RADIUS
                        && g.attack_reach(unit.id).contains(&g.cities[cid].pos)
                })
        })
    }

    fn barbarian_field_power(g: &Game, unit: &Unit) -> f64 {
        let spec = &g.rules.units[unit.kind];
        // Same land-target bombard penalty as Game::ranged_strike_strengths.
        // This remains a tier alarm, not a terrain/promotion matchup forecast.
        let ranged = spec.ranged_strength.max(spec.bombard_strength - 17.0);
        effective_strength(spec.strength.max(ranged), unit.hp)
    }

    fn barbarian_field_quality_gap(g: &Game, pid: usize) -> bool {
        let Some(barb) = g.barb_pid else { return false };
        let Some(player) = g.players.get(pid) else {
            return false;
        };
        if !player.is_major() || barb == pid {
            return false;
        }
        let cities = g.player_city_ids(pid);
        let strongest_raider = g
            .units
            .values()
            .filter(|unit| {
                unit.owner == barb
                    && BasicAi::is_barbarian_raider(g, unit)
                    && g.player_can_see(pid, unit.pos)
                    && cities
                        .iter()
                        .any(|cid| g.wdist(g.cities[cid].pos, unit.pos) <= HOME_THREAT_RADIUS)
            })
            .map(|unit| Self::barbarian_field_power(g, unit))
            .fold(0.0, f64::max);
        let strongest_own = g
            .units
            .values()
            .filter(|unit| {
                let spec = &g.rules.units[unit.kind];
                unit.owner == pid
                    && spec.class == "military"
                    && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
            })
            .map(|unit| Self::barbarian_field_power(g, unit))
            .fold(0.0, f64::max);
        strongest_raider > 0.0
            && strongest_raider
                > strongest_own * BARBARIAN_MILITARY_GAP_RATIO + BARBARIAN_MILITARY_GAP_MARGIN
    }

    pub(super) fn barbarian_research_upgrade_goal(&self, g: &Game, pid: usize) -> Option<String> {
        if !self.barbarian_research_prices_the_field {
            return BasicAi::barbarian_military_research_goal(g, pid);
        }
        if !Self::barbarian_field_quality_gap(g, pid) {
            return None;
        }
        if pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || !g.host_research_quotes.contains_key(&pid)
        {
            return BasicAi::barbarian_military_upgrade_goal(g, pid);
        }

        let science = Self::empire_science(g, pid);
        if !science.is_finite() || science <= 0.0 {
            return BasicAi::barbarian_military_upgrade_goal(g, pid);
        }
        let ordinary = f64::from(g.standard_duration(FIELD_REPLY_STANDARD_TURNS())) * science;
        let under_fire =
            f64::from(g.standard_duration(DAMAGED_CITY_REPLY_STANDARD_TURNS())) * science;
        let can_hit_damaged_city = std::cell::OnceCell::new();
        BasicAi::barbarian_military_upgrade_goal_where(g, pid, |tech| {
            let cost = Self::observed_barbarian_reply_cost(g, pid, tech);
            cost <= ordinary
                || (cost <= under_fire
                    && *can_hit_damaged_city.get_or_init(|| {
                        let damaged = g
                            .player_city_ids(pid)
                            .into_iter()
                            .filter(|cid| g.cities[cid].hp <= super::CITY_MAX_HP() * 3 / 4)
                            .collect::<Vec<_>>();
                        Self::barbarian_field_reaches_cities(g, pid, &damaged)
                    }))
        })
    }

    /// A lower bound from the quoted remaining cost of the upgrade and each
    /// unlearned prerequisite. Unknown nodes do not justify a veto. Quotes
    /// already include speed, achieved boosts and retained progress.
    fn observed_barbarian_reply_cost(g: &Game, pid: usize, goal: Name) -> f64 {
        std::iter::once(goal)
            .chain(
                g.rules
                    .tech_ancestors
                    .get(goal.as_str())
                    .into_iter()
                    .flatten()
                    .map(|tech| Name::new(tech)),
            )
            .filter(|tech| !g.players[pid].techs.contains(tech))
            .filter_map(|tech| g.host_remaining_research_cost(pid, tech))
            .sum()
    }
}

#[cfg(test)]
mod tests;
