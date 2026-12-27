//! `governments-price-board-and-tier-bonuses`:
//!
//! Scores unlocked governments within the highest unlocked policy-slot tier
//! directly against the live board's `data/governments.json` effects instead
//! of relying solely on a static lane priority table:
//!
//! - **Tier 1 (4 slots)**: `classical_republic` (district-city Housing &
//!   Amenities + GPP) vs `oligarchy` (+4 Melee CS at war/Conquest) vs
//!   `autocracy` (Palace/Plaza yields + Wonder production).
//! - **Tier 2 (6 slots)**: `merchant_republic` (+15% District Prod + governed
//!   Gold) vs `monarchy` (+1 Housing per Wall level in Housing-tight walled
//!   cities + Influence) vs `theocracy` (governed Faith/pop + Faith discount).
//! - **Tier 3 (8 slots)**: `democracy` (+4 Food, +4 Production on every Allied
//!   or Suzerained City-State route) vs `communism` (+0.6 Prod/governed pop +
//!   +10% empire Science) vs `fascism` (+5 Attack CS + +50% Unit Prod during
//!   active major wars). Also upgrades Religion seats into Tier 3/4 slots.
//! - **Tier 4 (10 slots)**: `synthetic_technocracy` (+3 Power/city + +30%
//!   Project Prod) vs `digital_democracy` (+2 Culture/specialty district + +2
//!   Amenities/city) vs `corporate_libertarianism` (+10% Hub/Encampment city
//!   Prod + +1 strategic resource/turn).
//!
//! Preserves Culture tourism government matching, never downgrades policy slot
//! capacity, never induces Anarchy, and keeps a small inertia margin for the
//! current top-tier government to prevent lateral thrashing.
//!
//! Opt-in; off by default.

use super::*;

/// Inertia margin favoring the current government when it already sits in the
/// top unlocked slot tier.
const SAME_TIER_INERTIA: f64 = 25.0;

impl AdvancedAi {
    fn gov_slot_capacity(g: &Game, name: &str) -> i64 {
        g.rules.governments.get(name).map_or(0, |spec| {
            spec.slots.military + spec.slots.economic + spec.slots.diplomatic + spec.slots.wildcard
        })
    }

