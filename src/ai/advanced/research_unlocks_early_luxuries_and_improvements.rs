//! `research-unlocks-early-luxuries-and-improvements`: unlock cheap Ancient
//! resource-connection and Production/Housing improvement techs early when
//! the empire already owns unimproved Luxuries or dense Hill/Pasture/Quarry/
//! Coastal clusters inside its borders.
//!
//! Why:
//! - In live Series 3 Game 4, `p2` owned Silk inside its borders from turn 6,
//!   trained a Builder at t13-20 that had to build generic Farms because
//!   Irrigation was not researched until t28, and waited until t43 to connect
//!   Silk; `p3` did not research Mining until t44 or Irrigation by t50 while
//!   3 cities hit Amenity deficit by t46.
//! - Both `connect-the-luxury` and `connect-the-luxury-2` are off in live
//!   genomes, and neither checks high-density owned Hill/Pasture/Quarry/
//!   Coastal clusters whose cheap Ancient unlocks (`mining`, `animal_husbandry`,
//!   `masonry`, `sailing`) immediately raise Production (+23 wins/+20% Prod)
//!   and Housing (+16 wins/+2 Housing) empire-wide.
//!
//! Uses only own owned tiles, own cities, own techs/civics, and standard Civ VI
//! rules. Opt-in (`research_unlocks_early_luxuries_and_improvements = false`)
//! and gated on `self.plays_planning_rules()`.

use super::*;
use std::collections::BTreeSet;

/// Maximum estimated scaled turns for an early unowned Luxury unlock chain
/// (widened when Amenities are already tight or a Builder is active/queued).
const LUXURY_TECH_MAX_TURNS: f64 = 8.0;
const LUXURY_TECH_URGENT_MAX_TURNS: f64 = 12.0;
/// Maximum estimated scaled turns for a high-density early improvement unlock
/// (`mining`, `animal_husbandry`, `masonry`, `sailing`).
const IMPROVEMENT_CLUSTER_MAX_TURNS: f64 = 6.0;
/// Stop overriding generic tech weights for Ancient improvement clusters once
/// the empire already knows this many technologies.
const EARLY_CLUSTER_MAX_TECHS: usize = 12;

impl AdvancedAi {
    /// Total unresearched science cost of `target` plus its missing
    /// prerequisites (bounded recursion on the DAG), returning `f64::INFINITY`
    /// if the tech is missing from rules.
    fn missing_tech_chain_cost(g: &Game, pid: usize, target: Name) -> f64 {
        fn collect(g: &Game, pid: usize, tech: Name, seen: &mut BTreeSet<Name>) -> bool {
            if g.players[pid].techs.contains(&tech) || !seen.insert(tech) {
                return true;
            }
            let Some(spec) = g.rules.techs.get(tech) else {
                return false;
            };
            for &prereq in &spec.requires {
                if !collect(g, pid, prereq, seen) {
                    return false;
                }
            }
            true
        }
        let mut needed = BTreeSet::new();
        if !collect(g, pid, target, &mut needed) {
            return f64::INFINITY;
        }
        needed
            .into_iter()
            .filter_map(|tech| {
                g.rules
                    .techs
                    .get(tech)
                    .map(|spec| g.game_speed.scale(spec.cost))
            })
            .sum()
    }

