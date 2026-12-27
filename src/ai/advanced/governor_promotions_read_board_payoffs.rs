//! `governor-promotions-read-board-payoffs`: score available Governor
//! promotions directly from the assigned city's and empire's live board
//! payoffs, exploiting Civilization VI's OR-prerequisite promotion tree
//! (`Game::available_governor_promotions`) instead of walking a static fixed
//! list.
//!
//! **Why (engine audit of `data/governors.json` & `src/ai/advanced/policies.rs`).**
//! - `Game::available_governor_promotions` uses `.any(...)` over a promotion's
//!   `requires` list, matching Civilization VI's tree where reaching a Tier-3
//!   keystone only requires ONE side of the tree (3 titles, not 5).
//! - The static `governor_promotion_priority` list in `policies.rs` buys EVERY
//!   opposite-side Tier-1 and Tier-2 promotion before reaching the Tier-3
//!   powerhouse:
//!   - **Magnus** buys both `provision` + `surplus_logistics` + `black_marketeer`
//!     + `industrialist` (5 titles!) before `vertical_integration` (+regional
//!     production from ALL Industrial Zones within 6 tiles), even when 2+
//!     regional IZs already overlap his city.
//!   - **Amani** buys `emissary` + `affluence` + `local_informants` +
//!     `foreign_investor` (5 titles!) before `puppeteer` (doubles Envoys at
//!     her City-State), when `affluence` -> `foreign_investor` -> `puppeteer`
//!     takes only 3 titles and adds a free Luxury + Strategic resource along
//!     the way.
//!   - **Liang** buys `zoning_commissioner` -> `aquaculture` ->
//!     `reinforced_materials` -> `water_works` (4 titles!) even in Housing-tight
//!     cities with Aqueducts/Neighborhoods/Dams/Canals where `aquaculture` ->
//!     `water_works` delivers +2 Housing / +1 Amenity in 2 titles.
//!   - **Reyna** buys `harbormaster` (+100% Hub/Harbor adjacency) even in cities
//!     without a Commercial Hub or Harbor, and buys both Tier-1s before
//!     `tax_collector` -> `contractor` (Gold-buy Districts).
//!   - **Moksha** buys both Tier-1s before `citadel_of_god` -> `divine_architect`
//!     (Faith-buy Districts) or `patron_saint` (extra Apostle promotion).
//!   - **Victor** buys both Tier-1s before `embrasure` (+1 free unit promotion
//!     and extra city strike), and takes `garrison_commander` over
//!     `defense_logistics` (+1 strategic resource/turn + siege immunity) even
//!     when strategic resources are scarce.
//!   - **Ibrahim** (Ottoman Grand Vizier) has no promotion priority at all
//!     (`_ => &[]`) so all 5 promotions score zero.
//!
//! **What the gene does.**
//! - Hooks into `preferred_governor_promotion` (`src/ai/advanced/policies.rs`)
//!   when `self.governor_promotions_read_board_payoffs` is enabled.
//! - Scores every legal promotion returned by `available_governor_promotions`
//!   using public city/empire state (regional IZ overlap, Housing headroom,
//!   Aqueduct/Neighborhood/Dam/Canal presence, Hub/Harbor vs unimproved
//!   features, Amani City-State Suzerain leverage, Faith/Gold treasuries,
//!   strategic resource scarcity, air threat, and victory lane), and breaks
//!   ties deterministically by promotion name.
//!
//! Opt-in; off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`.

use super::*;

