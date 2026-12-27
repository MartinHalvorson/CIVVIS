//! `power-plants-preserve-war-oil`: align power-plant construction, reactor
//! conversions, and grid claims with Civ VI's strategic-resource and
//! Industrial Zone mechanics across all victory lanes.
//!
//! **Why (general Civ VI tournament mastery + live Game 3 `p1` Mali forensics).**
//! - Stock `stock_power_plant_value` (`src/ai/advanced.rs:19874`) scores Oil
//!   higher than Coal (`20.0` vs `18.0` stock weight; `-55` vs `-110` climate)
//!   and never accounts for two decisive Civ VI rules:
//!   1. **War-Oil Scarcity:** Modern ground, naval, and air warfare
//!      (`Artillery`, `Tank`, `Infantry`, `Battleship`, `Submarine`,
//!      `Aircraft Carrier`, `Biplane`, `Fighter`) burns Oil both on upgrade
//!      (10–20 Oil each) and every turn in maintenance. Burning scarce Oil in
//!      power plants when Coal, Uranium, or Hydroelectric power is available
//!      starves the military (observed live in Series 3 Game 3: `p1` stalled
//!      on `33 oil for 3 guns` while fighting a major war).
//!   2. **Coal Power Plant IZ Adjacency Retention:** A Coal Power Plant adds
//!      Production equal to the city's Industrial Zone adjacency (`+6..+16`
//!      Production/turn with Aqueduct/Dam/Craftsmen!). Converting a fueled
//!      high-adjacency Coal Power Plant to an Oil Power Plant (`+3` flat
//!      regional Production) destroys massive local Production while draining
//!      war Oil.
//! - Stock `plant_reads_the_grid::grid_plant_claim` (`plant_reads_the_grid.rs`)
//!   likewise ranks legal plants solely by powered-building `yields.total()`,
//!   ignoring Coal Power Plant's local IZ adjacency and Oil war scarcity.
//!
//! **The rule (100% Civ VI tournament-legal, all lanes).**
//! - Three zero-deletion additive hooks:
//!   1. `power_plant_fuel_project_adjustment` in `production_arms.rs`
//!      (`convert_reactor_to_*`): penalizes converting a fueled high-adjacency
//!      Coal Power Plant into an Oil Power Plant, penalizes `convert_reactor_to_oil`
//!      under war-Oil scarcity, and boosts `convert_reactor_to_coal` /
//!      `convert_reactor_to_uranium` when switching off scarce war Oil.
//!   2. `power_plant_fuel_building_adjustment` in `advanced.rs` (`Item::Building`):
//!      penalizes new `oil_power_plant` construction under war-Oil scarcity
//!      (especially when Coal or Uranium can power the city), rewards
//!      `coal_power_plant` when Coal is plentiful and Oil is war-scarce, and
//!      rewards `hydroelectric_dam` (`+6` clean renewable Power, 0 Oil/Coal/CO2)
//!      when power demand or fuel scarcity is active.
//!   3. `grid_plant_fuel_claim_bonus` in `plant_reads_the_grid.rs`
//!      (`grid_plant_claim`): adds Coal Power Plant's local IZ adjacency lift
//!      and subtracts war-Oil scarcity when selecting which fuel plant claims
//!      the city queue.
//! - Exact `0.0` no-op when the gene is off or planning rules are inactive.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;
use crate::game::City;
use crate::rules::BuildingSpec;

/// Fuel availability (rate + 20-turn stockpile share) for `resource`.
fn fuel_supply_budget(g: &Game, pid: usize, resource: &str) -> f64 {
    g.strategic_resource_rate(pid, resource).max(0.0)
        + g.strategic_stockpile(pid, Name::new(resource)) / 20.0
}

impl AdvancedAi {
    /// Local Production bonus that a Coal Power Plant yields from `city`'s
    /// Industrial Zone adjacency (already includes `craftsmen` / `five_year_plan`
    /// doubling via `g.district_yields`).
    fn city_iz_adjacency_production(g: &Game, city: &City) -> f64 {
        let Some(pos) = g.city_district_family_position(city, crate::name!("industrial_zone"))
        else {
            return 0.0;
        };
        if g.map.get(pos).is_some_and(|t| t.pillaged) {
            return 0.0;
        }
        let placed = g.map.tiles[&pos]
            .district
            .unwrap_or_else(|| crate::name!("industrial_zone"));
        let paid = g.district_yields(placed, pos);
        let base = g.rules.districts[placed].yields;
        (paid.production - base.production).max(0.0)
    }

