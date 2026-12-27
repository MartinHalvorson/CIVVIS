//! `faith-buys-unlocked-buildings-and-districts`: spend surplus Faith on
//! unlocked Faith-purchasable buildings and districts across every victory
//! lane — Valletta Suzerainty (Walls, Flood Barriers, Granaries, Monuments,
//! Water Mills, Encampment buildings), Jesuit Education (Libraries,
//! Universities, Research Labs, Amphitheaters, Museums, Broadcast Centers),
//! Commercial Hub Faith unlocks (e.g. Mali Suguba), Worship buildings, and
//! Moksha's Divine Architect (1-turn Faith-bought Spaceports, Campuses,
//! Industrial Zones, Theater Squares, and more).
//!
//! **Why (general Civ VI tournament mastery + `advanced.rs:16127` audit).**
//! - `src/game/actions/shop/buildings.rs` and `districts.rs` already legally
//!   offer Faith purchases for Valletta Suzerainty (including 50%-discounted
//!   instant Walls at 40 Faith and flat-price Flood Barriers!), Jesuit
//!   Education, Suguba Commercial Hub buildings, and Moksha's Divine Architect
//!   districts.
//! - Yet `advanced_gold_spending` (`src/ai/advanced.rs:16127`) filters out
//!   every non-Gold purchase (`if currency != "gold" { continue; }`), leaving
//!   Valletta, Jesuit Education, and Divine Architect almost completely unused
//!   across non-Score lanes while empires bank 1,000–5,000 idle Faith.
//!
//! **The rule (100% Civ VI tournament-legal, all lanes).**
//! - Hooks via a zero-deletion call at the end of `advanced_gold_spending`.
//! - Evaluates every legal `Action::BuyBuilding { currency: "faith", .. }` and
//!   `Action::BuyDistrict { currency: "faith", .. }` priced through
//!   `g.purchase_quote(pid, &action)`.
//! - Respects every lane's Faith reserve (Religion founder reserve, Culture
//!   Cold War / Rock Band / National Park reserve, Counterweight / Inquisition
//!   reserves), with one emergency exception: instant Valletta Walls in an
//!   unwalled city that is currently threatened or recently attacked.
//! - Scores each candidate via `production_value` plus strategic tempo bonuses
//!   for instant Moksha Spaceports, emergency Valletta Walls, Flood Barriers,
//!   and core science/culture/production buildings, skipping items already
//!   half-built with Production.
//!
//! Opt-in (`Kind::OptIn`, off by default in both `AdvancedAi::new()` and
//! `AdvancedAi::legacy()`).

use super::*;

/// Maximum number of Faith building/district purchases executed in one turn.
const MAX_FAITH_PURCHASES_PER_TURN: usize = 3;

/// Minimum score floor so we never burn Faith on junk buildings.
const FAITH_PURCHASE_SCORE_FLOOR: f64 = 12.0;

impl AdvancedAi {
    /// Lane-aware Faith reserve matching `advanced_great_people`, so Faith
    /// building/district buys never starve Religion spreaders, Culture Rock
    /// Bands / Naturalists, or counterweight/inquisition defenses.
    fn faith_infrastructure_reserve(&self, g: &Game, pid: usize, strategy: GrandStrategy) -> f64 {
        let base = match strategy {
            GrandStrategy::Religion => 250.0,
            GrandStrategy::Culture if g.players[pid].civics.contains(&crate::name!("cold_war")) => {
                700.0
            }
            _ => 100.0,
        };
        base + self.culture_band_bank_for_people(g, pid)
            + self.counterweight_faith_reserve(g, pid)
            + self.inquisition_faith_reserve(g, pid)
            + self.counterweight_bank_held(g, pid)
    }

    /// Score and execute up to `MAX_FAITH_PURCHASES_PER_TURN` unlocked Faith
    /// building or district purchases (Valletta, Jesuit Education, Worship
    /// buildings, Suguba, Moksha Divine Architect). Returns `true` if at least
    /// one purchase succeeded. Exact no-op when the gene is off.
    pub(super) fn faith_buy_unlocked_buildings_and_districts(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.faith_buys_unlocked_buildings_and_districts
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return false;
        }
        let reserve = self.faith_infrastructure_reserve(g, pid, plan.strategy);
        let mut bought_any = false;

