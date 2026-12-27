//! `all-lanes-earn-production-eurekas` (opt-in): extends high-value universal
//! economy/production Eureka and Inspiration chasing beyond the Science lane:
//!
//! 1. **Builders (`builders.rs`):** pays a Builder improvement premium when
//!    laying the final missing Mines (Apprenticeship -> +1 Prod on every Mine
//!    and Industrial Zone unlock), Quarry (Masonry -> Walls), Pasture
//!    (Horseback Riding), Lumber Mill (Mass Production -> Shipyards), or
//!    Farms (Feudalism -> +2 Builder charges policy) across Diplomacy, Culture,
//!    Domination, Religion, and Score seats (and Feudalism on Science seats),
//!    avoiding double-counting with `science-road-builds-its-eurekas`.
//! 2. **Peacetime 1-short building claims (`hint_runs_the_claims.rs`):** when
//!    at peace with all majors and exactly 1 Workshop short of Industrialization
//!    (+1 Prod on Mines & Factories) or 1 Water Mill short of Construction
//!    (Lumber Mills), lets the fastest calm city claim that final building
//!    ahead of routine filler work.
//!
//! Directly targets the empirically proven #1 economy lever (+20% Production =
//! +23 wins) across all victory lanes under 100% Civ VI tournament rules. Off
//! by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical).

use super::*;
use crate::shared_sort::SharedSort;

const ALL_LANES_EUREKA_BUILDER_PREMIUM: f64 = 18.0;
const ALL_LANES_EUREKA_BUILDING_MAX_STANDARD_TURNS: u32 = 12;

/// Universal production/economy tech Eurekas chased by Builders:
/// `(tech, prerequisite_already_owned, max_shortfall)`.
const TECH_BUILDER_EUREKAS: [(&str, &str, i64); 4] = [
    ("apprenticeship", "mining", 3),
    ("masonry", "mining", 1),
    ("horseback_riding", "animal_husbandry", 1),
    ("mass_production", "machinery", 1),
];

/// Peacetime 1-short production building Eurekas:
/// `(tech, prerequisite_owned, building)`.
const TECH_BUILDING_EUREKAS: [(&str, &str, &str); 2] = [
    ("industrialization", "apprenticeship", "workshop"),
    ("construction", "wheel", "water_mill"),
];

impl AdvancedAi {
    fn trigger_matches_improvement(
        g: &Game,
        trigger: &str,
        improvement: &str,
        resource: Option<&str>,
    ) -> bool {
        if let Some(named) = trigger.strip_prefix("improvement:") {
            named == improvement
        } else if let Some(named) = trigger.strip_prefix("improvement_on_resource:") {
            named == improvement && resource.is_some()
        } else if let Some(wanted) = trigger.strip_prefix("improve_resource:") {
            resource == Some(wanted) && Self::improvement_connects(g, improvement, wanted)
        } else {
            false
        }
    }

    /// Builder improvement premium for universal economy/production Eurekas
    /// and Feudalism's 6-Farm Inspiration. Zero when off, frozen, or already
    /// paid by `science-road-builds-its-eurekas`.
    pub(super) fn all_lanes_production_eureka_builder_premium(
        &self,
        g: &Game,
        pos: Pos,
        improvement: &str,
    ) -> f64 {
        if !self.all_lanes_earn_production_eurekas || !self.plays_planning_rules() {
            return 0.0;
        }
        if self.science_road_builder_premium(g, pos, improvement) > 0.0 {
            return 0.0;
        }
        let Some(tile) = g.map.get(pos) else {
            return 0.0;
        };
        let Some(pid) = tile
            .owner_city
            .and_then(|cid| g.cities.get(&cid))
            .map(|city| city.owner)
        else {
            return 0.0;
        };
        let player = &g.players[pid];
        let resource = tile.resource.as_deref();
        let total_charges: i64 = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && unit.kind == "builder")
            .map(|unit| i64::from(unit.charges.max(0)))
            .sum();
        if total_charges <= 0 {
            return 0.0;
        }

        // Check universal tech Eurekas (Mines/Quarry/Pasture/Lumber Mill).
        for &(tech_str, prereq_str, max_short) in &TECH_BUILDER_EUREKAS {
            let tech = Name::new(tech_str);
            let prereq = Name::new(prereq_str);
            if player.techs.contains(&tech)
                || player.boosted_techs.contains(&tech)
                || !player.techs.contains(&prereq)
            {
                continue;
            }
            let Some(boost) = g.rules.techs.get(tech).and_then(|s| s.boost.as_ref()) else {
                continue;
            };
            if !Self::trigger_matches_improvement(g, boost.trigger.as_str(), improvement, resource)
            {
                continue;
            }
            let (have, need) = g.boost_progress(pid, boost);
            if let Some(short) = Game::boost_shortfall(have, need) {
                if short <= max_short && total_charges >= short {
                    return ALL_LANES_EUREKA_BUILDER_PREMIUM;
                }
            }
        }

