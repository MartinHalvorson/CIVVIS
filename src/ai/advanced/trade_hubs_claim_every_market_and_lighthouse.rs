//! `trade-hubs-claim-every-market-and-lighthouse` (opt-in): removes the
//! `1 + cities/3` ceiling on Market and Lighthouse claims so every calm city
//! with a standing Commercial Hub or Harbor builds its trade-route capacity
//! building (Market -> +1 Trade Route & Gold; Lighthouse -> +1 Trade Route,
//! +1/+2 Housing & coastal Food).
//!
//! Each additional Trade Route compounds Production (+23 wins lever), Housing
//! (+16 wins lever), and Gold (+9 wins lever) permanently for the rest of the
//! game. Runs calmly at peace or in safe rear cities out of war reach,
//! sparing walls, settlers, builders, traders, core science/production
//! buildings, wonders, projects, repairs, and near-done items.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical).

use super::*;
use crate::shared_sort::SharedSort;

const EVERY_TRADE_BUILDING_MAX_STANDARD_TURNS: u32 = 12;

impl AdvancedAi {
    fn trade_hub_head_may_defer(g: &Game, pid: usize, cid: u32, head: &Item) -> bool {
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
                    | "coal_power_plant"
                    | "oil_power_plant"
                    | "nuclear_power_plant"
                    | "market"
                    | "lighthouse"
                    | "shrine"
                    | "temple"
                    | "sewer"
                    | "water_mill"
                    | "shipyard"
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

    /// Claim up to one Market or Lighthouse per turn on any calm city holding
    /// a standing Commercial Hub or Harbor that has not yet unlocked its
    /// permanent +1 Trade Route slot.
    pub(super) fn claim_every_trade_hub_building(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.trade_hubs_claim_every_market_and_lighthouse || !self.plays_planning_rules() {
            return;
        }
        if plan.strategy == GrandStrategy::Recovery {
            return;
        }
        let at_major_war = g.players.iter().any(|other| {
            other.id != pid && other.alive && other.is_major() && g.is_at_war(pid, other.id)
        });
        let max_turns = g.standard_duration(EVERY_TRADE_BUILDING_MAX_STANDARD_TURNS) as f64;
        let mut candidates: Vec<(bool, f64, u32, Item)> = Vec::new();

        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if plan.threatened_city == Some(cid)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                || (at_major_war && self.hint_city_in_reach_of_war(g, pid, cid))
            {
                continue;
            }
            // Only cities that have not yet built a trade-route capacity building
            // (a city gets +1 Trade Route from either Market OR Lighthouse, not both).
            let has_slot_building = city.buildings.iter().any(|b| {
                g.rules
                    .buildings
                    .get_interned(*b)
                    .is_some_and(|spec| spec.trade_route_capacity > 0)
            });
            if has_slot_building {
                continue;
            }
            if city.queue.iter().any(|item| {
                matches!(item, Item::Building { building }
                    if g.rules.buildings.get_interned(*building)
                        .is_some_and(|spec| spec.trade_route_capacity > 0))
            }) {
                continue;
            }
            if let Some(head) = city.queue.first() {
                if !Self::trade_hub_head_may_defer(g, pid, cid, head) {
                    continue;
                }
            }
            // Prefer Lighthouse first (adds +1/+2 Housing + coastal Food + Trade Route),
            // else Market (+1 Trade Route + Gold).
            let chosen = BasicAi::civ_building(g, pid, cid, "lighthouse")
                .filter(|item| g.can_produce(pid, cid, item))
                .map(|item| (true, item))
                .or_else(|| {
                    BasicAi::civ_building(g, pid, cid, "market")
                        .filter(|item| g.can_produce(pid, cid, item))
                        .map(|item| (false, item))
                });
            let Some((is_lighthouse, item)) = chosen else {
                continue;
            };
            let prod = g.city_yields(cid).production.max(0.5);
            let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                let rem = (g.item_cost_for_city(pid, cid, &item)
                    - g.item_invested_production(cid, &item))
                .max(0.0);
                rem / prod
            });
            if turns.is_finite() && turns <= max_turns {
                candidates.push((is_lighthouse, turns, cid, item));
            }
        }

        candidates.sort_by_shared(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.total_cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
        });

        if let Some((_, _, cid, item)) = candidates.into_iter().next() {
            if let Some(city) = g.cities.get_mut(&cid) {
                city.queue.retain(|existing| existing != &item);
                city.queue.insert(0, item);
            }
        }
    }
}

#[cfg(test)]
mod tests;
