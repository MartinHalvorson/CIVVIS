//! `levies-price-theater-reach-and-strength`: upgrade wartime City-State
//! military levying (`Action::LevyMilitary`) so seats price fog-honest theater
//! proximity, combat relevance, and strength-per-Gold across all lanes.
//!
//! Why:
//! - Shipped `BasicAi::levy_city_state_military` (called from `diplomacy.rs`
//!   only for `Conquest | Recovery`) ignores map distance and minimum combat
//!   relevance: it spends wartime Gold levying 1-2 obsolete units on the far
//!   side of the continent while ignoring a City-State sitting beside an enemy
//!   border or a besieged own city, and Science/Culture/Diplomacy/Religion
//!   seats never levy nearby allies even when their own city is under siege.
//!
//! Uses only own cities, explored enemy cities (`Player::explored`), visible
//! enemy units (`Game::unit_visible_to`), and legal `levy_cost`. Opt-in; off
//! by default; `self.plays_planning_rules()` gated.

use super::*;

/// Maximum distance from a City-State to an explored enemy city or visible
/// enemy military unit to count as an offensive/flanking theater levy.
const MAX_OFFENSIVE_LEVY_DIST: i32 = 14;

/// Maximum distance from a City-State to a threatened own city (or own border)
/// to count as a defensive relief levy.
const MAX_DEFENSIVE_LEVY_DIST: i32 = 12;

/// Minimum combat-weighted strength per Gold to justify spending wartime
/// treasury instead of upgrading or buying core units.
const MIN_STRENGTH_PER_GOLD: f64 = 0.14;

impl AdvancedAi {
    /// Score a candidate suzerained City-State for wartime military levying
    /// using only fog-honest explored/visible theater positions and real unit
    /// strength vs `levy_cost`. Returns `None` if unaffordable, too remote,
    /// or too weak/obsolete to justify the Gold.
    pub(super) fn theater_levy_score(
        &self,
        g: &Game,
        pid: usize,
        minor_id: usize,
        plan: &StrategicPlan,
        enemies: &[usize],
        spendable: f64,
    ) -> Option<(f64, f64)> {
        if !self.levies_price_theater_reach_and_strength || !self.plays_planning_rules() {
            return None;
        }
        let cost = g.levy_cost(pid, minor_id)?;
        if cost <= 0.0 || cost > spendable + f64::EPSILON {
            return None;
        }

        // Benchmark our own strongest standing military unit so we never blow
        // late-game Gold levying obsolete Ancient/Classical scouts/warriors.
        let own_peak_strength = g
            .units
            .values()
            .filter(|u| {
                u.owner == pid
                    && g.rules
                        .units
                        .get(u.kind)
                        .is_some_and(|s| s.class == "military")
            })
            .map(|u| g.unit_strength(u, true))
            .fold(20.0_f64, f64::max);
        let relevance_floor = (own_peak_strength * 0.50).max(20.0);

        let mut unit_positions: Vec<Pos> = Vec::new();
        let mut relevant_units = 0_usize;
        let mut effective_strength = 0.0_f64;
        for u in g.units.values() {
            if u.owner != minor_id || u.levied_from.is_some() {
                continue;
            }
            let Some(spec) = g.rules.units.get(u.kind) else {
                continue;
            };
            if spec.class != "military" || spec.domain.as_deref() == Some("air") {
                continue;
            }
            let str_val = g.unit_strength(u, true);
            unit_positions.push(u.pos);
            if str_val >= relevance_floor {
                relevant_units += 1;
                effective_strength += str_val;
            } else {
                // Obsolete units still screen/pillage slightly, at 25% weight.
                effective_strength += str_val * 0.25;
            }
        }
        if unit_positions.is_empty() {
            return None;
        }
        // Require either >= 2 combat-relevant units or a single strong modern
        // unit (>= 50 strength) during urgent defense.
        let urgent_defense = plan.threatened_city.is_some();
        if relevant_units == 0
            || (relevant_units < 2 && !(urgent_defense && effective_strength >= 50.0))
        {
            return None;
        }

        // Anchor positions for the City-State (its city center + its military).
        let mut anchors = unit_positions;
        for city in g.cities.values() {
            if city.owner == minor_id {
                anchors.push(city.pos);
            }
        }

        let min_dist_to = |target: Pos| -> i32 {
            anchors
                .iter()
                .map(|&a| g.wdist(a, target))
                .min()
                .unwrap_or(i32::MAX)
        };

        // Fog-honest distance to nearest explored enemy city or visible enemy
        // military unit.
        let mut enemy_dist = i32::MAX;
        for city in g.cities.values() {
            if enemies.contains(&city.owner) && g.players[pid].explored.contains(&city.pos) {
                enemy_dist = enemy_dist.min(min_dist_to(city.pos));
            }
        }
        for (&uid, u) in &g.units {
            if enemies.contains(&u.owner)
                && g.unit_visible_to(uid, pid)
                && g.rules
                    .units
                    .get(u.kind)
                    .is_some_and(|s| s.class == "military")
            {
                enemy_dist = enemy_dist.min(min_dist_to(u.pos));
            }
        }

        // Distance to our threatened city (or nearest own city if under war).
        let threatened_dist = plan
            .threatened_city
            .and_then(|cid| g.cities.get(&cid))
            .map(|c| min_dist_to(c.pos))
            .unwrap_or(i32::MAX);
        let own_dist = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| g.cities.get(&cid))
            .map(|c| min_dist_to(c.pos))
            .min()
            .unwrap_or(i32::MAX);

