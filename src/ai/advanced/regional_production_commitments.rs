//! Credits a regional production benefit once, against completed buildings
//! and legal active commitments.

use super::*;

/// Discount applied when `regional-production-prices-full-reach` is active:
/// values regional Factories/Power Plants close to their real multi-city
/// Production return while keeping a modest timing cushion vs. local builds.
const FULL_REACH_DISCOUNT: f64 = 0.85;
/// Share of a regional building's `powered_production` effect credited per
/// newly covered city when the empire holds or produces fuel for Power.
const POWERED_REGIONAL_CREDIT_SHARE: f64 = 0.5;
/// Minimum fuel stockpile that counts as power availability without flow.
const POWER_FUEL_STOCK_FLOOR: f64 = 4.0;

fn empire_has_power_fuel(g: &Game, pid: usize) -> bool {
    ["coal", "oil", "uranium"].into_iter().any(|fuel| {
        g.strategic_resource_rate(pid, fuel) > 0.0
            || g.strategic_stockpile(pid, Name::new(fuel)) >= POWER_FUEL_STOCK_FLOOR
    })
}

impl AdvancedAi {
    /// Credit a regional production benefit once, against completed buildings
    /// and legal active commitments. Concurrent queues use estimated completion
    /// time and city id; an existing commitment precedes a new proposal.
    pub(super) fn committed_regional_production_value(
        &self,
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        building: &Name,
        spec: &crate::rules::BuildingSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        if city.buildings.contains(building) {
            return 0.0;
        }
        let item = Item::Building {
            building: *building,
        };
        let eta = |source: &crate::game::City, item: &Item| {
            g.item_remaining_cost_for_city(pid, source.id, item)
                / g.city_yields(source.id).production.max(1.0)
        };
        let committed = city.queue.first() == Some(&item);
        let candidate_eta = if committed {
            eta(city, &item)
        } else {
            f64::INFINITY
        };
        let group = spec.regional_group_of(*building);
        let mut projection = g.clone();
        for source in g
            .cities
            .values()
            .filter(|source| source.owner == pid && source.id != city.id)
        {
            let Some(
                queued @ Item::Building {
                    building: queued_building,
                },
            ) = source.queue.first()
            else {
                continue;
            };
            let queued_spec = &g.rules.buildings[queued_building];
            if queued_spec.regional_range <= 0
                || queued_spec.regional_group_of(*queued_building) != group
                || !g.can_produce(pid, source.id, queued)
            {
                continue;
            }
            let earlier = eta(source, queued)
                .total_cmp(&candidate_eta)
                .then(source.id.cmp(&city.id))
                .is_lt();
            if earlier {
                projection
                    .cities
                    .get_mut(&source.id)
                    .unwrap()
                    .buildings
                    .push(*queued_building);
            }
        }
        // Use the engine's production queries rather than duplicating its
        // district origins, range bonuses, pillaging, replacement groups,
        // power, or Vertical Integration. Each memo ends before mutation.
        let other_cities: Vec<u32> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|id| *id != city.id)
            .collect();
        let total = |board: &Game| {
            let _memo = board.query_memo();
            other_cities
                .iter()
                .map(|id| board.city_yields(*id).production)
                .sum::<f64>()
        };
        let before = total(&projection);
        projection
            .cities
            .get_mut(&city.id)
            .unwrap()
            .buildings
            .push(*building);
        let mut extra = (total(&projection) - before).max(0.0);
        let discount = if self.regional_production_prices_full_reach {
            let powered = spec
                .effects
                .get("powered_production")
                .copied()
                .unwrap_or(0.0);
            if extra > 0.0
                && powered > 0.0
                && spec.yields.production > 0.0
                && empire_has_power_fuel(g, pid)
            {
                let covered_cities = extra / spec.yields.production;
                extra += covered_cities * powered * POWERED_REGIONAL_CREDIT_SHARE;
            }
            FULL_REACH_DISCOUNT
        } else {
            REGIONAL_PRODUCTION_REACH_DISCOUNT
        };
        self.yield_value(
            Yields {
                production: extra,
                ..Yields::default()
            },
            strategy,
        ) * 42.0
            * discount
    }
}

#[cfg(test)]
mod tests;
