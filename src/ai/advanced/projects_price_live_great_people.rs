//! `projects-price-live-great-people`: evaluate the actual live Great Person
//! currently on the market across ALL classes and ALL victory lanes in
//! `district_project_value`, and price the engine-real `ai = 0` special
//! repeatable projects (`carnival`, `court_festival`, `carbon_recapture`, and
//! `lijia_*`).
//!
//! **Why (engine audit of `data/projects.json` & `src/ai/advanced/production_values.rs`).**
//! - In `district_project_value`, ONLY `GrandStrategy::Science` inspects the
//!   live Great Person currently offered (`science_live_great_person_affinity`).
//!   Every other lane (`Culture`, `Diplomacy`, `Conquest`, `Expansion`,
//!   `Recovery`, `Religion`) treats a routine Great Engineer/Merchant/Scientist
//!   identically to an empire-wide multiplier powerhouse such as:
//!   - **Great Engineers**: James Watt (`factories_production`), Nikola Tesla
//!     (regional power/prod), Leonardo da Vinci (`workshops_culture`), Sergei
//!     Korolev / Wernher von Braun / Robert Goddard (`space_race_production_pct`),
//!     wonder rushers (`wonder_production`).
//!   - **Great Scientists**: Hypatia (`libraries_science`), Isaac Newton
//!     (`universities_science`), Albert Einstein (`research_labs_science`),
//!     Carl Sagan (`space_race_production_pct`), Stephanie Kwolek, Darwin/Galileo
//!     (`free_technologies`).
//!   - **Great Merchants**: Adam Smith (`policy_slots`), John D. Rockefeller
//!     (`oil_per_turn`), tourism trade multipliers (`trade_partner_tourism_pct`).
//! - Furthermore, `district_project_value` never reads `spec.effects` for:
//!   - **`carbon_recapture`** (`diplomatic_favor: 30`, `co2_recaptured: 50`),
//!     which scores `0.0` despite funding World Congress & Diplomatic Victory!
//!   - **`court_festival`** (`culture_per_spare_luxury: 50`,
//!     `tourism_per_spare_luxury: 50`), which scores `0.0`!
//!   - **`carnival`** (`amenity_while_active: 1`), which ignores its active
//!     Amenity relief!
//!   - **`lijia_food` / `lijia_faith` / `lijia_gold`** (Yongle's conversion
//!     projects), which ignore Housing-headroom growth urgency and Faith-bank
//!     needs.
//!
//! **What the gene does.**
//! - Hooks into `district_project_value` (`src/ai/advanced/production_values.rs`)
//!   when `self.projects_price_live_great_people` is enabled.
//! - Adds a bounded live-GP snipe bonus whenever a project's GPP class offers
//!   an empire-multiplier Great Person AND completing the project meaningfully
//!   closes or wins the race against met rivals.
//! - Prices `diplomatic_favor`, `amenity_while_active`,
//!   `culture_per_spare_luxury` / `tourism_per_spare_luxury`, and `lijia_*`
//!   contextual multipliers directly from `spec.effects` and the live board.
//!
//! Opt-in; off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`.

use super::*;

impl AdvancedAi {
    fn live_great_person_multiplier_score(
        g: &Game,
        pid: usize,
        kind: &str,
        strategy: GrandStrategy,
    ) -> f64 {
        let Some((_, person)) = g.current_great_person(kind) else {
            return 0.0;
        };
        let eff = |key: &str| person.effects.get(key).copied().unwrap_or(0.0);
        let mut score = 0.0;

        // Universal empire-wide multipliers that dominate every tournament lane.
        if eff("policy_slots") > 0.0 {
            score += 360.0;
        }
        if eff("factories_production") > 0.0 {
            score += 320.0;
        }
        if eff("libraries_science") > 0.0
            || eff("universities_science") > 0.0
            || eff("research_labs_science") > 0.0
        {
            score += if strategy == GrandStrategy::Science {
                260.0
            } else {
                290.0
            };
        }
        if eff("free_technologies") > 0.0 {
            score += 240.0;
        }
        if eff("space_race_production_pct") > 0.0 {
            score += if strategy == GrandStrategy::Science {
                340.0
            } else {
                90.0
            };
        }
        if eff("trade_partner_tourism_pct") > 0.0
            || eff("artifact_tourism_pct") > 0.0
            || eff("campus_tourism") > 0.0
            || eff("industrial_zone_tourism") > 0.0
        {
            score += if strategy == GrandStrategy::Culture {
                320.0
            } else {
                45.0
            };
        }
        if eff("workshops_culture") > 0.0 {
            score += if strategy == GrandStrategy::Culture {
                260.0
            } else {
                170.0
            };
        }
        if eff("oil_per_turn") > 0.0 || eff("coal_per_turn") > 0.0 {
            let low_fuel = g.players[pid]
                .strategic_resources
                .get(&crate::name!("oil"))
                .copied()
                .unwrap_or(0.0)
                < 20.0
                || g.players[pid]
                    .strategic_resources
                    .get(&crate::name!("coal"))
                    .copied()
                    .unwrap_or(0.0)
                    < 20.0;
            score += if low_fuel { 250.0 } else { 110.0 };
        }
        if eff("wonder_production") > 0.0 || eff("wonder_purchase") > 0.0 {
            score += if matches!(strategy, GrandStrategy::Culture | GrandStrategy::Diplomacy) {
                210.0
            } else {
                120.0
            };
        }
        if eff("war_weariness_reduction_pct") > 0.0 && g.at_war_with_a_major(pid) {
            score += 180.0;
        }
        score
    }