        for _ in 0..MAX_FAITH_PURCHASES_PER_TURN {
            let bank = g.players[pid].faith;
            let counts = self.counts(g, pid);
            let _memo = g.query_memo();
            let mut best: Option<(f64, String, Action)> = None;

            for action in g
                .legal_faith_building_purchases(pid)
                .into_iter()
                .chain(self.legal_purchase_actions(g, pid))
            {
                let (city, item, emergency_wall, bonus) = match &action {
                    Action::BuyBuilding {
                        city,
                        building,
                        currency,
                    } if currency == "faith" => {
                        let dig_wanted = self.dig_museum_bonus(g, pid, *building) > 0.0;
                        if self
                            .base
                            .buys_the_wrong_museum(g, pid, *city, *building, dig_wanted)
                        {
                            continue;
                        }
                        let item = Item::Building {
                            building: *building,
                        };
                        let city_ref = &g.cities[city];
                        let under_threat = plan.threatened_city == Some(*city)
                            || (city_ref.last_attacked > 0
                                && g.turn.saturating_sub(city_ref.last_attacked) <= 4);
                        let is_wall = g.rules.is_wall(*building);
                        let emergency =
                            is_wall && under_threat && g.city_max_wall_hp(city_ref) == 0;
                        let tempo_bonus = if emergency {
                            3_000.0
                        } else if *building == "flood_barrier" {
                            900.0
                        } else if matches!(
                            building.as_str(),
                            "research_lab"
                                | "university"
                                | "library"
                                | "broadcast_center"
                                | "art_museum"
                                | "archaeological_museum"
                                | "amphitheater"
                                | "granary"
                                | "monument"
                                | "water_mill"
                                | "military_academy"
                                | "armory"
                                | "barracks"
                                | "stable"
                        ) {
                            120.0
                        } else {
                            40.0
                        };
                        (*city, item, emergency, tempo_bonus)
                    }
                    Action::BuyDistrict {
                        city,
                        district,
                        pos,
                        currency,
                    } if currency == "faith" => {
                        let item = Item::District {
                            district: *district,
                            pos: *pos,
                        };
                        let family = g.district_family(*district);
                        let needs_first_spaceport = family == "spaceport"
                            && g.victory_conditions.science
                            && !g.cities.values().any(|c| {
                                c.owner == pid
                                    && g.city_has_district_family(c, crate::name!("spaceport"))
                            });
                        let tempo_bonus = if needs_first_spaceport {
                            30_000.0
                        } else if family == "spaceport" {
                            4_000.0
                        } else if matches!(
                            family.as_str(),
                            "campus" | "industrial_zone" | "theater_square" | "government_plaza"
                        ) {
                            240.0
                        } else {
                            120.0
                        };
                        (*city, item, false, tempo_bonus)
                    }
                    _ => continue,
                };

                let Some(price) = g.purchase_quote(pid, &action) else {
                    continue;
                };
                if !price.is_finite() || price <= 0.0 {
                    continue;
                }
                let needed_reserve = if emergency_wall { 0.0 } else { reserve };
                if bank + f64::EPSILON < needed_reserve + price {
                    continue;
                }

                // Do not spend Faith on an item already halfway built with Production
                // unless it is an emergency Valletta Wall under active siege.
                let cost = g.item_cost_for_city(pid, city, &item).max(1.0);
                let invested = g.item_invested_production(city, &item);
                if !emergency_wall && invested >= cost * 0.5 {
                    continue;
                }

                let prod_val = self.production_value(g, pid, city, &item, plan, &counts);
                if prod_val < 0.0 && !emergency_wall {
                    continue;
                }
                let raw_score = prod_val.max(0.0) + bonus;
                if raw_score < FAITH_PURCHASE_SCORE_FLOOR {
                    continue;
                }
                let efficiency = raw_score / price.max(25.0);
                let key = format!("{action:?}");
                if best.as_ref().is_none_or(|(best_eff, best_key, _)| {
                    efficiency > *best_eff || (efficiency == *best_eff && key < *best_key)
                }) {
                    best = Some((efficiency, key, action));
                }
            }
            drop(_memo);

            let Some((_, _, action)) = best else {
                break;
            };
            if g.apply(pid, &action).is_ok() {
                bought_any = true;
            } else {
                break;
            }
        }