    fn score_government_for_board(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        gov: &str,
    ) -> f64 {
        let cids = g.player_city_ids(pid);
        let cities_f = cids.len() as f64;
        let at_major_war = g.at_war_with_a_major(pid);

        let mut governed_pop = 0.0;
        let mut governed_gold = 0.0;
        let mut district_cities = 0.0;
        let mut total_specialties = 0.0;
        let mut wall_levels = 0.0;
        let mut tight_walled_cities = 0.0;
        let mut building_district = 0.0;
        let mut building_wonder = false;
        let mut building_project = false;
        let mut amenity_short = 0.0;
        let mut hub_enc_prod = 0.0;
        let mut emp_science = 0.0;
        let mut unpowered_cities = 0.0;

        for &cid in &cids {
            let city = &g.cities[&cid];
            let ys = g.city_yields(cid);
            emp_science += ys.science;
            let specs = city
                .districts
                .keys()
                .filter(|d| g.rules.districts[*d].specialty)
                .count();
            if specs > 0 {
                district_cities += 1.0;
                total_specialties += specs as f64;
            }
            if g.players[pid].governors.contains(&cid) {
                governed_pop += city.pop as f64;
                governed_gold += ys.gold;
            }
            let walls = city
                .buildings
                .iter()
                .filter(|b| g.rules.is_wall(**b))
                .count() as f64;
            if walls > 0.0 {
                wall_levels += walls;
                if g.city_housing(city) - (city.pop as f64) < 2.0 {
                    tight_walled_cities += 1.0;
                }
            }
            if g.city_amenity_surplus(city) < 0 {
                amenity_short += 1.0;
            }
            if !g.city_is_powered(city) {
                unpowered_cities += 1.0;
            }
            if city.districts.keys().any(|d| {
                matches!(
                    g.district_family(*d).as_str(),
                    "commercial_hub" | "encampment"
                )
            }) {
                hub_enc_prod += ys.production;
            }
            match city.queue.first() {
                Some(Item::District { .. }) => building_district += 1.0,
                Some(Item::Wonder { .. }) => building_wonder = true,
                Some(Item::Project { .. }) => building_project = true,
                _ => {}
            }
        }

        let allied_cs_routes = g
            .routes
            .iter()
            .filter(|r| {
                r.owner == pid
                    && g.cities.get(&r.dest).is_some_and(|dest| {
                        dest.owner != pid
                            && (g.alliance_with(pid, dest.owner).is_some()
                                || g.players.get(dest.owner).is_some_and(|p| {
                                    p.is_city_state() && g.suzerain_of(dest.owner) == Some(pid)
                                }))
                    })
            })
            .count() as f64;

        let prod_w = self.yield_value(
            Yields {
                production: 1.0,
                ..Yields::default()
            },
            objective,
        );
        let food_w = self.yield_value(
            Yields {
                food: 1.0,
                ..Yields::default()
            },
            objective,
        );
        let sci_w = self.yield_value(
            Yields {
                science: 1.0,
                ..Yields::default()
            },
            objective,
        );
        let cul_w = self.yield_value(
            Yields {
                culture: 1.0,
                ..Yields::default()
            },
            objective,
        );
        let faith_w = self.yield_value(
            Yields {
                faith: 1.0,
                ..Yields::default()
            },
            objective,
        );

        let mut score = match gov {
            // Tier 1
            "classical_republic" => district_cities * 34.0 + amenity_short * 24.0 + 35.0,
            "oligarchy" => {
                if at_major_war {
                    175.0
                } else if objective == GrandStrategy::Conquest {
                    115.0
                } else {
                    15.0
                }
            }
            "autocracy" => 45.0 + if building_wonder { 90.0 } else { 0.0 },
            // Tier 2
            "merchant_republic" => 70.0 + building_district * 28.0 + governed_gold * 0.10 * 2.0,
            "monarchy" => {
                tight_walled_cities * 52.0
                    + wall_levels * 16.0
                    + if objective == GrandStrategy::Diplomacy {
                        95.0
                    } else {
                        35.0
                    }
            }
            "theocracy" => {
                governed_pop * 0.5 * faith_w * 3.0
                    + if objective == GrandStrategy::Religion {
                        160.0
                    } else if g.players[pid].faith >= 450.0 {
                        75.0
                    } else {
                        15.0
                    }
            }
            // Tier 3
            "democracy" => {
                allied_cs_routes * (4.0 * food_w + 4.0 * prod_w) * 3.0
                    + 45.0
                    + if matches!(objective, GrandStrategy::Culture | GrandStrategy::Diplomacy) {
                        40.0
                    } else {
                        0.0
                    }
            }
            "communism" => {
                governed_pop * 0.6 * prod_w * 3.0
                    + emp_science * 0.10 * sci_w * 3.5
                    + if objective == GrandStrategy::Science {
                        45.0
                    } else {
                        0.0
                    }
            }
            "fascism" => {
                if at_major_war {
                    260.0
                } else if objective == GrandStrategy::Conquest {
                    195.0
                } else {
                    20.0
                }
            }
            // Tier 4
            "synthetic_technocracy" => {
                unpowered_cities * 24.0
                    + cities_f * 10.0
                    + if objective == GrandStrategy::Science || building_project {
                        220.0
                    } else {
                        45.0
                    }
            }
            "digital_democracy" => {
                total_specialties * 2.0 * cul_w * 3.0
                    + amenity_short * 42.0
                    + cities_f * 18.0
                    + if matches!(objective, GrandStrategy::Culture | GrandStrategy::Diplomacy) {
                        65.0
                    } else {
                        0.0
                    }
            }
            "corporate_libertarianism" => {
                let low_fuel = g.players[pid]
                    .strategic_resources
                    .get(&crate::name!("oil"))
                    .copied()
                    .unwrap_or(0.0)
                    < 20.0
                    || g.players[pid]
                        .strategic_resources
                        .get(&crate::name!("aluminum"))
                        .copied()
                        .unwrap_or(0.0)
                        < 20.0;
                hub_enc_prod * 0.10 * prod_w * 3.0
                    + if low_fuel { 145.0 } else { 30.0 }
                    + if objective == GrandStrategy::Conquest || at_major_war {
                        65.0
                    } else {
                        0.0
                    }
            }
            _ => 0.0,
        };

        if g.players[pid].government.as_deref() == Some(gov) {
            score += SAME_TIER_INERTIA;
        }
        score
    }

