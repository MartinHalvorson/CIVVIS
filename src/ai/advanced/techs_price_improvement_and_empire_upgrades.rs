//! `techs-price-improvement-and-empire-upgrades`: price `data/tree_effects.json`
//! global technology and civic effects (`spec.effects`) and civic Governor
//! Titles (`spec.governor_title`) in `tech_value` and `civic_value`
//! (`src/ai/advanced/research.rs`).
//!
//! **Why (engine audit of `data/tree_effects.json` & `src/ai/advanced/research.rs`).**
//! - `TechSpec::effects`, `CivicSpec::effects` (loaded from
//!   `data/tree_effects.json` and modifiers), and `CivicSpec::governor_title`
//!   (14 civics each granting a full Governor Title!) are NEVER read by
//!   `tech_value` or `civic_value` (`ai_hits = 0`).
//! - As a result, fallback research evaluation scores `0.0` for:
//!   - Empire-wide tile improvement yield upgrades multiplied across every
//!     standing Mine (`apprenticeship`, `industrialization`, `smart_materials`),
//!     Lumber Mill (`steel`, `cybernetics`), Quarry (`gunpowder`, `rocketry`,
//!     `predictive_systems`), Farm (`feudalism`, `replaceable_parts`), Pasture
//!     (`stirrups`, `replaceable_parts`, `robotics`), Plantation (`feudalism`,
//!     `scientific_theory`, `globalization`), Camp (`mercantilism`,
//!     `synthetic_materials`), Fishing Boats (`cartography`, `colonialism`,
//!     `plastics`), and Oil Well (`predictive_systems`).
//!   - Empire-wide combat, defense, economy, and tourism multipliers:
//!     `diplomatic_visibility` (`printing`: +3 Combat Strength globally!),
//!     `writing_tourism_pct`, `improvement_culture_tourism` (`flight`),
//!     `tourism_pct` (`computers` & `environmentalism`: +25% Tourism!),
//!     `urban_defenses` (`steel`: instant 400-HP Modern Walls on all cities!),
//!     `corps_fleets` (`nationalism`), `armies_armadas` (`mobilization`),
//!     `flanking_support` (`military_tradition`), `trade_route_capacity`
//!     (`foreign_trade`), `national_parks` / `plant_woods` (`conservation`),
//!     and Giant Death Robot upgrades when the empire fields a GDR.
//!   - Strategic resource reveals (`iron`, `horses`, `niter`, `coal`, `oil`,
//!     `aluminum`, `uranium`) and the 14 civics that grant a free Governor Title.
//!
//! **What the gene does.**
//! - Hooks at the end of `tech_value` and `civic_value` (before cost/boost
//!   normalization) to add board-scaled value from `spec.effects`,
//!   `spec.governor_title`, and strategic resource reveals.
//!
//! Opt-in; off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`.

use super::*;

#[derive(Default)]
struct ImprovementCounts {
    mines: f64,
    lumber_mills: f64,
    quarries: f64,
    farms: f64,
    pastures: f64,
    plantations: f64,
    camps: f64,
    fishing_boats: f64,
    oil_wells: f64,
    culture_improvements: f64,
}

impl AdvancedAi {
    fn count_empire_improvements(g: &Game, pid: usize) -> ImprovementCounts {
        let mut c = ImprovementCounts::default();
        for cid in g.player_city_ids(pid) {
            for pos in &g.cities[&cid].owned_tiles {
                let Some(tile) = g.map.tiles.get(pos) else {
                    continue;
                };
                if tile.pillaged {
                    continue;
                }
                let Some(imp) = tile.improvement else {
                    continue;
                };
                match imp.as_str() {
                    "mine" => c.mines += 1.0,
                    "lumber_mill" => c.lumber_mills += 1.0,
                    "quarry" => c.quarries += 1.0,
                    "farm" => c.farms += 1.0,
                    "pasture" => c.pastures += 1.0,
                    "plantation" => c.plantations += 1.0,
                    "camp" => c.camps += 1.0,
                    "fishing_boats" => c.fishing_boats += 1.0,
                    "oil_well" | "offshore_oil_rig" => c.oil_wells += 1.0,
                    _ => {}
                }
                if g.rules
                    .improvements
                    .get(imp)
                    .is_some_and(|spec| spec.yields.culture > 0.0)
                {
                    c.culture_improvements += 1.0;
                }
            }
        }
        c
    }

