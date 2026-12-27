//! `cities-build-flood-barriers-before-sea-rise`: price `flood_barrier` from
//! real coastal-lowland tile, district, wonder, and improvement exposure and
//! climate urgency so coastal cities protect threatened infrastructure before
//! sea-level rise submerges tiles and multiplies Flood Barrier cost.
//!
//! Why:
//! - In `data/buildings.json`, `flood_barrier` carries `0` yields, `0`
//!   housing, `0` amenities, and `0` GPP, so `production_value`'s
//!   `Item::Building` arm scores it at `0.0`.
//! - Once coal/oil emissions start raising sea levels in Gathering Storm,
//!   unprotected coastal lowlands suffer permanent flooding/submersion of
//!   districts, wonders, and improved tiles, and Flood Barrier production cost
//!   scales sharply upward with each sea-level phase.
//!
//! Uses only own city tiles, global climate phase / public CO2 emissions, and
//! standard Civ VI rules. Opt-in
//! (`cities_build_flood_barriers_before_sea_rise = false`) and gated on
//! `self.plays_planning_rules()`.

use super::*;

const MAX_FLOOD_BARRIER_BONUS: f64 = 2_400.0;

impl AdvancedAi {
    /// Additive `Item::Building` score for `flood_barrier` based on the city's
    /// non-submerged coastal lowland exposure and climate urgency. Returns
    /// `0.0` when the gene is off, when `!self.plays_planning_rules()`, or for
    /// any other building.
    pub(super) fn flood_barrier_building_bonus(
        &self,
        g: &Game,
        city: &crate::game::City,
        building: Name,
    ) -> f64 {
        if !self.cities_build_flood_barriers_before_sea_rise
            || !self.plays_planning_rules()
            || building != "flood_barrier"
        {
            return 0.0;
        }
        let mut lowland_tiles = 0usize;
        let mut flooded_tiles = 0usize;
        let mut lowland_risk = 0.0_f64;
        let mut asset_value = 0.0_f64;

        for &pos in &city.owned_tiles {
            let Some(tile) = g.map.get(pos) else {
                continue;
            };
            if tile.submerged || (tile.coastal_lowland == 0 && !tile.flooded) {
                continue;
            }
            lowland_tiles += 1;
            if tile.flooded {
                flooded_tiles += 1;
                lowland_risk += 4.0;
            } else {
                lowland_risk += match tile.coastal_lowland {
                    1 => 3.0,
                    2 => 2.0,
                    _ => 1.0,
                };
            }
            if let Some(district) = tile
                .district
                .or_else(|| tile.district_foundation.as_ref().map(|f| f.district))
            {
                let family = g.district_family(district);
                asset_value += match family.as_str() {
                    "spaceport" => 420.0,
                    "campus" | "industrial_zone" | "theater_square" | "government_plaza"
                    | "diplomatic_quarter" => 210.0,
                    _ => 130.0,
                };
            }
            if tile.wonder.is_some() {
                asset_value += 260.0;
            }
            if tile.improvement.is_some() && !tile.pillaged {
                asset_value += 45.0;
            }
        }

        if lowland_tiles == 0 {
            return 0.0;
        }

        let climate_urgency = if flooded_tiles > 0 || g.climate_phase >= 2 {
            1.65
        } else if g.climate_phase == 1 {
            1.35
        } else if g.global_co2_emissions() > 0.0 || g.world_era >= 5 {
            1.0
        } else {
            0.55
        };

        ((lowland_risk * 32.0 + asset_value) * climate_urgency).min(MAX_FLOOD_BARRIER_BONUS)
    }
}

#[cfg(test)]
mod tests;
