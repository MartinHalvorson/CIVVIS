//! `special-building-effects-price-board-yields`: price dynamic tile,
//! population, coastal, and Tourism building effects in `production_value`
//! that the static printed-yield scorer previously valued at zero.
//!
//! `Item::Building` scoring in `production_value` previously read only
//! `spec.yields`, `powered_*`, Great Work slots, and flat `effects["tourism"]`
//! (at 80.0), assigning `0.0` to engine-implemented dynamic effects across
//! key mid- and late-game buildings:
//! - **Zoo** (`rainforest_marsh_science`): +1 Science per Rainforest/Marsh
//!   tile in the city.
//! - **Aquarium** (`reef_science`, `coast_resource_science`): +1 Science per
//!   Reef and coastal resource tile.
//! - **Navigation School** (`coastal_or_lake_tile_science`): +0.5 Science per
//!   coast/lake tile.
//! - **Marae** (`passable_feature_culture`, `passable_feature_faith`,
//!   `feature_tourism_after_flight`): Culture/Faith/Tourism per passable
//!   feature tile.
//! - **Prasat** (`culture_per_population`, `population_10_tourism_after_flight`,
//!   `population_20_tourism_after_flight`): Population-scaled Culture and
//!   post-Flight Tourism.
//! - **Film Studio** (`modern_civ_tourism_pct`): +100% Tourism against Modern+
//!   rivals.
//! - **Stadium** (`population_10_tourism`, `population_20_tourism`),
//!   **Aquatics Center** (`coastal_wonder_tourism`), **Thermal Bath**
//!   (`geothermal_fissure_tourism`), **Tsikhe** (`tourism_after_conservation`),
//!   and enhanced Culture-lane valuation for **Shopping Mall** / **Ferris
//!   Wheel** direct Tourism.
//!
//! Off by default (`Kind::OptIn`); `AdvancedAi::legacy()` and frozen rival
//! chairs are unchanged.

use super::{AdvancedAi, GrandStrategy};
use crate::game::Game;
use crate::rules::{BuildingSpec, Yields};

const BUILDING_YIELD_MULT: f64 = 42.0;

impl AdvancedAi {
    /// Dynamic board-grounded value for special building effects ignored by
    /// the stock `Item::Building` scorer. Returns `0.0` when the gene is off.
    pub(super) fn special_building_board_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        spec: &BuildingSpec,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.special_building_effects_price_board_yields
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || spec.effects.is_empty()
        {
            return 0.0;
        }
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        let eff = |key: &str| spec.effects.get(key).copied().unwrap_or(0.0);

        let mut extra_yields = Yields::default();
        let mut extra_tourism = 0.0;

        let rm_sci = eff("rainforest_marsh_science");
        let reef_sci = eff("reef_science");
        let coast_res_sci = eff("coast_resource_science");
        let coast_tile_sci = eff("coastal_or_lake_tile_science");
        let pf_cul = eff("passable_feature_culture");
        let pf_faith = eff("passable_feature_faith");
        let pf_tour = eff("feature_tourism_after_flight");
        let geo_tour = eff("geothermal_fissure_tourism");

        let need_tiles = rm_sci > 0.0
            || reef_sci > 0.0
            || coast_res_sci > 0.0
            || coast_tile_sci > 0.0
            || pf_cul > 0.0
            || pf_faith > 0.0
            || pf_tour > 0.0
            || geo_tour > 0.0;
        let has_flight = g.players[pid].techs.contains(&crate::name!("flight"));
        let has_conservation = g.players[pid]
            .civics
            .contains(&crate::name!("conservation"));

        if need_tiles {
            for pos in &city.owned_tiles {
                let tile = &g.map.tiles[pos];
                let water = g.rules.is_water(tile);
                if coast_tile_sci > 0.0 && water {
                    extra_yields.science += coast_tile_sci;
                }
                if coast_res_sci > 0.0 && water && tile.resource.is_some() {
                    extra_yields.science += coast_res_sci;
                }
                if let Some(feature) = tile.feature {
                    let f = feature.as_str();
                    if rm_sci > 0.0 && matches!(f, "jungle" | "marsh") {
                        extra_yields.science += rm_sci;
                    }
                    if reef_sci > 0.0 && f == "reef" {
                        extra_yields.science += reef_sci;
                    }
                    if geo_tour > 0.0 && f == "geothermal_fissure" {
                        extra_tourism += geo_tour;
                    }
                    if (pf_cul > 0.0 || pf_faith > 0.0 || pf_tour > 0.0)
                        && matches!(
                            f,
                            "forest"
                                | "jungle"
                                | "marsh"
                                | "floodplains"
                                | "oasis"
                                | "geothermal_fissure"
                                | "volcanic_soil"
                                | "reef"
                        )
                    {
                        extra_yields.culture += pf_cul;
                        extra_yields.faith += pf_faith;
                        if has_flight {
                            extra_tourism += pf_tour;
                        }
                    }
                }
            }
        }