    /// Hook in `src/ai/advanced.rs` (`strategic_government`): re-rank unlocked
    /// non-anarchy governments in the highest unlocked policy-slot tier by
    /// their real live-board payoff.
    pub(super) fn board_priced_government_choice(
        &self,
        g: &Game,
        pid: usize,
        objective: GrandStrategy,
        has_culture_match: bool,
        fallback: Option<String>,
    ) -> Option<String> {
        if !self.governments_price_board_and_tier_bonuses
            || !self.plays_planning_rules()
            || has_culture_match
        {
            return fallback;
        }
        let current = g.players[pid].government.as_deref();
        let current_cap = current.map_or(0, |name| Self::gov_slot_capacity(g, name));
        let unlocked: Vec<&str> = g
            .rules
            .governments
            .iter()
            .filter(|(_, spec)| {
                spec.civic
                    .as_ref()
                    .is_none_or(|civic| g.players[pid].civics.contains(civic))
            })
            .map(|(name, _)| name.as_str())
            .collect();
        let max_cap = unlocked
            .iter()
            .map(|name| Self::gov_slot_capacity(g, name))
            .max()
            .unwrap_or(0);
        if max_cap <= 2 || max_cap < current_cap {
            return fallback;
        }
        let best = unlocked
            .into_iter()
            .filter(|&name| {
                let cap = Self::gov_slot_capacity(g, name);
                if cap != max_cap {
                    return false;
                }
                let is_current = current == Some(name);
                let returning = g.players[pid].past_governments.contains(name);
                is_current || !returning || cap > current_cap
            })
            .max_by(|a, b| {
                let sa = self.score_government_for_board(g, pid, objective, a);
                let sb = self.score_government_for_board(g, pid, objective, b);
                sa.total_cmp(&sb).then_with(|| b.cmp(a))
            });
        best.map(str::to_string).or(fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gov_fixture() -> (Game, u32, u32) {
        let mut g = Game::new_full(2, 24, 16, 43_013, 240, 0, false);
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
        let c0 = g.found_city_for(0, crate::hex::offset_to_axial(6, 8), None);
        let c1 = g.found_city_for(1, crate::hex::offset_to_axial(16, 8), None);
        g.board_written();
        (g, c0, c1)
    }

    #[test]
    fn off_is_silent() {
        let (g, _, _) = gov_fixture();
        let ai = AdvancedAi::new();
        assert!(!ai.governments_price_board_and_tier_bonuses);
        assert!(!AdvancedAi::legacy().governments_price_board_and_tier_bonuses);
        let fallback = Some("communism".to_string());
        assert_eq!(
            ai.board_priced_government_choice(
                &g,
                0,
                GrandStrategy::Science,
                false,
                fallback.clone()
            ),
            fallback
        );
    }

    #[test]
    fn trade_network_science_empire_prefers_democracy_over_communism_and_war_prefers_fascism() {
        let (mut g, c0, c1) = gov_fixture();
        g.players[0].civics.insert(crate::name!("suffrage"));
        g.players[0].civics.insert(crate::name!("class_struggle"));
        g.players[0].civics.insert(crate::name!("totalitarianism"));
        g.players[0].alliances.insert(
            1,
            crate::game::AllianceState {
                kind: "research".to_string(),
                level: 1,
                points: 0.0,
                ends: 200,
            },
        );
        for _ in 0..8 {
            g.routes.push(crate::game::TradeRoute {
                origin: c0,
                dest: c1,
                owner: 0,
                ends: 200,
            });
        }
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_governments_price_board_and_tier_bonuses();
        let peaceful = ai.board_priced_government_choice(
            &g,
            0,
            GrandStrategy::Science,
            false,
            Some("communism".to_string()),
        );
        assert_eq!(
            peaceful.as_deref(),
            Some("democracy"),
            "8 Allied routes should select Democracy (+32 Food/+32 Prod)"
        );

        // At major war without Allied routes, Fascism (+5 CS / +50% Unit Prod) wins.
        g.players[0].alliances.clear();
        g.routes.clear();
        g.apply(0, &Action::DeclareWar { target: 1 }).unwrap();
        g.board_written();
        let wartime = ai.board_priced_government_choice(
            &g,
            0,
            GrandStrategy::Science,
            false,
            Some("communism".to_string()),
        );
        assert_eq!(
            wartime.as_deref(),
            Some("fascism"),
            "Major late-game war with Totalitarianism should select Fascism"
        );
    }
}