        let in_offensive_theater = enemy_dist <= MAX_OFFENSIVE_LEVY_DIST;
        let in_defensive_theater =
            threatened_dist <= MAX_DEFENSIVE_LEVY_DIST || (urgent_defense && own_dist <= 10);
        if !in_offensive_theater && !in_defensive_theater {
            return None;
        }

        let strength_per_gold = effective_strength / cost;
        if strength_per_gold < MIN_STRENGTH_PER_GOLD {
            return None;
        }

        let best_theater_dist = enemy_dist.min(threatened_dist);
        let proximity_mult = if best_theater_dist <= 6 {
            2.2
        } else if best_theater_dist <= 10 {
            1.55
        } else {
            1.0
        };
        let defense_mult = if threatened_dist <= MAX_DEFENSIVE_LEVY_DIST {
            1.35
        } else {
            1.0
        };
        let score = strength_per_gold * proximity_mult * defense_mult;
        Some((score, effective_strength))
    }

    /// Execute the highest-value theater-relevant City-State military levy when
    /// at war with a major power. Respects `floor` (upgrade/upkeep floor) and
    /// strategy-appropriate treasury reserves.
    pub(super) fn levy_theater_city_state_military(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        floor: f64,
    ) -> bool {
        if !self.levies_price_theater_reach_and_strength || !self.plays_planning_rules() {
            return false;
        }
        let enemies = self.one_war_enemies(g, pid);
        if enemies.is_empty() {
            return false;
        }
        let urgent = matches!(
            plan.strategy,
            GrandStrategy::Conquest | GrandStrategy::Recovery
        ) || plan.threatened_city.is_some();
        let reserve_share = if urgent { 0.20 } else { 0.35 };
        let spendable = (g.players[pid].gold * (1.0 - reserve_share) - 20.0)
            .min(g.players[pid].gold - floor)
            .max(0.0);
        if spendable <= 0.0 {
            return false;
        }

        let best = g
            .players
            .iter()
            .filter(|minor| minor.is_city_state() && minor.alive)
            .filter_map(|minor| {
                let (score, strength) =
                    self.theater_levy_score(g, pid, minor.id, plan, &enemies, spendable)?;
                Some((score, strength, std::cmp::Reverse(minor.id), minor.id))
            })
            .max_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then_with(|| a.1.total_cmp(&b.1))
                    .then_with(|| a.2.cmp(&b.2))
            })
            .map(|(_, _, _, id)| id);

        let Some(player) = best else {
            return false;
        };
        g.apply(pid, &Action::LevyMilitary { player }).is_ok()
    }
}

#[cfg(test)]
#[path = "levies_price_theater_reach_and_strength/tests.rs"]
mod tests;