impl AdvancedAi {
    fn regional_iz_count(g: &Game, pid: usize, city_id: u32) -> usize {
        let Some(target) = g.cities.get(&city_id) else {
            return 0;
        };
        g.player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                let other = &g.cities[cid];
                let Some(iz_pos) = other.districts.iter().find_map(|(d, p)| {
                    (g.district_family(*d).as_str() == "industrial_zone").then_some(*p)
                }) else {
                    return false;
                };
                let has_regional = other.buildings.iter().any(|b| {
                    matches!(
                        b.as_str(),
                        "factory" | "coal_power_plant" | "oil_power_plant" | "nuclear_power_plant"
                    ) && !other.pillaged_buildings.contains(b)
                });
                has_regional && g.wdist_capped(target.pos, iz_pos, 6) <= 6
            })
            .count()
    }

    fn amani_puppeteer_terms(g: &Game, pid: usize, minor: usize) -> (i64, i64, bool, bool) {
        let raw = g.players[pid]
            .envoys
            .iter()
            .find(|&&(m, _)| m == minor)
            .map_or(0, |&(_, n)| n);
        let with_amani = ((raw as f64 + 2.0) * 2.0).round() as i64;
        let best_rival = g
            .players
            .iter()
            .filter(|other| other.alive && other.is_major() && other.id != pid)
            .map(|other| g.envoys_at(other.id, minor))
            .max()
            .unwrap_or(0);
        let suz_without = raw >= 3 && raw > best_rival;
        let suz_with = with_amani >= 3 && with_amani > best_rival;
        (raw, best_rival, suz_without, suz_with)
    }

    fn score_governor_promotion(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        governor: &str,
        promotion: &str,
    ) -> f64 {
        let target = self.active_victory_target(g);
        let is_science =
            strategy == GrandStrategy::Science || target == Some(VictoryTarget::Science);
        let is_culture =
            strategy == GrandStrategy::Culture || target == Some(VictoryTarget::Culture);
        let is_religion =
            strategy == GrandStrategy::Religion || target == Some(VictoryTarget::Religion);
        let is_conquest =
            strategy == GrandStrategy::Conquest || target == Some(VictoryTarget::Domination);
        let at_major_war = g.at_war_with_a_major(pid);

        let state = g.players[pid].governor_roster.get(governor);
        let cid = state.and_then(|s| s.city);
        let city = cid.and_then(|id| g.cities.get(&id));
        let own_city = city.filter(|c| c.owner == pid);

        let low_strategics = ["oil", "aluminum", "coal", "niter", "iron"]
            .iter()
            .any(|res| {
                g.players[pid]
                    .strategic_resources
                    .get(&Name::new(res))
                    .copied()
                    .unwrap_or(0.0)
                    < 15.0
            });

        match (governor, promotion) {
            // ---------------- Magnus ----------------
            ("magnus", "vertical_integration") => {
                let izs = cid
                    .filter(|id| g.cities.get(id).is_some_and(|c| c.owner == pid))
                    .map(|id| Self::regional_iz_count(g, pid, id))
                    .unwrap_or(0) as f64;
                let has_spaceport = own_city.is_some_and(|c| {
                    c.districts
                        .keys()
                        .any(|d| g.district_family(*d) == "spaceport")
                });
                360.0 + izs * 140.0 + if has_spaceport { 180.0 } else { 0.0 }
            }
            ("magnus", "industrialist") => {
                let izs = cid
                    .filter(|id| g.cities.get(id).is_some_and(|c| c.owner == pid))
                    .map(|id| Self::regional_iz_count(g, pid, id))
                    .unwrap_or(0) as f64;
                let has_plant = own_city.is_some_and(|c| {
                    c.buildings.iter().any(|b| {
                        matches!(
                            b.as_str(),
                            "coal_power_plant" | "oil_power_plant" | "nuclear_power_plant"
                        )
                    })
                });
                let has_iz = own_city.is_some_and(|c| {
                    c.districts
                        .keys()
                        .any(|d| g.district_family(*d) == "industrial_zone")
                });
                // Fast-tracks `vertical_integration` via `surplus_logistics` -> `industrialist`.
                220.0
                    + izs * 85.0
                    + if has_plant { 120.0 } else { 0.0 }
                    + if has_iz { 55.0 } else { 0.0 }
            }
            ("magnus", "provision") => {
                let cities = g.player_city_ids(pid).len();
                let training_settler = own_city.is_some_and(|c| {
                    matches!(
                        c.queue.first(),
                        Some(Item::Unit { unit }) if unit == "settler"
                    )
                });
                if training_settler {
                    440.0
                } else if cities < 8 {
                    330.0
                } else if cities < 12 {
                    210.0
                } else {
                    110.0
                }
            }
            ("magnus", "surplus_logistics") => {
                let cities = g.player_city_ids(pid).len();
                let izs = cid
                    .filter(|id| g.cities.get(id).is_some_and(|c| c.owner == pid))
                    .map(|id| Self::regional_iz_count(g, pid, id))
                    .unwrap_or(0) as f64;
                260.0 + izs * 45.0 + if cities >= 8 { 60.0 } else { 0.0 }
            }
            ("magnus", "black_marketeer") => {
                let izs = cid
                    .filter(|id| g.cities.get(id).is_some_and(|c| c.owner == pid))
                    .map(|id| Self::regional_iz_count(g, pid, id))
                    .unwrap_or(0) as f64;
                let has_surplus = state.is_some_and(|s| s.promotions.contains("surplus_logistics"));
                let war_pull = if is_conquest || (at_major_war && low_strategics) {
                    160.0
                } else {
                    0.0
                };
                // Only fast-track VI through Black Marketeer if Surplus Logistics isn't held.
                let vi_bridge = if !has_surplus && izs >= 2.0 {
                    110.0
                } else {
                    0.0
                };
                120.0 + war_pull + vi_bridge
            }

            // ---------------- Liang ----------------
            ("liang", "water_works") => {
                let infra = own_city.map_or(0, |c| {
                    c.districts
                        .keys()
                        .filter(|d| {
                            matches!(
                                g.district_family(**d).as_str(),
                                "aqueduct" | "neighborhood" | "dam" | "canal"
                            )
                        })
                        .count()
                }) as f64;
                let tight_housing = own_city
                    .map(|c| g.city_housing(c) - c.pop as f64 <= 2.0)
                    .unwrap_or(false);
                220.0 + infra * 140.0 + if tight_housing { 130.0 } else { 0.0 }
            }
            ("liang", "zoning_commissioner") => {
                let districts = own_city.map_or(0, |c| c.districts.len()) as f64;
                let building_district = own_city
                    .is_some_and(|c| matches!(c.queue.first(), Some(Item::District { .. })));
                275.0
                    + if building_district { 85.0 } else { 0.0 }
                    + if districts < 4.0 { 45.0 } else { 0.0 }
            }
            ("liang", "aquaculture") => {
                let coast_tiles = own_city.map_or(0, |c| {
                    c.owned_tiles
                        .iter()
                        .filter(|pos| {
                            g.map
                                .tiles
                                .get(pos)
                                .is_some_and(|t| t.terrain == "coast" && t.improvement.is_none())
                        })
                        .count()
                }) as f64;
                let infra = own_city.map_or(0, |c| {
                    c.districts
                        .keys()
                        .filter(|d| {
                            matches!(
                                g.district_family(**d).as_str(),
                                "aqueduct" | "neighborhood" | "dam" | "canal"
                            )
                        })
                        .count()
                }) as f64;
                let tight_housing = own_city
                    .map(|c| g.city_housing(c) - c.pop as f64 <= 2.0)
                    .unwrap_or(false);
                // Opens `water_works` in 2 titles when Housing/Aqueduct/Dam infrastructure is present!
                155.0
                    + coast_tiles.min(6.0) * 30.0
                    + infra * 85.0
                    + if tight_housing && infra >= 1.0 {
                        90.0
                    } else {
                        0.0
                    }
            }
            ("liang", "reinforced_materials") => 185.0,
            ("liang", "parks_and_recreation") => {
                if is_culture {
                    350.0
                } else {
                    230.0
                }
            }

            // ---------------- Amani ----------------
            ("amani", "puppeteer") => {
                if let Some(cs_city) = city.filter(|c| g.players[c.owner].is_city_state()) {
                    let (raw, best_rival, suz_without, suz_with) =
                        Self::amani_puppeteer_terms(g, pid, cs_city.owner);
                    if (suz_with && !suz_without) || (raw >= 3 && raw <= best_rival + 2) {
                        520.0
                    } else {
                        360.0
                    }
                } else {
                    180.0
                }
            }
            ("amani", "foreign_investor") => {
                // Fast-tracks `puppeteer` in 3 titles when stationed at a City-State
                // and grants access to its strategic resources.
                if city.is_some_and(|c| g.players[c.owner].is_city_state()) {
                    380.0 + if low_strategics { 60.0 } else { 0.0 }
                } else {
                    140.0
                }
            }
            ("amani", "affluence") => {
                // Opens `foreign_investor` -> `puppeteer` AND grants +1 copy of CS Luxury.
                if city.is_some_and(|c| g.players[c.owner].is_city_state()) {
                    340.0
                } else {
                    160.0
                }
            }
            ("amani", "emissary") => {
                if city.is_some_and(|c| g.players[c.owner].is_city_state()) {
                    130.0
                } else {
                    280.0
                }
            }
            ("amani", "local_informants") => {
                if city.is_some_and(|c| g.players[c.owner].is_city_state()) {
                    150.0
                } else {
                    250.0
                }
            }

            // ---------------- Reyna ----------------
            ("reyna", "harbormaster") => {
                let has_trade_district = own_city.is_some_and(|c| {
                    c.districts.keys().any(|d| {
                        matches!(g.district_family(*d).as_str(), "commercial_hub" | "harbor")
                    }) || matches!(
                        c.queue.first(),
                        Some(Item::District { district, .. })
                            if matches!(g.district_family(*district).as_str(), "commercial_hub" | "harbor")
                    )
                });
                if has_trade_district {
                    340.0
                } else {
                    95.0
                }
            }
            ("reyna", "forestry_management") => {
                let unimproved_features = own_city.map_or(0, |c| {
                    c.owned_tiles
                        .iter()
                        .filter(|pos| {
                            g.map.tiles.get(pos).is_some_and(|t| {
                                t.feature.is_some()
                                    && t.improvement.is_none()
                                    && t.district.is_none()
                            })
                        })
                        .count()
                }) as f64;
                let has_preserve = own_city.is_some_and(|c| {
                    c.districts
                        .keys()
                        .any(|d| g.district_family(*d) == "preserve")
                });
                190.0
                    + unimproved_features.min(8.0) * 35.0
                    + if is_culture || has_preserve {
                        90.0
                    } else {
                        0.0
                    }
            }
            ("reyna", "tax_collector") => {
                let pop = own_city.map_or(4, |c| c.pop) as f64;
                // Beats buying a redundant second Tier-1 promotion so Reyna reaches `contractor`.
                260.0 + pop * 16.0
            }
            ("reyna", "contractor") => {
                let gold = g.players[pid].gold;
                let wants_district_buy = gold >= 800.0 || is_science || is_culture || is_conquest;
                if wants_district_buy {
                    400.0
                } else {
                    250.0
                }
            }
            ("reyna", "renewable_subsidizer") => {
                let renewables = own_city.map_or(0, |c| {
                    c.owned_tiles
                        .iter()
                        .filter(|pos| {
                            g.map.tiles.get(pos).is_some_and(|t| {
                                t.improvement.is_some_and(|imp| {
                                    matches!(
                                        imp.as_str(),
                                        "solar_farm"
                                            | "wind_farm"
                                            | "offshore_wind_farm"
                                            | "geothermal_plant"
                                    )
                                })
                            })
                        })
                        .count()
                }) as f64;
                140.0 + renewables * 75.0
            }

            // ---------------- Moksha ----------------
            ("moksha", "divine_architect") => {
                if !is_religion || g.players[pid].faith >= 600.0 {
                    410.0
                } else {
                    260.0
                }
            }
            ("moksha", "patron_saint") => {
                if is_religion {
                    400.0
                } else {
                    180.0
                }
            }
            ("moksha", "citadel_of_god") => {
                // Opens `divine_architect` / `patron_saint` in 2 titles instead of 3.
                340.0
            }
            ("moksha", "grand_inquisitor") => {
                if is_religion {
                    300.0
                } else {
                    190.0
                }
            }
            ("moksha", "laying_on_of_hands") => {
                if at_major_war || !is_religion {
                    290.0
                } else {
                    230.0
                }
            }

            // ---------------- Victor ----------------
            ("victor", "embrasure") => {
                // +1 free promotion on trained units + extra city strike: beats buying
                // the second Tier-1 promotion once either Tier-1 is held.
                370.0
            }
            ("victor", "defense_logistics") => {
                let under_fire = own_city.is_some_and(|c| {
                    c.last_attacked > 0 && g.turn.saturating_sub(c.last_attacked) <= 4
                });
                250.0
                    + if low_strategics { 100.0 } else { 0.0 }
                    + if under_fire { 70.0 } else { 0.0 }
            }
            ("victor", "garrison_commander") => {
                let low_loyalty = own_city.is_some_and(|c| c.loyalty < 75.0);
                let under_fire = own_city.is_some_and(|c| {
                    c.last_attacked > 0 && g.turn.saturating_sub(c.last_attacked) <= 4
                });
                260.0 + if low_loyalty { 110.0 } else { 0.0 } + if under_fire { 80.0 } else { 0.0 }
            }
            ("victor", "air_defense_initiative") => {
                let rival_has_air = g.units.values().any(|u| {
                    u.owner != pid
                        && g.players[u.owner].is_major()
                        && g.rules.units[u.kind].domain.as_deref() == Some("air")
                });
                if rival_has_air {
                    320.0
                } else {
                    90.0
                }
            }
            ("victor", "arms_race_proponent") => {
                if is_conquest && g.turn >= 140 {
                    240.0
                } else {
                    80.0
                }
            }

            // ---------------- Pingala ----------------
            ("pingala", "researcher") => {
                if is_culture {
                    355.0
                } else {
                    390.0
                }
            }
            ("pingala", "connoisseur") => {
                if is_culture {
                    390.0
                } else {
                    355.0
                }
            }
            ("pingala", "grants") => 320.0,
            ("pingala", "space_initiative") => {
                let has_spaceport = own_city.is_some_and(|c| {
                    c.districts
                        .keys()
                        .any(|d| g.district_family(*d) == "spaceport")
                });
                if is_science || has_spaceport {
                    365.0
                } else {
                    95.0
                }
            }
            ("pingala", "curator") => {
                if is_culture {
                    365.0
                } else {
                    105.0
                }
            }

            // ---------------- Ibrahim (Ottoman Grand Vizier) ----------------
            ("ibrahim", "serasker") => {
                if is_conquest || at_major_war {
                    360.0
                } else {
                    230.0
                }
            }
            ("ibrahim", "head_falconer") => 270.0,
            ("ibrahim", "capou_agha") => 280.0,
            ("ibrahim", "khass_oda_bashi") => 250.0,
            ("ibrahim", "grand_vizier") => 320.0,

            _ => 100.0,
        }
    }

    /// Hook in `src/ai/advanced/policies.rs` (`preferred_governor_promotion`):
    /// select the highest-payoff legal promotion for `governor`.
    pub(super) fn board_valued_governor_promotion(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        governor: &str,
        available: &[Name],
    ) -> Option<String> {
        if !self.governor_promotions_read_board_payoffs || available.is_empty() {
            return None;
        }
        available
            .iter()
            .max_by(|a, b| {
                let sa = self.score_governor_promotion(g, pid, strategy, governor, a.as_str());
                let sb = self.score_governor_promotion(g, pid, strategy, governor, b.as_str());
                sa.partial_cmp(&sb)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.as_str().cmp(a.as_str()))
            })
            .map(|p| p.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gov_fixture() -> (Game, u32, u32, u32) {
        let mut g = Game::new_full(3, 24, 16, 43_019, 240, 0, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        // Grant plenty of Governor Titles via civics (10 title-granting civics).
        for civic in [
            "state_workforce",
            "early_empire",
            "defensive_tactics",
            "recorded_history",
            "guilds",
            "medieval_faires",
            "civil_engineering",
            "nationalism",
            "mass_media",
            "mobilization",
        ] {
            g.players[0].civics.insert(Name::new(civic));
        }
        let c1 = g.found_city_for(0, crate::hex::offset_to_axial(6, 8), None);
        let c2 = g.found_city_for(0, crate::hex::offset_to_axial(10, 8), None);
        g.players[2].is_minor = true;
        g.players[2].civ = "Geneva".to_string();
        g.players[0].met.insert(2);
        g.players[2].met.insert(0);
        let cs = g.found_city_for(2, crate::hex::offset_to_axial(16, 8), None);
        let cs_pos = g.cities[&cs].pos;
        g.players[0].explored.insert(cs_pos);
        g.board_written();
        (g, c1, c2, cs)
    }

    #[test]
    fn off_is_silent() {
        let (mut g, c1, _, _) = gov_fixture();
        g.apply(
            0,
            &Action::AppointGovernor {
                governor: crate::name!("magnus"),
                city: c1,
            },
        )
        .unwrap();
        g.apply(
            0,
            &Action::PromoteGovernor {
                governor: crate::name!("magnus"),
                promotion: crate::name!("surplus_logistics"),
            },
        )
        .unwrap();
        let available = g.available_governor_promotions(0, "magnus");

        let ai = AdvancedAi::new();
        assert!(!ai.governor_promotions_read_board_payoffs);
        assert!(!AdvancedAi::legacy().governor_promotions_read_board_payoffs);
        assert!(ai
            .board_valued_governor_promotion(&g, 0, GrandStrategy::Science, "magnus", &available)
            .is_none());
    }

    #[test]
    fn magnus_fast_tracks_vertical_integration_and_amani_fast_tracks_puppeteer() {
        let (mut g, c1, c2, cs) = gov_fixture();
        // Put Factories in c1 and c2 within 6 tiles of c1.
        for cid in [c1, c2] {
            let iz_pos = g.nbrs(g.cities[&cid].pos).into_iter().next().unwrap();
            if let Some(t) = g.map.tiles.get_mut(&iz_pos) {
                t.owner_city = Some(cid);
                t.district = Some(crate::name!("industrial_zone"));
            }
            let city = g.cities.get_mut(&cid).unwrap();
            if !city.owned_tiles.contains(&iz_pos) {
                city.owned_tiles.push(iz_pos);
            }
            city.districts
                .insert(crate::name!("industrial_zone"), iz_pos);
            city.buildings.push(crate::name!("workshop"));
            city.buildings.push(crate::name!("factory"));
        }
        g.apply(
            0,
            &Action::AppointGovernor {
                governor: crate::name!("magnus"),
                city: c1,
            },
        )
        .unwrap();
        g.apply(
            0,
            &Action::PromoteGovernor {
                governor: crate::name!("magnus"),
                promotion: crate::name!("surplus_logistics"),
            },
        )
        .unwrap();
        g.apply(
            0,
            &Action::PromoteGovernor {
                governor: crate::name!("magnus"),
                promotion: crate::name!("industrialist"),
            },
        )
        .unwrap();
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_governor_promotions_read_board_payoffs();
        // With gene off, static list buys `provision` before `vertical_integration`.
        let stock =
            AdvancedAi::new().preferred_governor_promotion(&g, 0, GrandStrategy::Science, "magnus");
        assert_eq!(stock.as_deref(), Some("provision"));
        // With gene on, Magnus immediately claims `vertical_integration` at title 3.
        let picked = ai.preferred_governor_promotion(&g, 0, GrandStrategy::Science, "magnus");
        assert_eq!(
            picked.as_deref(),
            Some("vertical_integration"),
            "Magnus should take vertical_integration immediately with 2 overlapping Factories"
        );

        // Amani at Geneva fast-tracks affluence -> foreign_investor -> puppeteer.
        g.apply(
            0,
            &Action::AppointGovernor {
                governor: crate::name!("amani"),
                city: cs,
            },
        )
        .unwrap();
        g.board_written();
        let amani_t1 = ai.preferred_governor_promotion(&g, 0, GrandStrategy::Science, "amani");
        assert_eq!(
            amani_t1.as_deref(),
            Some("affluence"),
            "Amani at a City-State should open with Affluence (+1 CS Luxury & path to Puppeteer)"
        );
        g.apply(
            0,
            &Action::PromoteGovernor {
                governor: crate::name!("amani"),
                promotion: crate::name!("affluence"),
            },
        )
        .unwrap();
        let amani_t2 = ai.preferred_governor_promotion(&g, 0, GrandStrategy::Science, "amani");
        assert_eq!(
            amani_t2.as_deref(),
            Some("foreign_investor"),
            "Amani should advance directly to Foreign Investor on the way to Puppeteer"
        );
        g.apply(
            0,
            &Action::PromoteGovernor {
                governor: crate::name!("amani"),
                promotion: crate::name!("foreign_investor"),
            },
        )
        .unwrap();
        let amani_t3 = ai.preferred_governor_promotion(&g, 0, GrandStrategy::Science, "amani");
        assert_eq!(
            amani_t3.as_deref(),
            Some("puppeteer"),
            "Amani should take Puppeteer in 3 titles instead of 5"
        );
    }

    #[test]
    fn liang_takes_water_works_in_housing_tight_city_and_ibrahim_promotes() {
        let (mut g, c1, _, _) = gov_fixture();
        // Give c1 an Aqueduct and tight Housing.
        let aq_pos = g.nbrs(g.cities[&c1].pos).into_iter().next().unwrap();
        if let Some(t) = g.map.tiles.get_mut(&aq_pos) {
            t.owner_city = Some(c1);
            t.district = Some(crate::name!("aqueduct"));
        }
        let city = g.cities.get_mut(&c1).unwrap();
        if !city.owned_tiles.contains(&aq_pos) {
            city.owned_tiles.push(aq_pos);
        }
        city.districts.insert(crate::name!("aqueduct"), aq_pos);
        city.pop = 8;
        g.apply(
            0,
            &Action::AppointGovernor {
                governor: crate::name!("liang"),
                city: c1,
            },
        )
        .unwrap();
        g.apply(
            0,
            &Action::PromoteGovernor {
                governor: crate::name!("liang"),
                promotion: crate::name!("aquaculture"),
            },
        )
        .unwrap();
        g.board_written();

        let mut ai = AdvancedAi::new();
        ai.enable_governor_promotions_read_board_payoffs();
        let liang_pick = ai.preferred_governor_promotion(&g, 0, GrandStrategy::Science, "liang");
        assert_eq!(
            liang_pick.as_deref(),
            Some("water_works"),
            "Liang should take Water Works (+2 Housing) ahead of Zoning/Reinforced Materials"
        );

        // Ottoman Ibrahim has a real promotion choice instead of None.
        g.players[0].civ = "Ottomans".to_string();
        g.apply(
            0,
            &Action::AppointGovernor {
                governor: crate::name!("ibrahim"),
                city: c1,
            },
        )
        .unwrap();
        g.board_written();
        assert!(AdvancedAi::new()
            .preferred_governor_promotion(&g, 0, GrandStrategy::Conquest, "ibrahim")
            .is_none());
        assert_eq!(
            ai.preferred_governor_promotion(&g, 0, GrandStrategy::Conquest, "ibrahim")
                .as_deref(),
            Some("serasker"),
            "Ottoman Ibrahim should promote to Serasker in Conquest"
        );
    }
}