    fn count_spare_improved_luxuries(g: &Game, pid: usize) -> f64 {
        let mut counts: BTreeMap<Name, u32> = BTreeMap::new();
        for cid in g.player_city_ids(pid) {
            for pos in &g.cities[&cid].owned_tiles {
                let Some(tile) = g.map.tiles.get(pos) else {
                    continue;
                };
                if tile.improvement.is_none() && tile.district.is_none() {
                    continue;
                }
                if let Some(res) = tile.resource {
                    if g.rules
                        .resources
                        .get(res)
                        .is_some_and(|spec| spec.class == "luxury")
                    {
                        *counts.entry(res).or_insert(0) += 1;
                    }
                }
            }
        }
        counts.values().map(|&n| n.saturating_sub(1) as f64).sum()
    }

    /// Hook in `src/ai/advanced/production_values.rs` (`district_project_value`):
    /// score live empire-multiplier Great Person races across all lanes and
    /// price `spec.effects` on `carbon_recapture`, `court_festival`,
    /// `carnival`, and Yongle `lijia_*` projects.
    pub(super) fn live_great_person_and_special_project_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        project: &str,
        strategy: GrandStrategy,
        horizon: f64,
    ) -> f64 {
        if !self.projects_price_live_great_people || !self.plays_planning_rules() {
            return 0.0;
        }
        let Some(spec) = g.rules.projects.get(project) else {
            return 0.0;
        };
        let Some(city) = g.cities.get(&cid) else {
            return 0.0;
        };
        let mut bonus = 0.0;

        // 1. Live Great Person multiplier snipe bonus across ALL classes & lanes.
        for (kind, award) in g.project_completion_gpp_awards(pid, project) {
            if award <= f64::EPSILON
                || !g.great_person_class_earnable(pid, &kind)
                || !g.great_person_class_offered_now(pid, &kind)
                || g.live_great_person_offer_blocker(pid, &kind).is_some()
            {
                continue;
            }
            let gp_score = Self::live_great_person_multiplier_score(g, pid, &kind, strategy);
            if gp_score <= 0.0 {
                continue;
            }
            let cost = g.gp_cost(pid, &kind).max(1.0);
            let mine = g.players[pid].gpp.get(&kind).copied().unwrap_or(0.0);
            let rival = g
                .players
                .iter()
                .filter(|player| player.id != pid && player.alive && player.is_major())
                .map(|player| player.gpp.get(&kind).copied().unwrap_or(0.0))
                .fold(0.0_f64, f64::max);
            let progress_share = (award / cost).clamp(0.0, 1.0);
            let finishes_now = mine < cost && mine + award + f64::EPSILON >= cost;
            let overtakes_rival = rival > mine && mine + award > rival;
            let urgency = if finishes_now {
                1.6
            } else if overtakes_rival {
                1.2
            } else {
                0.35 + 0.65 * progress_share
            };
            bonus += gp_score * urgency;
        }

        // 2. `carbon_recapture`: +30 Diplomatic Favor & CO2 mitigation.
        let favor = spec.effects.get("diplomatic_favor").copied().unwrap_or(0.0);
        if favor > 0.0 {
            let diplo_weight = if strategy == GrandStrategy::Diplomacy
                || self.active_victory_target(g) == Some(VictoryTarget::Diplomacy)
            {
                26.0
            } else {
                8.0
            };
            bonus += favor * diplo_weight;
        }

        // 3. `carnival`: +1 Amenity while active (relieves negative-Amenity cities).
        let active_amenity = spec
            .effects
            .get("amenity_while_active")
            .copied()
            .unwrap_or(0.0);
        if active_amenity > 0.0 {
            let deficit = (-g.city_amenity_surplus(city)).max(0) as f64;
            bonus += active_amenity * (22.0 + deficit * 18.0) * horizon.min(10.0);
        }

        // 4. `court_festival`: +50 Culture & +50 Tourism per spare luxury copy.
        let cul_per_lux = spec
            .effects
            .get("culture_per_spare_luxury")
            .copied()
            .unwrap_or(0.0);
        let tour_per_lux = spec
            .effects
            .get("tourism_per_spare_luxury")
            .copied()
            .unwrap_or(0.0);
        if cul_per_lux > 0.0 || tour_per_lux > 0.0 {
            let spare = Self::count_spare_improved_luxuries(g, pid);
            if spare > 0.0 {
                let tour_weight = if strategy == GrandStrategy::Culture {
                    12.0
                } else {
                    2.5
                };
                bonus += spare * (cul_per_lux * 3.5 + tour_per_lux * tour_weight);
            }
        }

        // 5. Yongle `lijia_food` growth acceleration when city has Housing room
        //    and has not yet hit population 10 (Yongle's Lijia bonus threshold!).
        if project == "lijia_food" && city.pop < 10 {
            let housing_room = (g.city_housing(city) - city.pop as f64).max(0.0);
            if housing_room >= 2.0 {
                bonus += (10 - city.pop) as f64 * 28.0;
            }
        }

        bonus
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 43_027, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        let c1 = g.found_city_for(0, crate::hex::offset_to_axial(6, 8), None);
        g.found_city_for(1, crate::hex::offset_to_axial(18, 8), None);
        let iz_pos = g.nbrs(g.cities[&c1].pos).into_iter().next().unwrap();
        if let Some(t) = g.map.tiles.get_mut(&iz_pos) {
            t.owner_city = Some(c1);
            t.district = Some(crate::name!("industrial_zone"));
        }
        let city = g.cities.get_mut(&c1).unwrap();
        if !city.owned_tiles.contains(&iz_pos) {
            city.owned_tiles.push(iz_pos);
        }
        city.districts
            .insert(crate::name!("industrial_zone"), iz_pos);
        g.board_written();
        (g, c1)
    }

    #[test]
    fn off_is_silent() {
        let (g, c1) = project_fixture();
        let ai = AdvancedAi::new();
        assert!(!ai.projects_price_live_great_people);
        assert!(!AdvancedAi::legacy().projects_price_live_great_people);
        assert_eq!(
            ai.live_great_person_and_special_project_bonus(
                &g,
                0,
                c1,
                "carbon_recapture",
                GrandStrategy::Diplomacy,
                5.0,
            ),
            0.0
        );
    }

    #[test]
    fn prices_carbon_recapture_and_live_engineer_multiplier_snipe() {
        let (mut g, c1) = project_fixture();
        let mut ai = AdvancedAi::new();
        ai.enable_projects_price_live_great_people();

        let carbon_diplo = ai.live_great_person_and_special_project_bonus(
            &g,
            0,
            c1,
            "carbon_recapture",
            GrandStrategy::Diplomacy,
            5.0,
        );
        let carbon_conquest = ai.live_great_person_and_special_project_bonus(
            &g,
            0,
            c1,
            "carbon_recapture",
            GrandStrategy::Conquest,
            5.0,
        );
        assert!(
            carbon_diplo > carbon_conquest && carbon_diplo >= 700.0,
            "Carbon Recapture (+30 Favor) should score high in Diplomacy ({carbon_diplo} vs {carbon_conquest})"
        );

        // Put James Watt (`factories_production`) as the current Great Engineer!
        g.edit_rules()
            .great_people
            .retain(|id, _| id == "james_watt");
        g.board_written();
        let watt_bonus = ai.live_great_person_and_special_project_bonus(
            &g,
            0,
            c1,
            "industrial_zone_logistics",
            GrandStrategy::Expansion,
            5.0,
        );
        assert!(
            watt_bonus >= 100.0,
            "Industrial Zone Logistics should get a live-GP multiplier bonus when James Watt is offered (got {watt_bonus})"
        );
    }
}
