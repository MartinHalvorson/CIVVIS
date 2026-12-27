//! `emergency-levies-defend-threatened-frontiers` (opt-in): on ANY victory
//! lane (not only Conquest/Recovery), when we are at war with a major AND
//! either a city of ours is threatened or a warring major fields at least
//! 1.1x our military power, proactively levies the highest-value nearby
//! Suzerain City-State (within 16 hexes of our cities or enemy cities) using
//! `Action::LevyMilitary` above the upgrade floor.
//!
//! Spawns 4-6 instant combat units on Turn 1 of an incoming invasion BEFORE
//! frontier cities begin falling, directly attacking midgame eliminations
//! across Science, Culture, Religion, and Diplomatic seats.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `emergency-levies-defend-threatened-frontiers:`.

use super::*;

const EMERGENCY_LEVY_MAX_DIST: i32 = 16;
const EMERGENCY_LEVY_POWER_RATIO: f64 = 1.1;
const EMERGENCY_LEVY_MAX_GOLD_SHARE: f64 = 0.75;

impl AdvancedAi {
    /// Proactively levy a nearby Suzerain City-State on any victory lane when
    /// facing an outmatching major war or threatened city. Exact no-op when
    /// off, frozen, or not under major war pressure.
    pub(super) fn levy_emergency_frontier_defense(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.emergency_levies_defend_threatened_frontiers
            || !self.plays_planning_rules()
            || !g.at_war_with_a_major(pid)
        {
            return false;
        }
        let our_power = g.military_power(pid).max(1.0);
        let enemies: Vec<usize> = self.one_war_enemies(g, pid);
        if enemies.is_empty() {
            return false;
        }
        let outgunned = enemies
            .iter()
            .any(|&enemy| g.military_power(enemy) >= our_power * EMERGENCY_LEVY_POWER_RATIO);
        if !outgunned && plan.threatened_city.is_none() {
            return false;
        }

        let floor = self.purchase_upkeep_floor(g, pid, 0.0);
        let bank = g.players[pid].gold;
        let spendable = (bank * EMERGENCY_LEVY_MAX_GOLD_SHARE)
            .min(bank - floor)
            .max(0.0);
        if spendable <= 0.0 {
            return false;
        }

        let anchor_positions: Vec<Pos> = plan
            .threatened_city
            .and_then(|cid| g.cities.get(&cid).map(|c| vec![c.pos]))
            .unwrap_or_else(|| {
                g.player_city_ids(pid)
                    .into_iter()
                    .map(|cid| g.cities[&cid].pos)
                    .chain(enemies.iter().flat_map(|&enemy| {
                        g.player_city_ids(enemy)
                            .into_iter()
                            .map(|cid| g.cities[&cid].pos)
                    }))
                    .collect()
            });
        if anchor_positions.is_empty() {
            return false;
        }

        let best = g
            .players
            .iter()
            .filter(|minor| minor.is_city_state() && minor.alive)
            .filter_map(|minor| {
                let cost = g.levy_cost(pid, minor.id)?;
                if cost > spendable + f64::EPSILON {
                    return None;
                }
                let cs_pos = g
                    .player_city_ids(minor.id)
                    .into_iter()
                    .next()
                    .map(|cid| g.cities[&cid].pos)?;
                let dist = anchor_positions
                    .iter()
                    .map(|apos| g.wdist(cs_pos, *apos))
                    .min()?;
                if dist > EMERGENCY_LEVY_MAX_DIST {
                    return None;
                }
                let strength: f64 = g
                    .units
                    .values()
                    .filter(|u| u.owner == minor.id && u.levied_from.is_none())
                    .filter(|u| {
                        g.rules
                            .units
                            .get(u.kind)
                            .is_some_and(|spec| spec.class == "military")
                    })
                    .map(|u| g.unit_strength(u, true))
                    .sum();
                if strength <= 0.0 {
                    return None;
                }
                let prox_weight = 1.0 + (EMERGENCY_LEVY_MAX_DIST - dist) as f64 / 16.0;
                let score = (strength / cost.max(1.0)) * prox_weight;
                Some((
                    score,
                    strength,
                    std::cmp::Reverse(minor.id),
                    minor.id,
                    cost,
                    dist,
                ))
            })
            .max_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then_with(|| a.1.total_cmp(&b.1))
                    .then_with(|| a.2.cmp(&b.2))
            });

        let Some((_, strength, _, minor_id, cost, dist)) = best else {
            return false;
        };
        if g.apply(pid, &Action::LevyMilitary { player: minor_id })
            .is_ok()
        {
            let cs_name = &g.players[minor_id].civ;
            think!(self.journal(), Military, Decision,
                "Emergency levy calls {cs_name}'s army to defend the frontier";
                "emergency-levies-defend-threatened-frontiers: paid {cost:.0} Gold for \
                 {strength:.0} military strength {dist} tiles from the front");
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;
