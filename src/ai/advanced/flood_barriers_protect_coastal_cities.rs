//! `flood-barriers-protect-coastal-cities`: price `flood_barrier` in
//! `production_value_with_ctx` by the coastal lowland Districts, Wonders,
//! resources, and improvements it shields from coastal flooding and permanent
//! submersion.
//!
//! **Why (general Civ VI tournament mastery + codebase audit).**
//! - `data/buildings.json` defines `flood_barrier` (`tech: "computers"`,
//!   `effects: {"protect_coastal_lowlands": 1, "cost_per_coastal_lowland": 80}`)
//!   with zero base yields, zero Housing, and zero Amenities. As a result,
//!   `AdvancedAi::production_value_with_ctx` scores `flood_barrier` at **0.0**.
//! - Meanwhile in Civ VI (`src/game/disasters.rs:844-1060`), rising sea levels
//!   (`climate_phase` 1–7) flood and then permanently submerge unprotected
//!   `coastal_lowland` tiles, deleting standing Campuses, Industrial Zones,
//!   Theater Squares, Spaceports, Wonders, and strategic/luxury resources.
//! - Worse, `flood_barrier` Production cost scales with `(1 + climate_phase / 2)`
//!   (`src/game/actions.rs:6767`), so delaying until sea levels rise doubles or
//!   triples its build cost.
//!
//! **What the gene does (100% general Civ VI coastal defense valuation).**
//! - Scores any building carrying `protect_coastal_lowlands` (`flood_barrier`)
//!   by summing the strategic value of unprotected, non-submerged coastal
//!   lowland tiles in `city.owned_tiles` (Spaceports, specialty Districts,
//!   Wonders, Strategic/Luxury resources, improvements, and base tiles),
//!   weighted by tile elevation risk (`coastal_lowland` 1m/2m/3m and active
//!   `flooded` status) and global climate urgency (`climate_phase` and
//!   `global_co2_emissions()`).
//! - Discounts cities currently shielded by Liang's `reinforced_materials`
//!   (`disaster_immunity`) and stands down during `GrandStrategy::Recovery`.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::{AdvancedAi, GrandStrategy};
use crate::game::Game;
use crate::rules::BuildingSpec;

/// Ceiling on the Flood Barrier protection score so coastal protection beats
/// late-game filler buildings without displacing Space Race launches or
/// emergency wartime defenders.
const FLOOD_BARRIER_MAX_BONUS: f64 = 3_200.0;