    fn score_tree_effects(
        &self,
        g: &Game,
        pid: usize,
        effects: &BTreeMap<String, f64>,
        strategy: GrandStrategy,
    ) -> f64 {
        if effects.is_empty() {
            return 0.0;
        }
        let counts = Self::count_empire_improvements(g, pid);
        let prod_w = self.yield_value(
            Yields {
                production: 1.0,
                ..Yields::default()
            },
            strategy,
        );
        let food_w = self.yield_value(
            Yields {
                food: 1.0,
                ..Yields::default()
            },
            strategy,
        );
        let gold_w = self.yield_value(
            Yields {
                gold: 1.0,
                ..Yields::default()
            },
            strategy,
        );
        let at_war = g.at_war_with_a_major(pid);
        let cities = g.player_city_ids(pid).len() as f64;
        let has_gdr = g
            .units
            .values()
            .any(|u| u.owner == pid && u.kind == "giant_death_robot");

        let mut bonus = 0.0;
        for (key, &amt) in effects {
            if amt <= 0.0 {
                continue;
            }
            match key.as_str() {
                // Empire-wide improvement Production upgrades.
                "mine_production" => bonus += amt * counts.mines.min(18.0) * prod_w * 11.0,
                "lumber_mill_production" => {
                    bonus += amt * counts.lumber_mills.min(18.0) * prod_w * 11.0;
                }
                "quarry_production" => bonus += amt * counts.quarries.min(12.0) * prod_w * 10.0,
                "pasture_production" => bonus += amt * counts.pastures.min(12.0) * prod_w * 10.0,
                "camp_production" => bonus += amt * counts.camps.min(12.0) * prod_w * 10.0,
                "fishing_boats_production" => {
                    bonus += amt * counts.fishing_boats.min(14.0) * prod_w * 10.0;
                }
                "oil_improvement_production" => {
                    bonus += amt * counts.oil_wells.min(8.0) * prod_w * 10.0;
                }

                // Empire-wide improvement Food upgrades.
                "pasture_food" => bonus += amt * counts.pastures.min(12.0) * food_w * 9.0,
                "plantation_food" => bonus += amt * counts.plantations.min(12.0) * food_w * 9.0,
                "fishing_boats_food" => {
                    bonus += amt * counts.fishing_boats.min(14.0) * food_w * 9.0;
                }
                "camp_food" => bonus += amt * counts.camps.min(12.0) * food_w * 9.0,
                "farm_pair_adjacency_food" => {
                    bonus += amt * (counts.farms.min(16.0) * 0.45) * food_w * 9.5;
                }
                "farm_adjacency_food" => {
                    bonus += amt * (counts.farms.min(18.0) * 0.75) * food_w * 10.0;
                }

                // Empire-wide improvement Gold upgrades.
                "fishing_boats_gold" => {
                    bonus += amt * counts.fishing_boats.min(14.0) * gold_w * 8.0;
                }
                "camp_gold" => bonus += amt * counts.camps.min(12.0) * gold_w * 8.0,
                "plantation_gold" => bonus += amt * counts.plantations.min(12.0) * gold_w * 8.0,

                // Global combat, defense, trade, and tourism unlocks.
                "diplomatic_visibility" => {
                    bonus += amt
                        * if strategy == GrandStrategy::Conquest || at_war {
                            165.0
                        } else {
                            85.0
                        };
                }
                "urban_defenses" => {
                    bonus += cities.min(14.0)
                        * if at_war || strategy == GrandStrategy::Conquest {
                            24.0
                        } else {
                            12.0
                        };
                }
                "corps_fleets" | "armies_armadas" => {
                    bonus += if strategy == GrandStrategy::Conquest || at_war {
                        175.0
                    } else {
                        55.0
                    };
                }
                "flanking_support" => {
                    bonus += if strategy == GrandStrategy::Conquest || at_war {
                        75.0
                    } else {
                        25.0
                    };
                }
                "trade_route_capacity" => bonus += amt * 95.0,
                "tourism_pct" => {
                    bonus += amt
                        * if strategy == GrandStrategy::Culture {
                            11.0
                        } else {
                            1.2
                        };
                }
                "writing_tourism_pct" => {
                    if strategy == GrandStrategy::Culture {
                        bonus += amt * 1.4;
                    }
                }
                "improvement_culture_tourism" => {
                    if strategy == GrandStrategy::Culture {
                        bonus += 95.0 + counts.culture_improvements.min(12.0) * 20.0;
                    }
                }
                "national_parks" | "plant_woods" => {
                    bonus += if strategy == GrandStrategy::Culture {
                        90.0
                    } else {
                        25.0
                    };
                }
                "gdr_air_defense"
                | "gdr_anti_air_strength"
                | "gdr_ranged_vs_district"
                | "gdr_movement"
                | "gdr_armor" => {
                    if has_gdr {
                        bonus += 130.0;
                    }
                }
                _ => {}
            }
        }
        bonus
    }