        // Check Feudalism's 6-Farm Inspiration (+2 Builder charges policy).
        let feudalism = crate::name!("feudalism");
        if !player.civics.contains(&feudalism)
            && !player.boosted_civics.contains(&feudalism)
            && (player.civics.contains(&crate::name!("early_empire"))
                || player
                    .civics
                    .contains(&crate::name!("political_philosophy")))
        {
            if let Some(boost) = g.rules.civics.get(feudalism).and_then(|s| s.boost.as_ref()) {
                if Self::trigger_matches_improvement(
                    g,
                    boost.trigger.as_str(),
                    improvement,
                    resource,
                ) {
                    let (have, need) = g.boost_progress(pid, boost);
                    if let Some(short) = Game::boost_shortfall(have, need) {
                        if short <= 2 && total_charges >= short {
                            return ALL_LANES_EUREKA_BUILDER_PREMIUM;
                        }
                    }
                }
            }
        }

        0.0
    }

    fn all_lanes_eureka_may_defer(g: &Game, pid: usize, cid: u32, head: &Item) -> bool {
        let invested = g.item_invested_production(cid, head);
        let remaining = (g.item_cost_for_city(pid, cid, head) - invested).max(0.0);
        let prod = g.city_yields(cid).production.max(0.5);
        if remaining <= prod * 2.0 {
            return false;
        }
        match head {
            Item::Wonder { .. }
            | Item::Project { .. }
            | Item::Repair { .. }
            | Item::Formation { .. }
            | Item::Product { .. } => false,
            Item::Unit { unit } => {
                !matches!(
                    unit.as_str(),
                    "settler" | "builder" | "trader" | "spy" | "archaeologist"
                ) && g.rules.units[*unit].class != "religious"
            }
            Item::Building { building } => !matches!(
                building.as_str(),
                "walls"
                    | "medieval_walls"
                    | "renaissance_walls"
                    | "tsikhe"
                    | "granary"
                    | "monument"
                    | "library"
                    | "university"
                    | "research_lab"
                    | "workshop"
                    | "factory"
                    | "water_mill"
                    | "market"
                    | "lighthouse"
                    | "shrine"
                    | "temple"
            ),
            Item::District { district, .. } => {
                let family = g.district_family(*district);
                !matches!(
                    family.as_str(),
                    "campus"
                        | "industrial_zone"
                        | "government_plaza"
                        | "spaceport"
                        | "aqueduct"
                        | "theater_square"
                        | "holy_site"
                        | "commercial_hub"
                        | "harbor"
                ) && invested <= 0.0
            }
        }
    }

    /// Peacetime claim for the final Workshop (Industrialization) or Water Mill
    /// (Construction) when exactly 1 short and none is currently queued.
    pub(super) fn claim_all_lanes_production_eurekas(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.all_lanes_earn_production_eurekas || !self.plays_planning_rules() {
            return;
        }
        if plan.strategy == GrandStrategy::Recovery {
            return;
        }
        let at_major_war = g.players.iter().any(|other| {
            other.id != pid && other.alive && other.is_major() && g.is_at_war(pid, other.id)
        });
        if at_major_war {
            return;
        }

        let max_turns = g.standard_duration(ALL_LANES_EUREKA_BUILDING_MAX_STANDARD_TURNS) as f64;
        for &(tech_str, prereq_str, building_str) in &TECH_BUILDING_EUREKAS {
            let tech = Name::new(tech_str);
            let prereq = Name::new(prereq_str);
            let player = &g.players[pid];
            if player.techs.contains(&tech)
                || player.boosted_techs.contains(&tech)
                || !player.techs.contains(&prereq)
            {
                continue;
            }
            let Some(boost) = g.rules.techs.get(tech).and_then(|s| s.boost.as_ref()) else {
                continue;
            };
            let (have, need) = g.boost_progress(pid, boost);
            if Game::boost_shortfall(have, need) != Some(1) {
                continue;
            }
            let already_queued = g.player_city_ids(pid).into_iter().any(|cid| {
                g.cities[&cid].queue.iter().any(|item| {
                    matches!(item, Item::Building { building }
                        if g.building_is_family(*building, Name::new(building_str)))
                })
            });
            if already_queued {
                continue;
            }

            let mut candidates: Vec<(f64, u32, Item)> = Vec::new();
            for cid in g.player_city_ids(pid) {
                let city = &g.cities[&cid];
                if plan.threatened_city == Some(cid)
                    || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                {
                    continue;
                }
                if let Some(head) = city.queue.first() {
                    if !Self::all_lanes_eureka_may_defer(g, pid, cid, head) {
                        continue;
                    }
                }
                let Some(item) = BasicAi::civ_building(g, pid, cid, building_str) else {
                    continue;
                };
                if !g.can_produce(pid, cid, &item) {
                    continue;
                }
                let prod = g.city_yields(cid).production.max(0.5);
                let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                    let rem = (g.item_cost_for_city(pid, cid, &item)
                        - g.item_invested_production(cid, &item))
                    .max(0.0);
                    rem / prod
                });
                if turns.is_finite() && turns <= max_turns {
                    candidates.push((turns, cid, item));
                }
            }
            candidates.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            if let Some((_, cid, item)) = candidates.into_iter().next() {
                if let Some(city) = g.cities.get_mut(&cid) {
                    city.queue.retain(|existing| existing != &item);
                    city.queue.insert(0, item);
                }
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests;
