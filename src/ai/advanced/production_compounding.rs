//! Price the industrial foundation by time to repay the remaining investment.
//!
//! Named lanes already owe industrial buildings, but discretionary bids and
//! research reservations can still take every queue before that debt is paid.
//! Reserve profitable infrastructure and compare it with research explicitly.
//! Build time and projected production returned set the investment clock; the
//! separately screened adaptive treatment retains its measured expression.

use super::{AdvancedAi, ChainRung, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::{City, Game, Item};
use crate::name::Name;
use crate::rules::{BuildingSpec, Yields};

impl AdvancedAi {
    /// Whether `building` belongs to the production-foundation set: always
    /// Industrial Zone buildings, and under
    /// `production-foundation-includes-harbor-and-water-mill` also Water Mill
    /// (and replacements), Shipyard (and replacements), and Encampment
    /// production buildings.
    fn is_foundation_building(&self, g: &Game, building: Name, spec: &BuildingSpec) -> bool {
        if spec.wonder {
            return false;
        }
        if spec
            .district
            .is_some_and(|d| g.district_family(d) == "industrial_zone")
        {
            return true;
        }
        if !self.production_foundation_includes_harbor_and_water_mill {
            return false;
        }
        building == "water_mill"
            || spec.replaces == Some(crate::name!("water_mill"))
            || building == "shipyard"
            || spec.replaces == Some(crate::name!("shipyard"))
            || (spec
                .district
                .is_some_and(|d| g.district_family(d) == "encampment")
                && spec.yields.production > 0.0)
    }

    /// Direct per-turn Production added by `spec` in `city`, including Harbor /
    /// Industrial Zone adjacency-copying effects and unimproved coast Production
    /// on Shipyards.
    fn foundation_direct_production(&self, g: &Game, city: &City, spec: &BuildingSpec) -> f64 {
        let mut prod = spec.yields.production;
        if !self.production_foundation_includes_harbor_and_water_mill {
            return prod;
        }
        prod += Self::building_adjacency_yields(g, city, spec).production;
        let coast_per = spec
            .effects
            .get("unimproved_coast_production")
            .copied()
            .unwrap_or(0.0);
        if coast_per > 0.0 {
            let unimproved_coast = city
                .owned_tiles
                .iter()
                .filter(|pos| {
                    g.map.tiles.get(*pos).is_some_and(|tile| {
                        tile.terrain == crate::name!("coast")
                            && tile.improvement.is_none()
                            && tile.district.is_none()
                    })
                })
                .count()
                .min(city.pop.max(1) as usize);
            prod += coast_per * unimproved_coast as f64;
        }
        prod
    }

    /// Payback horizon using an explicit per-turn local Production gain.
    #[allow(clippy::too_many_arguments)]
    fn foundation_horizon_with_gain(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        local_prod: f64,
        regional: f64,
        strategy: GrandStrategy,
    ) -> f64 {
        let per_production = self.yield_value(
            Yields {
                production: 1.0,
                ..Yields::default()
            },
            strategy,
        ) * 42.0;
        let gain = local_prod + regional / per_production;
        if gain <= 0.0 {
            return self.chain_horizon(g, ChainRung::Building);
        }
        let remaining = if g.max_turns > 0 {
            g.max_turns.saturating_sub(g.turn) as f64
        } else {
            g.game_speed.turn_limit() as f64 * 0.16
        };
        let earning_turns = (remaining - self.production_build_turns(g, pid, cid, item)).max(0.0);
        let cost = g.item_remaining_cost_for_city(pid, cid, item);
        if earning_turns <= 0.0 {
            return 0.0;
        }
        (earning_turns * gain / cost.max(1.0)).clamp(0.0, 1.0)
    }

    /// The Science reservation must compare its owed research building with
    /// the production foundation using the same scorer as the normal queue.
    /// Otherwise a higher industrial bid can never affect the actual choice.
    pub(super) fn research_or_industrial_foundation(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        research: Item,
        plan: &StrategicPlan,
    ) -> Item {
        let lane_eligible = if self.production_foundation_includes_harbor_and_water_mill {
            self.active_victory_target(g).is_some()
        } else {
            self.active_victory_target(g) == Some(VictoryTarget::Science)
        };
        if !lane_eligible || !g.can_produce(pid, cid, &research) {
            return research;
        }
        let city = &g.cities[&cid];
        let counts = self.counts(g, pid);
        let mut best_score = self.production_value(g, pid, cid, &research, plan, &counts);
        let mut best = research;
        for (building, spec) in &g.rules.buildings {
            if !self.is_foundation_building(g, *building, spec) {
                continue;
            }
            let candidate = Item::Building {
                building: *building,
            };
            if !g.can_produce(pid, cid, &candidate) {
                continue;
            }
            let is_iz = spec
                .district
                .is_some_and(|d| g.district_family(d) == "industrial_zone");
            if !is_iz {
                let local_prod = self.foundation_direct_production(g, city, spec);
                if local_prod <= 0.0
                    || self.foundation_horizon_with_gain(
                        g,
                        pid,
                        cid,
                        &candidate,
                        local_prod,
                        0.0,
                        plan.strategy,
                    ) < 1.0
                {
                    continue;
                }
            }
            let score = self.production_value(g, pid, cid, &candidate, plan, &counts);
            if score > best_score {
                best_score = score;
                best = candidate;
            }
        }
        best
    }

    /// Repayable industrial infrastructure precedes discretionary production
    /// in an idle, safe city. Research, survival, growth, solvency and amenity
    /// reservations run first; an active launch city keeps its project queue.
    pub(super) fn profitable_industrial_foundation(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
    ) -> Option<Item> {
        let target = self.active_victory_target(g)?;
        let city = &g.cities[&cid];
        if !city.queue.is_empty()
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            || (target == VictoryTarget::Science && Self::city_has_spaceport(g, cid))
        {
            return None;
        }
        let counts = self.counts(g, pid);
        let mut best: Option<(f64, Item)> = None;
        for (building, spec) in &g.rules.buildings {
            if !self.is_foundation_building(g, *building, spec) {
                continue;
            }
            let local_prod = self.foundation_direct_production(g, city, spec);
            if local_prod <= 0.0 {
                continue;
            }
            let item = Item::Building {
                building: *building,
            };
            if !g.can_produce(pid, cid, &item) {
                continue;
            }
            let regional =
                self.regional_production_reach(g, pid, city, building, spec, plan.strategy);
            if self.foundation_horizon_with_gain(
                g,
                pid,
                cid,
                &item,
                local_prod,
                regional,
                plan.strategy,
            ) < 1.0
            {
                continue;
            }
            let score = self.production_value(g, pid, cid, &item, plan, &counts);
            if score > 0.0 && best.as_ref().is_none_or(|(old, _)| score > *old) {
                best = Some((score, item));
            }
        }
        best.map(|(_, item)| item)
    }

    /// Full premium when the remaining production repays itself before the
    /// clock; proportional credit when only part can return. Regional reach
    /// retains its existing overlap exclusions and uncertainty discount.
    /// This changes investment priority, not rules, yields, or build costs.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn industrial_investment_horizon(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        spec: &BuildingSpec,
        regional: f64,
        strategy: GrandStrategy,
    ) -> f64 {
        let local_prod = g.cities.get(&cid).map_or(spec.yields.production, |city| {
            self.foundation_direct_production(g, city, spec)
        });
        self.foundation_horizon_with_gain(g, pid, cid, item, local_prod, regional, strategy)
    }
}

#[cfg(test)]
mod tests;