    /// Choose an early Luxury-connecting or high-density improvement-unlocking
    /// tech goal for `lane_technology`. Returns `None` when the gene is off,
    /// when `!self.plays_planning_rules()`, or when no owned cluster qualifies.
    pub(super) fn early_luxury_and_improvement_tech_goal(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<&'static str> {
        if !self.research_unlocks_early_luxuries_and_improvements || !self.plays_planning_rules() {
            return None;
        }
        let player = &g.players[pid];
        let cities = g.player_city_ids(pid);
        if cities.is_empty() {
            return None;
        }

        let science = cities
            .iter()
            .map(|&cid| g.city_yields(cid).science)
            .sum::<f64>()
            .max(1.0);
        let has_builder = g
            .units
            .values()
            .any(|u| u.owner == pid && u.kind == "builder" && u.charges > 0)
            || cities.iter().any(|&cid| {
                matches!(
                    g.cities[&cid].queue.first(),
                    Some(Item::Unit { unit }) if *unit == "builder"
                )
            });
        let amenity_tight = cities
            .iter()
            .any(|&cid| g.city_amenity_surplus(&g.cities[&cid]) <= 0);

        // Track Luxuries already connected by an owned improvement or city center.
        let mut connected_luxuries: BTreeSet<Name> = BTreeSet::new();
        for &cid in &cities {
            let city = &g.cities[&cid];
            if let Some(res) = g.map.get(city.pos).and_then(|t| t.resource) {
                if g.rules
                    .resources
                    .get(res)
                    .is_some_and(|spec| spec.class == "luxury")
                {
                    connected_luxuries.insert(res);
                }
            }
            for &pos in &city.owned_tiles {
                if let Some(tile) = g.map.get(pos) {
                    if tile.improvement.is_some() && !tile.pillaged {
                        if let Some(res) = tile.resource {
                            if g.rules
                                .resources
                                .get(res)
                                .is_some_and(|spec| spec.class == "luxury")
                            {
                                connected_luxuries.insert(res);
                            }
                        }
                    }
                }
            }
        }

        let unlocked = |tech: &Option<Name>, civic: &Option<Name>| {
            tech.as_ref().is_none_or(|t| player.techs.contains(t))
                && civic.as_ref().is_none_or(|c| player.civics.contains(c))
        };

        // Priority 1: Unconnected NEW Luxury inside our borders.
        let luxury_turn_cap = if amenity_tight || has_builder {
            LUXURY_TECH_URGENT_MAX_TURNS
        } else {
            LUXURY_TECH_MAX_TURNS
        };
        let mut best_luxury: Option<(f64, Name)> = None;
        for &cid in &cities {
            let city = &g.cities[&cid];
            for &pos in &city.owned_tiles {
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if tile.improvement.is_some()
                    || tile.district.is_some()
                    || tile.district_foundation.is_some()
                    || tile.wonder.is_some()
                {
                    continue;
                }
                let Some(resource) = tile.resource else {
                    continue;
                };
                if connected_luxuries.contains(&resource)
                    || !g
                        .rules
                        .resources
                        .get(resource)
                        .is_some_and(|spec| spec.class == "luxury")
                {
                    continue;
                }
                let takers: Vec<_> = g
                    .rules
                    .improvements
                    .values()
                    .filter(|spec| spec.resources.contains(&resource))
                    .collect();
                if takers.iter().any(|spec| unlocked(&spec.tech, &spec.civic)) {
                    continue;
                }
                for spec in takers {
                    let Some(tech) = spec.tech else {
                        continue;
                    };
                    if player.techs.contains(&tech)
                        || spec
                            .civic
                            .as_ref()
                            .is_some_and(|civic| !player.civics.contains(civic))
                    {
                        continue;
                    }
                    let chain_cost = Self::missing_tech_chain_cost(g, pid, tech);
                    let turns = chain_cost / science;
                    if turns <= luxury_turn_cap
                        && best_luxury.is_none_or(|(best_cost, best_tech)| {
                            chain_cost < best_cost - 1e-9
                                || ((chain_cost - best_cost).abs() <= 1e-9 && tech < best_tech)
                        })
                    {
                        best_luxury = Some((chain_cost, tech));
                    }
                }
            }
        }
        if let Some((_, tech)) = best_luxury {
            return Some(tech.as_str());
        }

        // Priority 2: High-density early Production/Housing improvement clusters
        // (Mining for Hills/Mines, Animal Husbandry for Pastures/Camps, Masonry
        // for Quarries, Sailing for Fishing Boats).
        if player.techs.len() >= EARLY_CLUSTER_MAX_TECHS {
            return None;
        }
        let mut mining_tiles = 0usize;
        let mut pasture_camp_tiles = 0usize;
        let mut quarry_tiles = 0usize;
        let mut coastal_resource_tiles = 0usize;

        for &cid in &cities {
            let city = &g.cities[&cid];
            for &pos in &city.owned_tiles {
                if pos == city.pos || g.wdist(city.pos, pos) > 2 {
                    continue;
                }
                let Some(tile) = g.map.get(pos) else {
                    continue;
                };
                if tile.improvement.is_some()
                    || tile.district.is_some()
                    || tile.district_foundation.is_some()
                    || tile.wonder.is_some()
                    || tile.terrain == "mountain"
                {
                    continue;
                }
                if tile.hills && !g.rules.is_water(tile) {
                    mining_tiles += 1;
                }
                if let Some(res) = tile.resource {
                    let needs = |imp_name: &str| {
                        g.rules
                            .improvements
                            .get(imp_name)
                            .is_some_and(|spec| spec.resources.contains(&res))
                    };
                    if needs("mine") {
                        mining_tiles += 1;
                    }
                    if needs("pasture") || needs("camp") {
                        pasture_camp_tiles += 1;
                    }
                    if needs("quarry") {
                        quarry_tiles += 1;
                    }
                    if needs("fishing_boats") {
                        coastal_resource_tiles += 1;
                    }
                }
            }
        }

        let candidates = [
            (crate::name!("mining"), mining_tiles, 2usize, 1.35_f64),
            (
                crate::name!("animal_husbandry"),
                pasture_camp_tiles,
                2usize,
                1.25_f64,
            ),
            (crate::name!("masonry"), quarry_tiles, 2usize, 1.0_f64),
            (
                crate::name!("sailing"),
                coastal_resource_tiles,
                2usize,
                1.0_f64,
            ),
        ];

        let mut best_cluster: Option<(f64, Name)> = None;
        for (tech, count, min_count, weight) in candidates {
            if count < min_count || player.techs.contains(&tech) {
                continue;
            }
            let chain_cost = Self::missing_tech_chain_cost(g, pid, tech);
            let turns = chain_cost / science;
            if turns > IMPROVEMENT_CLUSTER_MAX_TURNS {
                continue;
            }
            let score = (count.min(5) as f64 * weight) / turns.max(0.5);
            if best_cluster.is_none_or(|(old_score, old_tech)| {
                score > old_score + 1e-9 || ((score - old_score).abs() <= 1e-9 && tech < old_tech)
            }) {
                best_cluster = Some((score, tech));
            }
        }

        best_cluster.map(|(_, tech)| tech.as_str())
    }
}

#[cfg(test)]
mod tests;