impl AdvancedAi {
    /// Additional production score for `flood_barrier` (`protect_coastal_lowlands`)
    /// based on the coastal lowland assets at risk in `cid`.
    /// Exact `0.0` when `flood-barriers-protect-coastal-cities` is off.
    pub(super) fn flood_barrier_protection_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        spec: &BuildingSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.flood_barriers_protect_coastal_cities
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || strategy == GrandStrategy::Recovery
        {
            return 0.0;
        }
        if spec
            .effects
            .get("protect_coastal_lowlands")
            .copied()
            .unwrap_or(0.0)
            <= 0.0
        {
            return 0.0;
        }
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        let mut exposed_value: f64 = 0.0;
        let mut exposed_tiles = 0usize;
        for &pos in &city.owned_tiles {
            let Some(tile) = g.map.get(pos) else {
                continue;
            };
            if tile.coastal_lowland == 0 || tile.submerged {
                continue;
            }
            exposed_tiles += 1;
            let mut tile_value = 45.0;
            if let Some(district) = tile.district {
                let family = g.district_family(district);
                if family == crate::name!("spaceport") {
                    tile_value += 850.0;
                } else if family != crate::name!("city_center") {
                    tile_value += 420.0;
                }
            } else if tile.district_foundation.is_some() {
                tile_value += 360.0;
            }
            if tile.wonder.is_some() || tile.wonder_foundation.is_some() {
                tile_value += 520.0;
            }
            if let Some(resource) = tile.resource {
                if let Some(res_spec) = g.rules.resources.get(resource) {
                    if matches!(res_spec.class.as_str(), "strategic" | "luxury") {
                        tile_value += 180.0;
                    }
                }
            }
            if tile.improvement.is_some() && !tile.pillaged {
                tile_value += 95.0;
            }
            let band_weight = if tile.flooded {
                1.65
            } else {
                match tile.coastal_lowland {
                    1 => 1.35,
                    2 => 1.00,
                    _ => 0.70,
                }
            };
            exposed_value += tile_value * band_weight;
        }
        if exposed_tiles == 0 || exposed_value <= 0.0 {
            return 0.0;
        }
        let climate_urgency = if g.climate_phase >= 4 {
            1.60
        } else if g.climate_phase >= 2 {
            1.35
        } else if g.climate_phase >= 1 {
            1.15
        } else if g.global_co2_emissions() > 250.0 {
            0.90
        } else {
            0.35
        };
        let liang_discount = if g.governor_effect(pid, cid, crate::name!("disaster_immunity")) > 0.0
        {
            0.35
        } else {
            1.0
        };
        (exposed_value * climate_urgency * liang_discount).min(FLOOD_BARRIER_MAX_BONUS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::VictoryTarget;
    use crate::game::Item;

    fn coastal_lowland_board() -> (Game, u32) {
        let mut g = Game::new_full(2, 32, 20, 95_401, 250, 0, false);
        g.units.clear();
        g.turn = 175;
        let center = crate::hex::offset_to_axial(10, 10);
        let cap = g.found_city_for(0, center, None);
        g.found_city_for(1, crate::hex::offset_to_axial(24, 10), None);
        g.cities.get_mut(&cap).unwrap().pop = 4;
        g.players[0].techs.insert(crate::name!("computers"));
        g.climate_phase = 2;
        let ring: Vec<crate::Pos> = g.nbrs(center).into_iter().collect();
        let campus_tile = ring[0];
        let tile = g.map.tiles.get_mut(&campus_tile).unwrap();
        tile.owner_city = Some(cap);
        tile.coastal_lowland = 1;
        tile.district = Some(crate::name!("campus"));
        if !g.cities[&cap].owned_tiles.contains(&campus_tile) {
            g.cities
                .get_mut(&cap)
                .unwrap()
                .owned_tiles
                .push(campus_tile);
        }
        g.board_written();
        (g, cap)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().flood_barriers_protect_coastal_cities);
        assert!(!AdvancedAi::legacy().flood_barriers_protect_coastal_cities);
        let mut ai = AdvancedAi::new();
        ai.enable_flood_barriers_protect_coastal_cities();
        assert!(ai.flood_barriers_protect_coastal_cities);
        ai.disable_flood_barriers_protect_coastal_cities();
        assert!(!ai.flood_barriers_protect_coastal_cities);
    }

    #[test]
    fn flood_barrier_prices_threatened_coastal_campus() {
        let (g, cap) = coastal_lowland_board();
        let barrier = crate::name!("flood_barrier");
        let item = Item::Building { building: barrier };
        let plan = super::super::StrategicPlan {
            strategy: GrandStrategy::Science,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_flood_barriers_protect_coastal_cities();
        let counts = off.counts(&g, 0);

        let raw_bonus = on.flood_barrier_protection_bonus(
            &g,
            0,
            cap,
            &g.rules.buildings[barrier],
            GrandStrategy::Science,
        );
        assert!(
            raw_bonus > 300.0,
            "Flood Barrier raw protection score should price coastal Campus at risk, got {raw_bonus:.1}"
        );
        let off_val = off.production_value(&g, 0, cap, &item, &plan, &counts);
        let on_val = on.production_value(&g, 0, cap, &item, &plan, &counts);
        assert!(
            on_val > off_val + 2.5,
            "Flood Barrier should earn substantial protection score when coastal Campus is at risk: off={off_val:.1}, on={on_val:.1}"
        );
    }

    #[test]
    fn flood_barrier_scores_zero_without_unprotected_lowlands() {
        let (mut g, cap) = coastal_lowland_board();
        for pos in g.cities[&cap].owned_tiles.clone() {
            if let Some(tile) = g.map.tiles.get_mut(&pos) {
                tile.coastal_lowland = 0;
            }
        }
        g.board_written();
        let barrier = crate::name!("flood_barrier");
        let spec = g.rules.buildings.get(barrier).unwrap();
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_flood_barriers_protect_coastal_cities();
        assert_eq!(
            on.flood_barrier_protection_bonus(&g, 0, cap, spec, GrandStrategy::Science),
            0.0
        );
    }
}
