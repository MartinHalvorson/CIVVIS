//! `all-lanes-power-the-grid`: extend multi-city grid Power Plant valuation,
//! powered-building yield pricing (`Research Lab` +5 Science, `Factory` +3
//! Production, `Broadcast Center` +4 Culture, `Stock Exchange` +7 Gold,
//! `Stadium` +2 Amenities), and fuelled Coal/Oil/Nuclear Power Plant queue
//! claims from Science-only (`plant-reads-the-grid` + `power-the-laboratory-2`)
//! to EVERY victory lane.
//!
//! **Why (Series 3 Games 1 & 2 live evidence + `genome.json`).**
//! - Across all 6 CIVVIS seats in Series 3 Games 1 and 2 (t159-162), CIVVIS
//!   held 17+ standing Factories yet **zero** completed Coal Power Plants.
//! - In the live genome, `plant-reads-the-grid` and `power-the-laboratory-2`
//!   are enabled exclusively on the Science lane (`lane_forced["science"]`).
//!   Culture, Domination, Diplomacy, Religion, and Adaptive seats run with
//!   both OFF, so `power_switched_on` returns 0 whenever a city needs > 4
//!   Power (Factory 2 + Lab/Broadcast/Stock Exchange 3 = 5), and powered
//!   buildings never receive credit for their powered yields.
//! - Moreover, a Coal Power Plant adds `+Production equal to Industrial Zone
//!   adjacency` (doubled by Craftsmen / Five-Year Plan -> +6 to +16
//!   Production/turn locally!) on top of powering every Factory, Research Lab,
//!   Broadcast Center, Stock Exchange, and Stadium within 6 tiles.
//!
//! **What the gene does.**
//! 1. Activates `plant_grid_yields` (multi-city regional power credit based on
//!    real Coal/Oil/Uranium fuel availability) and `powered_yields_if_powered`
//!    across all victory lanes.
//! 2. Activates `grid_plant_claim` across all victory lanes (respecting
//!    `diplomatic_lane_refuses_fossil_power` so Diplomatic seats still refuse
//!    Coal/Oil plants and keep clean Favor income!), credits Coal Power
//!    Plant's own local Industrial Zone adjacency Production when choosing
//!    between fuelled plants, and lets a standing Factory city with Coal fuel
//!    and >= +3 Industrial Zone adjacency claim its Coal Power Plant even when
//!    only its own city is in range.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Minimum local Industrial Zone adjacency Production (including policy
/// multipliers) for a Coal Power Plant to justify claiming a Factory city's
/// queue even when only 1 city is powered.
pub(super) const COAL_PLANT_LOCAL_ADJ_FLOOR: f64 = 3.0;

impl AdvancedAi {
    /// Whether multi-city grid Power Plant pricing and claiming is active
    /// (`plant-reads-the-grid` OR `all-lanes-power-the-grid`).
    pub(super) fn grid_power_active(&self) -> bool {
        self.plant_reads_the_grid || self.all_lanes_power_the_grid
    }

    /// Whether powered buildings (`Research Lab`, `Broadcast Center`,
    /// `Factory`, `Stock Exchange`) price their powered yields when city power
    /// covers them (`power-the-laboratory-2` OR `all-lanes-power-the-grid`).
    pub(super) fn powered_building_pricing_active(&self) -> bool {
        self.power_the_laboratory_2 || self.all_lanes_power_the_grid
    }

