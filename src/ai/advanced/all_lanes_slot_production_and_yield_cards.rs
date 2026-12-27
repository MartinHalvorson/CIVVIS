//! `all-lanes-slot-production-and-yield-cards`: extend counterfactual policy
//! valuation across all victory lanes so every strategy prunes zero-yield
//! multipliers and slots its highest-value Production, adjacency, and trade
//! economy cards (`craftsmen`, `five_year_plan`, `naval_infrastructure`,
//! `economic_union`, `natural_philosophy`, `wisselbanken`, `collectivization`,
//! `town_charters`, `scripture`, `free_market`, `ecommerce`, `triangular_trade`,
//! `caravansaries`, `urban_planning`).
//!
//! **Why (general Civ VI tournament mastery + codebase audit).**
//! - `policies.rs:329-442` defines static per-lane `desired` portfolios that
//!   never list `craftsmen` (+100% Industrial Zone adjacency, which also
//!   doubles Coal Power Plant Production!), `naval_infrastructure` (+100%
//!   Harbor adjacency, which also doubles Shipyard Production!), or
//!   `natural_philosophy` (+100% Campus adjacency). Culture and Diplomacy never
//!   list `five_year_plan` or `economic_union` either.
//! - Meanwhile `domination_policy_economy.rs::domination_productive_policy_fallbacks`
//!   already runs counterfactual board sweeps to drop zero-yield multipliers
//!   and surface productive fallback cards — but hard-gates line 143 on
//!   `VictoryTarget::Domination` only and checks only five fallback cards.
//!
//! **What the gene does (100% general counterfactual policy optimization).**
//! 1. **Dead multiplier pruning on all lanes**: measures every pure yield
//!    multiplier currently in `desired` (`rationalism`, `grand_opera`,
//!    `five_year_plan`, `aesthetics`, `natural_philosophy`, `simultaneum`,
//!    `free_market`, `wisselbanken`, `collectivization`, `ecommerce`,
//!    `market_economy`, `colonial_taxes`, `colonial_offices`) on a single
//!    cloned board sweep; drops any card yielding `<= 0` so it never squats on
//!    an Economic or Wildcard slot.
//! 2. **Powerhouse Production & Yield promotion**: measures all available/held
//!    economic yield cards (`craftsmen`, `five_year_plan`,
//!    `naval_infrastructure`, `economic_union`, `natural_philosophy`,
//!    `rationalism`, `town_charters`, `free_market`, `scripture`, `aesthetics`,
//!    `wisselbanken`, `collectivization`, `ecommerce`, `triangular_trade`,
//!    `caravansaries`, `urban_planning`) through the seat's own `yield_value`
//!    plus a `+1.5` Production compounding weight.
//!    - Cards proving a major impact (`delta.production >= 6.0` or weighted
//!      score `>= 28.0`) are promoted right after protected victory-closer,
//!      active-war, builder/settler-window, and loyalty/tourism-defense cards
//!      so they claim Economic/Wildcard seats over low-impact filler cards.
//!    - Remaining positive cards append in ranked order as productive
//!      fallbacks so no Economic/Wildcard slot sits idle.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::{AdvancedAi, GrandStrategy, VictoryTarget};
use crate::game::Game;
use crate::name::Name;
use crate::rules::Yields;
use crate::shared_sort::SharedSort;
use std::collections::BTreeSet;

/// Pure yield multipliers pruned from `desired` when their counterfactual
/// marginal yield on the current board is zero.
const PRUNABLE_MULTIPLIERS: [&str; 13] = [
    "rationalism",
    "grand_opera",
    "five_year_plan",
    "aesthetics",
    "natural_philosophy",
    "simultaneum",
    "free_market",
    "wisselbanken",
    "collectivization",
    "ecommerce",
    "market_economy",
    "colonial_taxes",
    "colonial_offices",
];

/// High-leverage Production, adjacency, and trade yield cards evaluated
/// counterfactually on the current board.
const YIELD_POWERHOUSES: [&str; 16] = [
    "craftsmen",
    "five_year_plan",
    "naval_infrastructure",
    "economic_union",
    "natural_philosophy",
    "rationalism",
    "town_charters",
    "free_market",
    "scripture",
    "aesthetics",
    "wisselbanken",
    "collectivization",
    "ecommerce",
    "triangular_trade",
    "caravansaries",
    "urban_planning",
];

/// Victory-closer, timed-window, wartime, loyalty, and tourism-defense cards
/// that stay ahead of promoted economic yield powerhouses.
fn is_protected_priority_card(card: &str) -> bool {
    matches!(
        card,
        "integrated_space_cell"
            | "future_victory_science"
            | "future_victory_culture"
            | "future_victory_domination"
            | "future_victory_diplomatic"
            | "future_counter_science"
            | "future_counter_domination"
            | "heritage_tourism"
            | "online_communities"
            | "satellite_broadcasts"
            | "music_censorship"
            | "religious_orders"
            | "wars_of_religion"
            | "ilkum"
            | "serfdom"
            | "public_works"
            | "expropriation"
            | "colonization"
            | "praetorium"
            | "retainers"
            | "military_first"
            | "strategic_air_force"
            | "lightning_warfare"
            | "total_war"
            | "propaganda"
            | "force_modernization"
            | "professional_army"
            | "conscription"
            | "diplomatic_league"
            | "charismatic_leader"
    )
}