    /// Normalized `[0.0, 1.0]` index of how urgently `pid`'s military needs Oil
    /// for active Oil units, pending upgrades (`Bombard -> Artillery`,
    /// `Cuirassier -> Tank`, `Line Infantry -> Infantry`, `Ironclad/Frigate ->
    /// Battleship/Submarine`), or an active modern major war.
    pub(super) fn war_oil_scarcity(&self, g: &Game, pid: usize) -> f64 {
        let oil = crate::name!("oil");
        let techs = &g.players[pid].techs;
        let modern_war_tech = techs.contains(&crate::name!("steel"))
            || techs.contains(&crate::name!("refining"))
            || techs.contains(&crate::name!("replaceable_parts"))
            || techs.contains(&crate::name!("combustion"))
            || techs.contains(&crate::name!("flight"));
        let at_major_war = g
            .players
            .iter()
            .any(|p| p.alive && p.is_major() && g.is_at_war(pid, p.id));

        let mut active_oil_burn = 0.0;
        let mut upgrade_oil_demand = 0.0;
        for u in g.units.values().filter(|u| u.owner == pid) {
            let spec = &g.rules.units[u.kind];
            if spec.requires_resource == Some(oil) {
                active_oil_burn += spec.resource_maintenance.max(1.0);
            } else if modern_war_tech
                && matches!(
                    u.kind.as_str(),
                    "bombard"
                        | "cuirassier"
                        | "line_infantry"
                        | "ironclad"
                        | "frigate"
                        | "privateer"
                )
            {
                upgrade_oil_demand += 0.9;
            }
        }
        if active_oil_burn <= 0.0 && upgrade_oil_demand <= 0.0 && !(at_major_war && modern_war_tech)
        {
            return 0.0;
        }

        let oil_rate = g.strategic_resource_rate(pid, "oil").max(0.0);
        let oil_stock = g.strategic_stockpile(pid, oil);
        let war_buffer = if at_major_war { 2.5 } else { 1.0 };
        let needed_rate = active_oil_burn * 1.25 + upgrade_oil_demand + war_buffer;
        let effective_supply = oil_rate + (oil_stock / 25.0);
        if effective_supply >= needed_rate + 2.0 {
            return 0.0;
        }
        let deficit = (needed_rate + 2.0 - effective_supply) / (needed_rate + 2.0).max(1.0);
        deficit.clamp(0.0, 1.0)
    }

    /// Additive adjustment to `convert_reactor_to_{coal,oil,uranium}` projects
    /// in `production_arms.rs`. Exact `0.0` when off.
    pub(super) fn power_plant_fuel_project_adjustment(
        &self,
        g: &Game,
        pid: usize,
        city: &City,
        target: &str,
        _strategy: GrandStrategy,
    ) -> f64 {
        if !self.power_plants_preserve_war_oil || !self.plays_planning_rules() {
            return 0.0;
        }
        let current = Self::current_power_plant(city);
        let oil_scarcity = self.war_oil_scarcity(g, pid);
        let coal_adj = Self::city_iz_adjacency_production(g, city);
        let coal_supply = fuel_supply_budget(g, pid, "coal");
        let uranium_supply = fuel_supply_budget(g, pid, "uranium");

        match target {
            "oil" => {
                let mut adj = -oil_scarcity * 750.0;
                // Do not destroy a fueled high-adjacency Coal Power Plant's local
                // Production (+IZ adjacency) just to replace it with +3 Oil Power!
                if current == Some("coal") && coal_supply >= 1.5 && coal_adj > 3.5 {
                    adj -= (coal_adj - 3.0) * 60.0;
                }
                adj
            }
            "coal" => {
                if self.diplomatic_lane_refuses_fossil_power("coal_power_plant")
                    || coal_supply < 1.5
                {
                    return 0.0;
                }
                let mut adj = 0.0;
                if current == Some("oil") {
                    adj += oil_scarcity * 420.0 + (coal_adj - 3.0).max(0.0) * 45.0;
                }
                adj
            }
            "uranium" => {
                if uranium_supply < 1.5 {
                    return 0.0;
                }
                let mut adj = 0.0;
                if current == Some("oil") {
                    adj += oil_scarcity * 300.0;
                } else if current == Some("coal") && coal_supply >= 1.5 && coal_adj > 5.0 {
                    // Preserve mega-adjacency Coal IZs (+6..+16 Prod) over +4 flat Nuclear
                    // unless Coal is running dry.
                    adj -= (coal_adj - 4.0) * 45.0;
                }
                adj
            }
            _ => 0.0,
        }
    }