        let cul_per_pop = eff("culture_per_population");
        if cul_per_pop > 0.0 {
            extra_yields.culture += cul_per_pop * city.pop.max(0) as f64;
        }
        if city.pop >= 20 {
            extra_tourism += eff("population_20_tourism");
            if has_flight {
                extra_tourism += eff("population_20_tourism_after_flight");
            }
        } else if city.pop >= 10 {
            extra_tourism += eff("population_10_tourism");
            if has_flight {
                extra_tourism += eff("population_10_tourism_after_flight");
            }
        }

        let coastal_wonder_tour = eff("coastal_wonder_tourism");
        if coastal_wonder_tour > 0.0 && !city.wonders.is_empty() {
            let coastal_wonders = city
                .wonders
                .values()
                .filter(|wpos| {
                    g.rules.is_water(&g.map.tiles[wpos])
                        || g.nbrs(**wpos)
                            .into_iter()
                            .any(|n| g.rules.is_water(&g.map.tiles[&n]))
                })
                .count();
            extra_tourism += coastal_wonder_tour * coastal_wonders as f64;
        }

        if has_conservation {
            extra_tourism += eff("tourism_after_conservation");
        }

        let mut bonus = self.yield_value(extra_yields, strategy) * BUILDING_YIELD_MULT;
        let tourism_weight = if strategy == GrandStrategy::Culture {
            150.0
        } else if g.victory_conditions.culture {
            40.0
        } else {
            0.0
        };
        bonus += extra_tourism * tourism_weight;

        // Direct `tourism` already receives +80.0 in the stock scorer; lift it
        // further on Culture seats so Shopping Malls (+4) and Ferris Wheels (+2)
        // compete with Great Work buildings.
        if strategy == GrandStrategy::Culture {
            let direct_tourism = eff("tourism");
            if direct_tourism > 0.0 {
                bonus += direct_tourism * 90.0;
            }
        }

        // Film Studio doubles city tourism against Modern+ civilizations.
        if eff("modern_civ_tourism_pct") > 0.0 && g.victory_conditions.culture {
            bonus += if strategy == GrandStrategy::Culture {
                420.0
            } else {
                100.0
            };
        }

        bonus
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::super::VictoryTarget;
    use super::*;
    use crate::game::Game;

    fn board_with_city() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 2941, 200, 0, false);
        let s0 = g
            .player_unit_ids(0)
            .into_iter()
            .find(|u| g.units[u].kind == "settler")
            .unwrap();
        let center = g.units[&s0].pos;
        let cid = g.found_city_for(0, center, None);
        let nbrs: Vec<_> = g.nbrs(center).into_iter().collect();
        for pos in nbrs.iter().copied().take(3) {
            g.map.tiles.get_mut(&pos).unwrap().feature = Some(crate::name!("jungle"));
            let city = g.cities.get_mut(&cid).unwrap();
            if !city.owned_tiles.contains(&pos) {
                city.owned_tiles.push(pos);
            }
        }
        g.cities.get_mut(&cid).unwrap().pop = 20;
        g.board_written();
        (g, cid)
    }

    #[test]
    fn special_building_effects_is_off_in_stock_legacy_and_frozen() {
        opt_in_off_in_both_controllers("special-building-effects-price-board-yields", |ai| {
            ai.special_building_effects_price_board_yields
        });
        let mut frozen = AdvancedAi::new();
        frozen.set_rival_rules_frozen();
        assert!(!frozen.special_building_effects_price_board_yields);
    }

    #[test]
    fn prices_zoo_rainforest_science_and_culture_tourism_buildings() {
        let (g, cid) = board_with_city();
        let zoo = &g.rules.buildings["zoo"];
        let stadium = &g.rules.buildings["stadium"];
        let mall = &g.rules.buildings["shopping_mall"];
        let studio = &g.rules.buildings["film_studio"];

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        assert_eq!(
            off.special_building_board_bonus(&g, 0, cid, zoo, GrandStrategy::Science),
            0.0
        );

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_special_building_effects_price_board_yields();
        assert!(
            on.special_building_board_bonus(&g, 0, cid, zoo, GrandStrategy::Science) > 100.0,
            "Zoo should value rainforest tiles for Science"
        );
        assert!(
            on.special_building_board_bonus(&g, 0, cid, stadium, GrandStrategy::Culture) >= 750.0,
            "Pop-20 Stadium should price +5 Tourism on Culture"
        );
        assert!(
            on.special_building_board_bonus(&g, 0, cid, mall, GrandStrategy::Culture) >= 360.0,
            "Shopping Mall should gain extra Culture tourism weight"
        );
        assert!(
            on.special_building_board_bonus(&g, 0, cid, studio, GrandStrategy::Culture) >= 420.0,
            "Film Studio should receive strong Culture multiplier bonus"
        );
    }
}