        bought_any
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valletta_and_moksha_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 32, 22, 96_301, 250, 1, false);
        for id in g.units.keys().copied().collect::<Vec<_>>() {
            g.remove_unit(id);
        }
        g.turn = 90;
        for tile in g.map.tiles.values_mut() {
            tile.terrain = crate::name!("grassland");
            tile.feature = None;
            tile.hills = false;
            tile.resource = None;
            tile.improvement = None;
        }
        let center = crate::hex::offset_to_axial(10, 10);
        let cap = g.found_city_for(0, center, None);
        g.found_city_for(1, crate::hex::offset_to_axial(24, 10), None);
        g.cities.get_mut(&cap).unwrap().pop = 5;
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .retain(|b| *b == "palace");

        // Configure the spawned minor city-state as Valletta with seat 0 as Suzerain.
        let valletta_id = g
            .players
            .iter()
            .find(|p| p.is_city_state())
            .expect("spawned city-state")
            .id;
        g.players[valletta_id].civ = "Valletta".to_string();
        g.players[valletta_id].alive = true;
        if g.player_city_ids(valletta_id).is_empty() {
            g.found_city_for(valletta_id, crate::hex::offset_to_axial(18, 16), None);
        }
        g.players[0].met.insert(valletta_id);
        g.players[valletta_id].met.insert(0);
        g.players[0].envoys = vec![(valletta_id, 6)];

        g.players[0].techs.insert(crate::name!("pottery"));
        g.players[0].techs.insert(crate::name!("masonry"));
        g.players[0].techs.insert(crate::name!("writing"));
        g.players[0].gold = 0.0;
        g.players[0].gold_per_turn = 10.0;
        g.players[0].faith = 1_200.0;
        g.board_written();
        (g, cap)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().faith_buys_unlocked_buildings_and_districts);
        assert!(!AdvancedAi::legacy().faith_buys_unlocked_buildings_and_districts);
        let mut ai = AdvancedAi::new();
        ai.enable_faith_buys_unlocked_buildings_and_districts();
        assert!(ai.faith_buys_unlocked_buildings_and_districts);
        ai.disable_faith_buys_unlocked_buildings_and_districts();
        assert!(!ai.faith_buys_unlocked_buildings_and_districts);
    }

    #[test]
    fn valletta_suzerain_buys_granary_and_monument_with_faith() {
        let (mut g_off, cap) = valletta_and_moksha_fixture();
        let mut g_on = g_off.clone();

        let before_buildings = g_off.cities[&cap].buildings.len();
        let off = AdvancedAi::new();
        let plan_off = off.assess(&g_off, 0);
        assert!(!off.faith_buy_unlocked_buildings_and_districts(&mut g_off, 0, &plan_off));
        assert_eq!(g_off.cities[&cap].buildings.len(), before_buildings);

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_faith_buys_unlocked_buildings_and_districts();
        let plan_on = on.assess(&g_on, 0);
        let legal_faith = g_on.legal_faith_building_purchases(0);
        let reserve = on.faith_infrastructure_reserve(&g_on, 0, plan_on.strategy);
        assert!(
            on.faith_buy_unlocked_buildings_and_districts(&mut g_on, 0, &plan_on),
            "on: Valletta Suzerain spends surplus Faith on unlocked City Center buildings (legal={legal_faith:?}, reserve={reserve:.1}, faith={:.1}, strat={:?})",
            g_on.players[0].faith,
            plan_on.strategy
        );
        assert!(
            g_on.cities[&cap].buildings.len() > before_buildings && g_on.players[0].faith < 1_200.0,
            "on: city gained Faith-bought building(s): {:?}, faith left {:.0}",
            g_on.cities[&cap].buildings,
            g_on.players[0].faith
        );
    }

    #[test]
    fn moksha_divine_architect_buys_spaceport_with_faith() {
        let (mut g, cap) = valletta_and_moksha_fixture();
        g.turn = 180;
        g.players[0].techs.insert(crate::name!("rocketry"));
        g.cities.get_mut(&cap).unwrap().pop = 10;
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("granary"));
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("monument"));
        g.cities
            .get_mut(&cap)
            .unwrap()
            .buildings
            .push(crate::name!("walls"));
        g.players[0].faith = 6_000.0;
        g.players[0].governor_roster.insert(
            "moksha".to_string(),
            crate::game::GovernorState {
                city: Some(cap),
                assigned_turn: 160,
                disabled_until: 0,
                promotions: std::collections::BTreeSet::from(["divine_architect".to_string()]),
            },
        );
        g.board_written();

        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_faith_buys_unlocked_buildings_and_districts();
        let plan = ai.assess(&g, 0);
        assert!(
            ai.faith_buy_unlocked_buildings_and_districts(&mut g, 0, &plan),
            "on: Moksha Divine Architect Faith-buys Spaceport"
        );
        assert!(
            g.city_has_district_family(&g.cities[&cap], crate::name!("spaceport")),
            "on: capital immediately holds a Faith-bought Spaceport"
        );
    }
}