    /// Additive adjustment to `coal_power_plant`, `oil_power_plant`, and
    /// `hydroelectric_dam` in `Item::Building` (`advanced.rs`). Exact `0.0` when off.
    pub(super) fn power_plant_fuel_building_adjustment(
        &self,
        g: &Game,
        pid: usize,
        city: &City,
        building: Name,
        _strategy: GrandStrategy,
    ) -> f64 {
        if !self.power_plants_preserve_war_oil || !self.plays_planning_rules() {
            return 0.0;
        }
        let oil_scarcity = self.war_oil_scarcity(g, pid);
        let coal_supply = fuel_supply_budget(g, pid, "coal");
        let uranium_supply = fuel_supply_budget(g, pid, "uranium");
        let coal_alt =
            coal_supply >= 1.5 && !self.diplomatic_lane_refuses_fossil_power("coal_power_plant");
        let nuclear_alt = uranium_supply >= 1.5
            && g.players[pid]
                .techs
                .contains(&crate::name!("nuclear_fission"));

        match building.as_str() {
            "oil_power_plant" => {
                if oil_scarcity <= 0.0 {
                    return 0.0;
                }
                let alt_mult = if coal_alt || nuclear_alt { 1.45 } else { 1.0 };
                -oil_scarcity * 650.0 * alt_mult
            }
            "coal_power_plant" => {
                if !coal_alt || oil_scarcity <= 0.0 {
                    return 0.0;
                }
                oil_scarcity * 200.0
            }
            "hydroelectric_dam" => {
                let short = (g.city_power_demand(city) - g.city_power_supply(city)).max(0.0);
                if short <= 0.0 && oil_scarcity <= 0.0 && coal_supply >= 3.0 {
                    return 0.0;
                }
                150.0 + short.min(6.0) * 35.0 + oil_scarcity * 220.0
            }
            _ => 0.0,
        }
    }

