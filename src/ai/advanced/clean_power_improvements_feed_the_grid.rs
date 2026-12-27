//! `clean-power-improvements-feed-the-grid`: price renewable clean-power
//! improvements (`geothermal_plant`, `solar_farm`, `wind_farm`,
//! `offshore_wind_farm`) by their unmet city power supply, clean fossil-fuel
//! displacement, and Biosphère Tourism — including on unworked ring 4-5 tiles.
//!
//! **Why.** In Civ VI Gathering Storm (`src/game/power.rs:213-245`), every
//! unpillaged tile improvement with `effects["power"] > 0` supplies clean
//! Power to its owning city even when no citizen works the tile (rings 1-5),
//! burns zero strategic fuel, emits zero CO2 (avoiding Diplomatic Favor
//! penalties), and under Biosphère yields `+200%` Power plus Tourism equal
//! to Power (`src/game/tourism.rs`). `builders.rs::improvement_value_with_parts`
//! previously priced none of those effects.
//!
//! **What the gene does.** When enabled on a planning controller, computes
//! each renewable improvement's effective Power (including governor
//! `renewable_power_bonus` and Biosphère `renewable_power_pct`), measures
//! counterfactual unmet demand (subtracting this tile's own contribution
//! when already standing to prevent teardown/rebuild oscillation), and adds
//! value for unmet city Power, fossil-fuel displacement, and Biosphère
//! Tourism.
//!
//! Strictly off by default; `AdvancedAi::legacy()` and frozen rival chairs
//! remain bit-identical.

use super::*;

/// Value per unit of unmet Power supplied in an ordinary city.
const CLEAN_POWER_BASE_VALUE: f64 = 14.0;

/// Value per unit of unmet Power in a Spaceport or high-demand Tier-3 city.
const CLEAN_POWER_HIGH_VALUE: f64 = 20.0;

/// Value per unit of Power displacing fossil-fuel burn / CO2 emissions.
const CLEAN_POWER_FOSSIL_DISPLACEMENT: f64 = 3.5;

impl AdvancedAi {
    /// Value of clean Power supply, CO2-free fuel displacement, and Biosphère
    /// Tourism provided by a renewable tile improvement. Exact `0.0` while off.
    pub(super) fn renewable_power_improvement_bonus(
        &self,
        g: &Game,
        pid: usize,
        tile: &crate::world::Tile,
        improvement: &str,
        spec: &crate::rules::ImprovementSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.clean_power_improvements_feed_the_grid || !self.plays_planning_rules() {
            return 0.0;
        }
        let base_power = spec.effects.get("power").copied().unwrap_or(0.0);
        if base_power <= 0.0 {
            return 0.0;
        }
        let Some(cid) = tile.owner_city else {
            return 0.0;
        };
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        if city.owner != pid {
            return 0.0;
        }

        let mut raw_power = base_power;
        if matches!(
            improvement,
            "wind_farm" | "solar_farm" | "offshore_wind_farm" | "geothermal_plant"
        ) {
            raw_power += g.governor_effect(pid, cid, crate::name!("renewable_power_bonus"));
        }

        let mut renewable_power_pct = 0.0_f64;
        let mut renewable_power_tourism = 0.0_f64;
        for own_city in g.cities.values().filter(|c| c.owner == pid) {
            for wonder in own_city.wonders.keys() {
                if let Some(wspec) = g.rules.wonders.get(wonder) {
                    renewable_power_pct += wspec
                        .effects
                        .get("renewable_power_pct")
                        .copied()
                        .unwrap_or(0.0);
                    renewable_power_tourism += wspec
                        .effects
                        .get("renewable_power_tourism")
                        .copied()
                        .unwrap_or(0.0);
                }
            }
        }

        let eff_power = raw_power * (1.0 + renewable_power_pct / 100.0);
        let demand = g.city_power_demand(city);
        let cur_supply = g.city_power_supply(city);
        let standing_here = !tile.pillaged && tile.improvement.as_deref() == Some(improvement);
        let supply_without = if standing_here {
            (cur_supply - eff_power).max(0.0)
        } else {
            cur_supply
        };
        let unmet = (demand - supply_without).max(0.0);
        let covered = eff_power.min(unmet);

        let high_value_city =
            g.city_has_district_family(city, crate::name!("spaceport")) || demand >= 3.0;
        let per_power = if high_value_city {
            CLEAN_POWER_HIGH_VALUE
        } else {
            CLEAN_POWER_BASE_VALUE
        };

        let mut bonus = covered * per_power;
        if demand > covered && eff_power > covered {
            let displaced = (demand - covered).min(eff_power - covered);
            bonus += displaced * CLEAN_POWER_FOSSIL_DISPLACEMENT;
        }
        if renewable_power_tourism > 0.0 {
            let tourism_rate = if strategy == GrandStrategy::Culture {
                35.0
            } else {
                10.0
            };
            bonus += eff_power * tourism_rate;
        }
        bonus
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn powered_city_fixture() -> (Game, u32, Pos) {
        let mut g = Game::new_with(crate::game::GameOptions::new(2, 24, 16, 211_001, 200, 0));
        let settler = g
            .player_unit_ids(0)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(0, &Action::FoundCity { unit: settler }).unwrap();
        let cap = g.player_city_ids(0)[0];
        crate::game::install_test_district(&mut g, cap, "campus");
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("research_lab"));
        let pos = g.cities[&cap].pos;
        g.board_written();
        (g, cap, pos)
    }

    #[test]
    fn clean_power_improvements_is_opt_in_and_off_in_legacy_and_frozen() {
        assert!(!AdvancedAi::new().clean_power_improvements_feed_the_grid);
        assert!(!AdvancedAi::legacy().clean_power_improvements_feed_the_grid);

        let (g, _cap, pos) = powered_city_fixture();
        let spec = &g.rules.improvements["solar_farm"];
        let mut frozen = AdvancedAi::targeting(VictoryTarget::Science);
        frozen.enable_clean_power_improvements_feed_the_grid();
        frozen.set_rival_rules_frozen();
        assert_eq!(
            frozen.renewable_power_improvement_bonus(
                &g,
                0,
                &g.map.tiles[&pos],
                "solar_farm",
                spec,
                GrandStrategy::Science
            ),
            0.0
        );
    }

    #[test]
    fn prices_unmet_power_and_biosphere_tourism() {
        let (mut g, cap, pos) = powered_city_fixture();
        let spec = g.rules.improvements["solar_farm"].clone();

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_clean_power_improvements_feed_the_grid();

        assert_eq!(
            off.renewable_power_improvement_bonus(
                &g,
                0,
                &g.map.tiles[&pos],
                "solar_farm",
                &spec,
                GrandStrategy::Science
            ),
            0.0
        );
        let base_bonus = on.renewable_power_improvement_bonus(
            &g,
            0,
            &g.map.tiles[&pos],
            "solar_farm",
            &spec,
            GrandStrategy::Science,
        );
        assert!(
            base_bonus >= 35.0,
            "Solar Farm powering an unpowered Research Lab should score strongly, got {base_bonus}"
        );

        // Adding Biosphère triples renewable Power and adds Tourism = Power.
        g.cities
            .get_mut(&cap)
            .unwrap()
            .wonders
            .insert(crate::name!("biosphere"), pos);
        g.board_written();
        let bio_bonus = on.renewable_power_improvement_bonus(
            &g,
            0,
            &g.map.tiles[&pos],
            "solar_farm",
            &spec,
            GrandStrategy::Culture,
        );
        assert!(
            bio_bonus >= 200.0,
            "Biosphère Solar Farm on Culture should score >200, got {bio_bonus}"
        );
    }
}
