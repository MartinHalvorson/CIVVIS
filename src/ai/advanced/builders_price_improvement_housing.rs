//! `builders-price-improvement-housing`: price `ImprovementSpec::housing`
//! (+0.5 Housing on Farms, Pastures, Plantations, Camps, Fishing Boats; +1.0
//! on Stepwells, Mekewaps, Terrace Farms, Mounds, Monasteries; +2.0 on
//! Seasteads) when an owned city is at or approaching Civ VI's Housing growth
//! cliff (`headroom <= 3.0`), across all victory lanes and all populations.
//!
//! Why:
//! - In Civ VI (`src/game/housing/sources.rs`), improvement Housing counts on
//!   every unpillaged owned tile within 3 hexes — even when unworked.
//! - Currently `src/ai/advanced/builders.rs` never reads `spec.housing` at
//!   all; the only Housing term (`worked_production.rs::science_pop15_growth_premium_with_ctx`)
//!   is restricted to Science-lane cities at Pop 10..14 that already hold a
//!   University or Research Lab, leaving Pop 2..9 cities (t1..t100) and all
//!   non-Science lanes with `0.0` Housing value on improvements.
//! - Pricing `spec.housing` smoothly against the -50% (`headroom <= 1.0`) and
//!   -75% (`headroom <= 0.0`) Housing growth cliffs lets Builders honestly lift
//!   early-to-midgame Housing by +1..+2 per city without breaking Mine/Luxury
//!   priorities.
//!
//! Opt-in gene `builders-price-improvement-housing`, off by default
//! (`AdvancedAi::builders_price_improvement_housing`). Uses only public/owned
//! city state and standard Civ VI Housing rules.

use super::*;

impl AdvancedAi {
    /// Whether `builders-price-improvement-housing` is active for this
    /// controller.
    #[inline]
    pub(crate) fn builders_price_improvement_housing_active(&self) -> bool {
        self.builders_price_improvement_housing
    }

    /// Additive Housing-relief value for an improvement inside the `price`
    /// closure of `src/ai/advanced/builders.rs`. Applied identically to both
    /// standing and candidate improvements so an already-built Farm/Pasture
    /// never triggers churn. Returns `0.0` when the gene is off.
    pub(super) fn improvement_housing_relief_bonus(
        &self,
        g: &Game,
        _pid: usize,
        pos: Pos,
        own_city: Option<&crate::game::City>,
        spec: &crate::rules::ImprovementSpec,
        city_ctx: Option<&mut builders::BuilderCityCtx>,
    ) -> f64 {
        if !self.builders_price_improvement_housing
            || !self.plays_planning_rules()
            || spec.housing <= 0.0
        {
            return 0.0;
        }
        let Some(city) = own_city else {
            return 0.0;
        };
        if g.wdist_capped(city.pos, pos, crate::game::CITY_WORK_RANGE)
            > crate::game::CITY_WORK_RANGE
        {
            return 0.0;
        }
        let headroom = match city_ctx {
            Some(ctx) => ctx.housing_headroom(g, city),
            None => g.city_housing_headroom(city),
        };
        if headroom > 3.0 {
            return 0.0;
        }

        // Scale directly with Civ VI's Housing growth penalties:
        // headroom <= 0.0 -> -75%/-100% growth;
        // headroom <= 1.0 -> -50% growth;
        // headroom <= 2.0 -> next citizen hits -50% growth.
        let per_housing = if headroom <= 0.0 {
            42.0
        } else if headroom <= 1.0 {
            30.0
        } else if headroom <= 2.0 {
            18.0
        } else {
            7.0
        };

        // Extra urgency when one citizen unlocks a new specialty district slot
        // (Pop 3->4, 6->7, 9->10, 12->13).
        let near_district_slot = matches!(city.pop, 3 | 6 | 9 | 12) && headroom <= 2.0;
        let slot_mult = if near_district_slot { 1.25 } else { 1.0 };

        // Moderately discount if severely unhappy so Luxury repairs stay first.
        let amenity_mult = if g.city_amenity_surplus(city) < -2 {
            0.55
        } else {
            1.0
        };

        spec.housing * per_housing * slot_mult * amenity_mult
    }
}

#[cfg(test)]
mod tests;