    /// Additive tie-break / ranking bonus inside `plant_reads_the_grid::grid_plant_claim`
    /// so Coal Power Plant's local IZ adjacency Production is credited and scarce
    /// war Oil is preserved when Coal or Nuclear can power the same grid.
    /// Exact `0.0` when off.
    pub(super) fn grid_plant_fuel_claim_bonus(
        &self,
        g: &Game,
        pid: usize,
        city: &City,
        spec: &BuildingSpec,
    ) -> f64 {
        if !self.power_plants_preserve_war_oil || !self.plays_planning_rules() {
            return 0.0;
        }
        let oil_scarcity = self.war_oil_scarcity(g, pid);
        if spec.effects.get("coal_per_power").copied().unwrap_or(0.0) > 0.0 {
            let coal_adj = Self::city_iz_adjacency_production(g, city);
            coal_adj * 1.15 + oil_scarcity * 8.0
        } else if spec.effects.get("oil_per_power").copied().unwrap_or(0.0) > 0.0 {
            -oil_scarcity * 28.0
        } else if spec
            .effects
            .get("uranium_per_power")
            .copied()
            .unwrap_or(0.0)
            > 0.0
        {
            oil_scarcity * 6.0
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn oil_war_power_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 42_969, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        g.turn = 175;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
        }
        let cap_pos = crate::hex::offset_to_axial(10, 8);
        let cap = g.found_city_for(0, cap_pos, None);
        g.found_city_for(1, crate::hex::offset_to_axial(20, 8), None);
        g.players[0].met.insert(1);
        g.players[1].met.insert(0);
        g.players[0].at_war.insert(1);
        g.players[1].at_war.insert(0);

        let ring1: Vec<Pos> = g.nbrs(cap_pos).into_iter().collect();
        let iz_pos = ring1[0];
        let aq_pos = ring1[1];
        let dam_pos = ring1[5];
        for &p in &[iz_pos, aq_pos, dam_pos] {
            if let Some(tile) = g.map.tiles.get_mut(&p) {
                tile.owner_city = Some(cap);
            }
            if !g.cities[&cap].owned_tiles.contains(&p) {
                g.cities.get_mut(&cap).unwrap().owned_tiles.push(p);
            }
        }
        // Place Aqueduct and Dam adjacent to IZ so IZ has high adjacency (+4..+5 base!).
        let adj_to_iz: Vec<Pos> = g
            .nbrs(iz_pos)
            .into_iter()
            .filter(|&p| p != cap_pos)
            .take(2)
            .collect();
        for &p in &adj_to_iz {
            if let Some(tile) = g.map.tiles.get_mut(&p) {
                tile.owner_city = Some(cap);
            }
            if !g.cities[&cap].owned_tiles.contains(&p) {
                g.cities.get_mut(&cap).unwrap().owned_tiles.push(p);
            }
        }
        g.map.tiles.get_mut(&iz_pos).unwrap().district = Some(crate::name!("industrial_zone"));
        g.map.tiles.get_mut(&adj_to_iz[0]).unwrap().district = Some(crate::name!("aqueduct"));
        g.map.tiles.get_mut(&adj_to_iz[1]).unwrap().district = Some(crate::name!("dam"));
        let city = g.cities.get_mut(&cap).unwrap();
        city.pop = 12;
        city.districts
            .insert(crate::name!("industrial_zone"), iz_pos);
        city.districts
            .insert(crate::name!("aqueduct"), adj_to_iz[0]);
        city.districts.insert(crate::name!("dam"), adj_to_iz[1]);
        city.buildings.push(crate::name!("workshop"));
        city.buildings.push(crate::name!("factory"));
        city.buildings.push(crate::name!("coal_power_plant"));

        g.players[0].techs.insert(crate::name!("industrialization"));
        g.players[0].techs.insert(crate::name!("electricity"));
        g.players[0].techs.insert(crate::name!("steel"));
        g.players[0].techs.insert(crate::name!("refining"));
        g.players[0].techs.insert(crate::name!("combustion"));
        g.players[0]
            .strategic_resources
            .insert(crate::name!("coal"), 40.0);
        g.players[0]
            .strategic_resources
            .insert(crate::name!("oil"), 6.0);

        // 3 active Artillery + 2 Bombards waiting for Oil upgrades!
        g.spawn_unit("artillery", 0, ring1[2]);
        g.spawn_unit("artillery", 0, ring1[3]);
        g.spawn_unit("bombard", 0, ring1[4]);
        g.board_written();
        (g, cap)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().power_plants_preserve_war_oil);
        assert!(!AdvancedAi::legacy().power_plants_preserve_war_oil);
        let mut ai = AdvancedAi::new();
        ai.enable_power_plants_preserve_war_oil();
        assert!(ai.power_plants_preserve_war_oil);
        ai.disable_power_plants_preserve_war_oil();
        assert!(!ai.power_plants_preserve_war_oil);
    }

    #[test]
    fn war_oil_scarcity_penalizes_oil_power_plant_and_coal_to_oil_conversion() {
        let (mut g, cap) = oil_war_power_fixture();
        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_power_plants_preserve_war_oil();

        let scarcity = on.war_oil_scarcity(&g, 0);
        assert!(
            scarcity >= 0.7,
            "active Artillery + Bombard war with 6 Oil should register strong war-Oil scarcity, got {scarcity:.2}"
        );

        let city = &g.cities[&cap];
        assert_eq!(
            off.power_plant_fuel_project_adjustment(&g, 0, city, "oil", GrandStrategy::Science),
            0.0,
            "off: zero reactor conversion adjustment"
        );
        let convert_oil =
            on.power_plant_fuel_project_adjustment(&g, 0, city, "oil", GrandStrategy::Science);
        assert!(
            convert_oil <= -500.0,
            "on: high-adj Coal IZ + war-Oil scarcity strongly penalizes convert_reactor_to_oil, got {convert_oil:.1}"
        );

        let oil_plant_bldg = on.power_plant_fuel_building_adjustment(
            &g,
            0,
            city,
            crate::name!("oil_power_plant"),
            GrandStrategy::Science,
        );
        let coal_plant_bldg = on.power_plant_fuel_building_adjustment(
            &g,
            0,
            city,
            crate::name!("coal_power_plant"),
            GrandStrategy::Science,
        );
        let hydro_bldg = on.power_plant_fuel_building_adjustment(
            &g,
            0,
            city,
            crate::name!("hydroelectric_dam"),
            GrandStrategy::Science,
        );
        assert!(
            oil_plant_bldg <= -600.0 && coal_plant_bldg > 0.0 && hydro_bldg >= 200.0,
            "on: penalizes Oil Power Plant ({oil_plant_bldg:.1}), prefers Coal ({coal_plant_bldg:.1}) and Hydroelectric Dam ({hydro_bldg:.1})"
        );

        // If the city holds an Oil Power Plant during war-Oil scarcity, converting to Coal is rewarded.
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .retain(|b| *b != "coal_power_plant");
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("oil_power_plant"));
        g.board_written();
        let convert_coal = on.power_plant_fuel_project_adjustment(
            &g,
            0,
            &g.cities[&cap],
            "coal",
            GrandStrategy::Science,
        );
        assert!(
            convert_coal >= 250.0,
            "on: rewards converting Oil Power Plant back to Coal when Oil is war-scarce, got {convert_coal:.1}"
        );
    }
}