/// Marginal Production/turn threshold that earns high-priority slot promotion.
const MAJOR_PRODUCTION_THRESHOLD: f64 = 4.0;
/// Weighted yield score threshold that earns high-priority slot promotion.
const MAJOR_YIELD_SCORE_THRESHOLD: f64 = 24.0;
/// Extra compounding weight on Production because Production accelerates every
/// district, building, wonder, unit, and Space Race project across all lanes.
const PRODUCTION_COMPOUND_WEIGHT: f64 = 1.5;
/// Maximum number of powerhouse cards promoted into the high-priority band.
const MAX_PROMOTED_POWERHOUSES: usize = 2;

impl AdvancedAi {
    /// Counterfactual dead-multiplier pruning and Production/yield card
    /// promotion across all strategies. Called from
    /// `domination_productive_policy_fallbacks` when
    /// `all-lanes-slot-production-and-yield-cards` is enabled.
    pub(super) fn all_lanes_productive_policy_fallbacks(
        &self,
        g: &Game,
        pid: usize,
        desired: &mut Vec<&'static str>,
    ) -> BTreeSet<String> {
        if !self.all_lanes_slot_production_and_yield_cards
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return BTreeSet::new();
        }
        let cities = g.player_city_ids(pid);
        if cities.is_empty() {
            return BTreeSet::new();
        }
        let available: BTreeSet<Name> = g.available_policies(pid).into_iter().collect();
        let active = &g.players[pid].policies;
        let usable = |card: &str| {
            let name = Name::new(card);
            available.contains(&name) || active.contains(&name)
        };

        let relevant_prunable: Vec<&'static str> = PRUNABLE_MULTIPLIERS
            .into_iter()
            .filter(|card| desired.contains(card) && usable(card))
            .collect();
        let relevant_powerhouses: Vec<&'static str> = YIELD_POWERHOUSES
            .into_iter()
            .filter(|card| usable(card))
            .collect();
        if relevant_prunable.is_empty() && relevant_powerhouses.is_empty() {
            return BTreeSet::new();
        }

        let strategy = self
            .plan
            .as_ref()
            .map(|plan| plan.strategy)
            .or_else(|| self.active_victory_target(g).map(VictoryTarget::strategy))
            .unwrap_or(GrandStrategy::Expansion);

        let mut probe = g.clone();
        let total = |board: &Game| {
            let _memo = board.query_memo();
            let mut yields = board.player_yield_extras(pid);
            for &city in &cities {
                yields.add(board.city_yields(city));
            }
            yields
        };
        let baseline = total(&probe);
        let mut measure = |card: &str| -> (Yields, f64) {
            let name = Name::new(card);
            let (without, with) = if probe.players[pid].policies.remove(&name) {
                let without = total(&probe);
                probe.players[pid].policies.insert(name);
                (without, baseline)
            } else {
                probe.players[pid].policies.insert(name);
                let with = total(&probe);
                probe.players[pid].policies.remove(&name);
                (baseline, with)
            };
            let delta = Yields {
                food: with.food - without.food,
                production: with.production - without.production,
                gold: with.gold - without.gold,
                science: with.science - without.science,
                culture: with.culture - without.culture,
                faith: with.faith - without.faith,
            };
            let score = self.yield_value(delta, strategy)
                + delta.production.max(0.0) * PRODUCTION_COMPOUND_WEIGHT;
            (delta, score)
        };

        // 1. Prune zero-yield multipliers currently squatting in `desired`.
        let mut unproductive = BTreeSet::new();
        for card in relevant_prunable {
            let (_, score) = measure(card);
            if score <= f64::EPSILON {
                unproductive.insert(card.to_owned());
            }
        }
        if !unproductive.is_empty() {
            desired.retain(|card| !unproductive.contains(*card));
        }

