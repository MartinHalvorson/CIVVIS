//! `coal-plants-price-zone-adjacency`: credit a Coal Power Plant's local
//! Industrial Zone adjacency Production bonus (`production_equal_industrial_adjacency`)
//! when choosing power plants in `plant_reads_the_grid` and claiming Industrial
//! Zone tier-3 buildings in `industrial_zone_claims_the_factory`.
//!
//! Why:
//! - In `src/ai/advanced/plant_reads_the_grid.rs`, `grid_plant_claim` scores
//!   `coal_power_plant`, `oil_power_plant`, and `nuclear_power_plant` solely by
//!   `yields.total()` of regional `powered_*` yields switched on, ignoring
//!   `coal_power_plant`'s local `+100%` Industrial Zone adjacency Production
//!   (`+3..+12` Production/turn, doubled by Craftsmen/Five-Year Plan).
//! - In `src/ai/advanced/industrial_zone_claims_the_factory.rs`,
//!   `factory_claim_item` skips claiming a Coal Power Plant whenever nearby
//!   cities are already powered (`reach == 0`), even in a `+4..+8` Industrial
//!   Zone where a Coal Power Plant adds massive local, stackable Production.
//!
//! Uses only own cities, districts, buildings, and strategic resources.
//! Opt-in; off by default; `self.plays_planning_rules()` gated.

use super::*;
use crate::game::City;
use crate::rules::BuildingSpec;

/// Minimum local Industrial Zone adjacency Production (including policy
/// multipliers) for claiming a Coal Power Plant independently of unpowered
/// regional grid demand.
const HIGH_ADJACENCY_COAL_PLANT_FLOOR: f64 = 3.0;

/// Minimum Coal stockpile (without positive per-turn income) to claim a local
/// high-adjacency Coal Power Plant.
const HIGH_ADJACENCY_COAL_STOCK: f64 = 4.0;

impl AdvancedAi {
    /// Score a candidate power plant inside `plant_reads_the_grid::grid_plant_claim`.
    /// When the gene is off, returns `switched.total()` identically to baseline.
    /// When on, adds the plant's local district-adjacency Production
    /// (`building_adjacency_yields`, e.g., Coal Power Plant's +100% IZ adjacency)
    /// and extra Production weight.
    pub(super) fn grid_plant_choice_score(
        &self,
        g: &Game,
        city: &City,
        spec: &BuildingSpec,
        switched: Yields,
    ) -> f64 {
        let base = switched.total();
        if !self.coal_plants_price_zone_adjacency || !self.plays_planning_rules() {
            return base;
        }
        let local_adj = Self::building_adjacency_yields(g, city, spec);
        base + switched.production * 0.8 + local_adj.production * 1.8 + local_adj.science * 1.0
    }

    /// Claim a Coal Power Plant in a Factory city whose Industrial Zone
    /// adjacency gives at least `HIGH_ADJACENCY_COAL_PLANT_FLOOR` local
    /// Production/turn even when no unpowered regional city remains.
    /// Respects `diplomatic_lane_refuses_fossil_power`, Spaceport priority, and
    /// Coal availability. Returns `None` when the gene is off.
    pub(super) fn high_adjacency_coal_plant_claim(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
    ) -> Option<(Item, usize)> {
        if !self.coal_plants_price_zone_adjacency || !self.plays_planning_rules() {
            return None;
        }
        if self.diplomatic_lane_refuses_fossil_power("coal_power_plant") {
            return None;
        }
        let city = g.cities.get(&cid)?;
        if let Some(Item::District { district, .. }) = city.queue.first() {
            if g.district_family(*district) == crate::name!("spaceport") {
                return None;
            }
        }
        let fuelled = g.strategic_resource_rate(pid, "coal") > 0.0
            || g.strategic_stockpile(pid, crate::name!("coal")) >= HIGH_ADJACENCY_COAL_STOCK;
        if !fuelled {
            return None;
        }
        let item = BasicAi::civ_building(g, pid, cid, "coal_power_plant")?;
        let spec = match &item {
            Item::Building { building } => g.rules.buildings.get(building)?,
            _ => return None,
        };
        let adj_prod = Self::building_adjacency_yields(g, city, spec).production;
        if adj_prod + f64::EPSILON < HIGH_ADJACENCY_COAL_PLANT_FLOOR {
            return None;
        }
        let priority_reach = (adj_prod.round() as usize).clamp(1, 6);
        Some((item, priority_reach))
    }
}

#[cfg(test)]
#[path = "coal_plants_price_zone_adjacency/tests.rs"]
mod tests;