    /// Hook in `src/ai/advanced/research.rs` (`tech_value`): price
    /// `TechSpec::effects` and strategic resource reveals against the live board.
    pub(super) fn tech_tree_effects_board_value(
        &self,
        g: &Game,
        pid: usize,
        tech: &str,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.techs_price_improvement_and_empire_upgrades {
            return 0.0;
        }
        let Some(spec) = g.rules.techs.get(tech) else {
            return 0.0;
        };
        let mut bonus = self.score_tree_effects(g, pid, &spec.effects, strategy);
        let reveals_strategic = g
            .rules
            .resources
            .values()
            .any(|res| res.class == "strategic" && res.tech.as_deref() == Some(tech));
        if reveals_strategic {
            bonus += if strategy == GrandStrategy::Conquest || g.at_war_with_a_major(pid) {
                85.0
            } else {
                55.0
            };
        }
        bonus
    }

    /// Hook in `src/ai/advanced/research.rs` (`civic_value`): price
    /// `CivicSpec::effects` and `CivicSpec::governor_title` against the live board.
    pub(super) fn civic_tree_effects_board_value(
        &self,
        g: &Game,
        pid: usize,
        civic: &str,
        strategy: GrandStrategy,
    ) -> f64 {
        if !self.techs_price_improvement_and_empire_upgrades {
            return 0.0;
        }
        let Some(spec) = g.rules.civics.get(civic) else {
            return 0.0;
        };
        let mut bonus = self.score_tree_effects(g, pid, &spec.effects, strategy);
        if spec.governor_title > 0 {
            bonus += spec.governor_title as f64 * 75.0;
        }
        bonus
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree_effects_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 43_037, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.hills = false;
            tile.feature = None;
            tile.resource = None;
            tile.improvement = None;
            tile.district = None;
        }
        let c1 = g.found_city_for(0, crate::hex::offset_to_axial(8, 8), None);
        g.found_city_for(1, crate::hex::offset_to_axial(18, 8), None);
        // Place 6 Mines in c1 so mine_production techs scale sharply.
        for pos in g.nbrs(g.cities[&c1].pos) {
            if let Some(t) = g.map.tiles.get_mut(&pos) {
                t.owner_city = Some(c1);
                t.hills = true;
                t.improvement = Some(crate::name!("mine"));
            }
            let city = g.cities.get_mut(&c1).unwrap();
            if !city.owned_tiles.contains(&pos) {
                city.owned_tiles.push(pos);
            }
        }
        g.board_written();
        (g, c1)
    }

    #[test]
    fn off_is_silent() {
        let (g, _) = tree_effects_fixture();
        let ai = AdvancedAi::new();
        assert!(!ai.techs_price_improvement_and_empire_upgrades);
        assert!(!AdvancedAi::legacy().techs_price_improvement_and_empire_upgrades);
        assert_eq!(
            ai.tech_tree_effects_board_value(&g, 0, "industrialization", GrandStrategy::Science),
            0.0
        );
        assert_eq!(
            ai.civic_tree_effects_board_value(&g, 0, "state_workforce", GrandStrategy::Science),
            0.0
        );
    }

    #[test]
    fn industrialization_printing_and_governor_title_civics_lift_with_board() {
        let (g, _) = tree_effects_fixture();
        let mut ai = AdvancedAi::new();
        ai.enable_techs_price_improvement_and_empire_upgrades();

        let ind_bonus =
            ai.tech_tree_effects_board_value(&g, 0, "industrialization", GrandStrategy::Science);
        assert!(
            ind_bonus >= 250.0,
            "Industrialization with 6 Mines + Coal reveal should earn strong board lift (got {ind_bonus})"
        );
        let printing_war =
            ai.tech_tree_effects_board_value(&g, 0, "printing", GrandStrategy::Conquest);
        assert!(
            printing_war >= 150.0,
            "Printing (+1 Diplomatic Visibility = +3 CS) should score strongly in Conquest (got {printing_war})"
        );
        let gov_civic =
            ai.civic_tree_effects_board_value(&g, 0, "state_workforce", GrandStrategy::Expansion);
        assert!(
            gov_civic >= 70.0,
            "State Workforce (+1 Governor Title) should price its Governor Title (got {gov_civic})"
        );
    }
}