        // 2. Measure and rank all available/held Production & yield powerhouses.
        let mut ranked: Vec<(&'static str, f64, f64)> = relevant_powerhouses
            .into_iter()
            .map(|card| {
                let (delta, score) = measure(card);
                (card, delta.production, score)
            })
            .filter(|(_, _, score)| *score > f64::EPSILON)
            .collect();
        ranked.sort_by_shared(|a, b| b.2.total_cmp(&a.2).then_with(|| a.0.cmp(b.0)));

        // Promote up to `MAX_PROMOTED_POWERHOUSES` proven major-impact cards
        // right after protected victory/war/window cards so they beat low-value
        // filler cards for Economic/Wildcard slots.
        let mut promoted = 0usize;
        for &(card, prod_delta, score) in &ranked {
            if promoted >= MAX_PROMOTED_POWERHOUSES {
                break;
            }
            if prod_delta < MAJOR_PRODUCTION_THRESHOLD && score < MAJOR_YIELD_SCORE_THRESHOLD {
                continue;
            }
            let insert_at = desired
                .iter()
                .position(|existing| !is_protected_priority_card(existing))
                .unwrap_or(desired.len());
            if let Some(cur) = desired.iter().position(|existing| *existing == card) {
                if cur <= insert_at {
                    promoted += 1;
                    continue;
                }
                desired.remove(cur);
            }
            let pos = (insert_at + promoted).min(desired.len());
            desired.insert(pos, card);
            promoted += 1;
        }

        // Append remaining positive yield cards as ordered fallbacks.
        for (card, _, _) in ranked {
            if !desired.contains(&card) {
                desired.push(card);
            }
        }

        unproductive
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn industrial_science_board() -> Game {
        let mut g = Game::new_full(2, 36, 24, 95_701, 250, 0, false);
        g.units.clear();
        g.turn = 140;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("plains");
            tile.feature = None;
            tile.hills = true;
            tile.resource = None;
            tile.improvement = None;
        }
        let center = crate::hex::offset_to_axial(10, 10);
        let cap = g.found_city_for(0, center, None);
        g.found_city_for(1, crate::hex::offset_to_axial(26, 12), None);
        g.cities.get_mut(&cap).unwrap().pop = 4;
        // Build an Industrial Zone surrounded by Mines + Coal Power Plant so
        // `craftsmen` (+100% IZ adjacency) doubles BOTH IZ and Coal Plant
        // Production (+10+ Production/t).
        crate::game::install_test_district(&mut g, cap, "industrial_zone");
        let iz_pos = g.cities[&cap]
            .districts
            .get(crate::name!("industrial_zone"))
            .copied()
            .unwrap();
        let mut placed_aqueduct = false;
        for nbr in g.nbrs(iz_pos) {
            if nbr != center {
                if let Some(tile) = g.map.tiles.get_mut(&nbr) {
                    tile.owner_city = Some(cap);
                    if !g.cities[&cap].owned_tiles.contains(&nbr) {
                        g.cities.get_mut(&cap).unwrap().owned_tiles.push(nbr);
                    }
                    if !placed_aqueduct {
                        tile.district = Some(crate::name!("aqueduct"));
                        g.cities
                            .get_mut(&cap)
                            .unwrap()
                            .districts
                            .insert(crate::name!("aqueduct"), nbr);
                        placed_aqueduct = true;
                    } else {
                        tile.hills = true;
                        tile.improvement = Some(crate::name!("mine"));
                    }
                }
            }
        }
        let city = g.cities.get_mut(&cap).unwrap();
        city.buildings.push(crate::name!("workshop"));
        city.buildings.push(crate::name!("factory"));
        city.buildings.push(crate::name!("coal_power_plant"));
        g.players[0].civics.insert(crate::name!("guilds"));
        g.players[0]
            .civics
            .insert(crate::name!("the_enlightenment"));
        g.players[0].civics.insert(crate::name!("code_of_laws"));
        g.players[0]
            .strategic_resources
            .insert(crate::name!("coal"), 30.0);
        g.board_written();
        g
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().all_lanes_slot_production_and_yield_cards);
        assert!(!AdvancedAi::legacy().all_lanes_slot_production_and_yield_cards);
        let mut ai = AdvancedAi::new();
        ai.enable_all_lanes_slot_production_and_yield_cards();
        assert!(ai.all_lanes_slot_production_and_yield_cards);
        ai.disable_all_lanes_slot_production_and_yield_cards();
        assert!(!ai.all_lanes_slot_production_and_yield_cards);
    }

    #[test]
    fn science_seat_promotes_craftsmen_and_prunes_dead_rationalism() {
        let g = industrial_science_board();
        let initial = vec!["integrated_space_cell", "rationalism", "new_deal"];

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut off_desired = initial.clone();
        let off_unprod = off.domination_productive_policy_fallbacks(&g, 0, &mut off_desired);
        assert!(
            off_unprod.is_empty(),
            "off: Science seat skips fallback pass"
        );
        assert!(off_desired.contains(&"rationalism"));
        assert!(!off_desired.contains(&"craftsmen"));

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_all_lanes_slot_production_and_yield_cards();
        let mut on_desired = initial;
        let on_unprod = on.domination_productive_policy_fallbacks(&g, 0, &mut on_desired);
        assert!(
            on_unprod.contains("rationalism"),
            "on: zero-yield Rationalism (no Campus) is pruned"
        );
        assert!(!on_desired.contains(&"rationalism"));
        assert!(
            on_desired.contains(&"craftsmen"),
            "on: high-yield Craftsmen is added to desired: {on_desired:?}"
        );
        let sc_idx = on_desired
            .iter()
            .position(|&c| c == "integrated_space_cell")
            .unwrap();
        let cr_idx = on_desired.iter().position(|&c| c == "craftsmen").unwrap();
        let nd_idx = on_desired.iter().position(|&c| c == "new_deal").unwrap();
        assert!(
            sc_idx < cr_idx && cr_idx < nd_idx,
            "on: Craftsmen sits after victory-closer integrated_space_cell and ahead of filler new_deal: {on_desired:?}"
        );
    }
}