    /// Local Production bonus a power plant adds from its own Industrial Zone
    /// adjacency (`coal_power_plant` -> `production_equal_industrial_adjacency`).
    pub(super) fn plant_local_adjacency_production(
        g: &Game,
        city: &crate::game::City,
        spec: &crate::rules::BuildingSpec,
    ) -> f64 {
        Self::building_adjacency_yields(g, city, spec).production
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn industrial_city_with_fuel(fuel: &str, amount: f64) -> (Game, u32, StrategicPlan) {
        let mut g = Game::new_full(2, 40, 24, 83_401, 250, 0, false);
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let c0 = g.found_city_for(0, crate::hex::offset_to_axial(10, 10), None);
        let _c1 = g.found_city_for(0, crate::hex::offset_to_axial(14, 10), None);
        let _c2 = g.found_city_for(0, crate::hex::offset_to_axial(10, 14), None);
        g.found_city_for(1, crate::hex::offset_to_axial(32, 16), None);
        g.cities.get_mut(&c0).unwrap().pop = 12;
        for tech in [
            "mining",
            "apprenticeship",
            "industrialization",
            "electricity",
            "refining",
            "radio",
        ] {
            g.players[0].techs.insert(Name::new(tech));
        }
        let iz = crate::game::install_test_district(&mut g, c0, "industrial_zone");
        for n in crate::hex::neighbors(iz) {
            if g.city_at(n).is_none() {
                if let Some(tile) = g.map.tiles.get_mut(&n) {
                    if tile.district.is_none() {
                        tile.hills = true;
                        tile.improvement = Some(crate::name!("mine"));
                    }
                }
            }
        }
        crate::game::install_test_district(&mut g, c0, "theater_square");
        g.cities.get_mut(&c0).unwrap().buildings.extend([
            crate::name!("workshop"),
            crate::name!("factory"),
            crate::name!("amphitheater"),
            crate::name!("art_museum"),
            crate::name!("broadcast_center"),
        ]);
        g.players[0]
            .strategic_resources
            .insert(Name::new(fuel), amount);
        g.board_written();
        let plan = StrategicPlan {
            strategy: GrandStrategy::Culture,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 6,
            assessed_turn: g.turn,
        };
        (g, c0, plan)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().all_lanes_power_the_grid);
        assert!(!AdvancedAi::legacy().all_lanes_power_the_grid);
        let mut ai = AdvancedAi::new();
        ai.enable_all_lanes_power_the_grid();
        assert!(ai.all_lanes_power_the_grid);
        ai.disable_all_lanes_power_the_grid();
        assert!(!ai.all_lanes_power_the_grid);
    }

    /// On a Culture seat with Oil fuel (and Science-only `plant-reads-the-grid`
    /// OFF, matching live baseline), OFF cannot claim Oil Power Plant via the
    /// grid while ON claims it to power Factory + Broadcast Center!
    #[test]
    fn culture_seat_claims_fuelled_oil_plant_for_factory_and_broadcast_center() {
        let (g, c0, plan) = industrial_city_with_fuel("oil", 40.0);

        let mut off = AdvancedAi::targeting(VictoryTarget::Culture);
        off.enable_industrial_zone_claims_the_factory();
        assert!(
            off.grid_plant_claim(&g, 0, c0).is_none(),
            "off: Science-only plant-reads-the-grid is off on Culture"
        );
        assert!(
            off.factory_claim_item(&g, 0, c0, &plan).is_none(),
            "off: Coal-only fallback skips when only Oil is available"
        );

        let mut on = AdvancedAi::targeting(VictoryTarget::Culture);
        on.enable_industrial_zone_claims_the_factory();
        on.enable_all_lanes_power_the_grid();
        let claimed = on.factory_claim_item(&g, 0, c0, &plan);
        assert!(
            matches!(
                claimed,
                Some((Item::Building { building }, reach, _))
                    if building == crate::name!("oil_power_plant") && reach >= 1
            ),
            "on: Culture seat claims Oil Power Plant to power Factory + Broadcast Center: {claimed:?}"
        );
    }

    /// Diplomatic seats continue refusing Coal and Oil fossil power plants even
    /// with `all-lanes-power-the-grid` enabled.
    #[test]
    fn diplomatic_lane_still_refuses_fossil_power_plants() {
        let (g, c0, mut plan) = industrial_city_with_fuel("coal", 40.0);
        plan.strategy = GrandStrategy::Diplomacy;
        let mut dip = AdvancedAi::targeting(VictoryTarget::Diplomacy);
        dip.enable_industrial_zone_claims_the_factory();
        dip.enable_all_lanes_power_the_grid();
        assert!(
            dip.grid_plant_claim(&g, 0, c0).is_none(),
            "Diplomacy keeps fossil-power refusal on Coal/Oil plants"
        );
        assert!(
            dip.factory_claim_item(&g, 0, c0, &plan).is_none(),
            "Diplomacy factory claim also refuses Coal/Oil plants"
        );
    }
}
