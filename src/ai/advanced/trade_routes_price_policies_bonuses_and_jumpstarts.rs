//! `trade-routes-price-policies-bonuses-and-jumpstarts`:
//! 1. When host `observed_route_options` are absent (standalone simulator and
//!    live fallback), credit the real engine trade-route bonuses omitted from
//!    `Game::trade_route_yields`: Democracy (`+4F/+4P`) & Wisselbanken
//!    (`+2F/+2P`) Allied/Suzerain yields, Collectivization/Isolationism domestic
//!    policies, Ecommerce/Trade Confederation/Market Economy international
//!    policies, Reform the Coinage (`+3 Gold` per dest specialty district),
//!    Kumasi (`+2 Cul/+1 Gold` per origin specialty district to City-States),
//!    Hunza, Venice, Great Zimbabwe, Torre de Belem, and University of Sankore.
//! 2. In both live and simulated games, add two genuine strategic premiums not
//!    present in raw route yields:
//!    - **Young / low-Production frontier city jumpstart**: domestic Food and
//!      Production sent from a small (`pop <= 5` or `< 10` base Prod) origin
//!      city doubles its early build speed and accelerates its first district.
//!    - **First-route Diplomatic Visibility (`+3 Combat Strength`)**: the first
//!      active trade route to an un-routed major rival raises `diplomatic_visibility`
//!      by `+1` (`src/game/visibility.rs`).
//!
//! Opt-in (`trade_routes_price_policies_bonuses_and_jumpstarts = false`), gated
//! on `self.plays_planning_rules()`.

use super::*;

impl AdvancedAi {
    /// Additional valuation for sending a trade route from `origin` to `dest`.
    /// Returns `0.0` when the gene is off or `!self.plays_planning_rules()`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn trade_route_policy_and_jumpstart_bonus(
        &self,
        g: &Game,
        pid: usize,
        origin: Option<u32>,
        dest: &crate::game::City,
        strategy: GrandStrategy,
        observed_present: bool,
        base_yields: Yields,
    ) -> f64 {
        if !self.trade_routes_price_policies_bonuses_and_jumpstarts
            || !self.plays_planning_rules()
            || pid >= g.players.len()
        {
            return 0.0;
        }

        let domestic = dest.owner == pid;
        let origin_city = origin.and_then(|cid| g.cities.get(&cid));
        let mut extra_yields = Yields::default();

        // Part 1: Real engine route multipliers missing from `Game::trade_route_yields`.
        // Skip when `observed_present` because Civ VI's host export already sums them.
        if !observed_present {
            let gov = g.gov_effects(pid);
            let partner = !domestic
                && (g.are_allied(pid, dest.owner) || g.suzerain_of(dest.owner) == Some(pid));

            if partner {
                extra_yields.food += gov.allied_suzerain_trade_food
                    + g.policy_effect(pid, crate::name!("allied_suzerain_trade_food"));
                extra_yields.production += gov.allied_suzerain_trade_production
                    + g.policy_effect(pid, crate::name!("allied_suzerain_trade_production"));
            }

            if domestic {
                extra_yields.food += g.policy_effect(pid, crate::name!("domestic_trade_food"));
                extra_yields.production +=
                    g.policy_effect(pid, crate::name!("domestic_trade_production"));
                extra_yields.gold += g.policy_effect(pid, crate::name!("domestic_trade_gold"));
                if let Some(oc) = origin_city {
                    let same_cont = g
                        .map
                        .get(oc.pos)
                        .and_then(|t| t.continent)
                        .zip(g.map.get(dest.pos).and_then(|t| t.continent))
                        .is_some_and(|(a, b)| a == b);
                    if same_cont {
                        extra_yields.food += g
                            .policy_effect(pid, crate::name!("domestic_same_continent_trade_food"));
                        extra_yields.production += g.policy_effect(
                            pid,
                            crate::name!("domestic_same_continent_trade_production"),
                        );
                    }
                }
            } else {
                extra_yields.gold += g.policy_effect(pid, crate::name!("international_trade_gold"));
                extra_yields.production +=
                    g.policy_effect(pid, crate::name!("international_trade_production"));
                extra_yields.culture +=
                    g.policy_effect(pid, crate::name!("international_trade_culture"));
                extra_yields.science +=
                    g.policy_effect(pid, crate::name!("international_trade_science"));

                let lux_gold = g.policy_effect(pid, crate::name!("international_luxury_gold"));
                let strat_gold = g.policy_effect(pid, crate::name!("international_strategic_gold"));
                let has_venice = self.owns_suzerain_named(g, pid, "Venice");
                let torre = origin_city
                    .is_some_and(|oc| oc.wonders.contains_key(&crate::name!("torre_de_belem")));
                if lux_gold > 0.0 || strat_gold > 0.0 || has_venice || torre {
                    let (mut lux_n, mut strat_n) = (0usize, 0usize);
                    for &pos in &dest.owned_tiles {
                        if let Some(res) = g.map.get(pos).and_then(|t| t.resource) {
                            if let Some(spec) = g.rules.resources.get(res) {
                                if spec.class == "luxury" {
                                    lux_n += 1;
                                } else if spec.class == "strategic" {
                                    strat_n += 1;
                                }
                            }
                        }
                    }
                    extra_yields.gold += lux_gold * lux_n as f64 + strat_gold * strat_n as f64;
                    if has_venice {
                        extra_yields.gold += lux_n as f64;
                    }
                    if torre {
                        extra_yields.gold += 2.0 * lux_n as f64;
                    }
                }

                // Reform the Coinage Golden Age: +3 Gold per dest specialty district.
                if matches!(g.players[pid].age.as_str(), "golden" | "heroic")
                    && g.players[pid].dedications.contains("reform_the_coinage")
                {
                    extra_yields.gold += 3.0 * g.city_specialty_district_count(dest) as f64;
                }

                // City-State destination bonuses (Raj + Kumasi).
                if g.players[dest.owner].is_city_state() {
                    extra_yields.gold +=
                        g.policy_effect(pid, crate::name!("city_state_route_gold"));
                    if self.owns_suzerain_named(g, pid, "Kumasi") {
                        if let Some(oc) = origin_city {
                            let spec_n = g.city_specialty_district_count(oc) as f64;
                            extra_yields.culture += 2.0 * spec_n;
                            extra_yields.gold += spec_n;
                        }
                    }
                }

                if dest
                    .wonders
                    .contains_key(&crate::name!("university_of_sankore"))
                {
                    extra_yields.science += 1.0;
                    extra_yields.gold += 1.0;
                }
            }

            // Distance gold (Hunza).
            if let Some(oc) = origin_city {
                if self.owns_suzerain_named(g, pid, "Hunza") {
                    extra_yields.gold += (g.wdist(oc.pos, dest.pos) / 5) as f64;
                }
                if oc.wonders.contains_key(&crate::name!("great_zimbabwe")) {
                    let bonus_n = oc
                        .owned_tiles
                        .iter()
                        .filter(|&&pos| g.wdist(oc.pos, pos) <= 3)
                        .filter(|&&pos| {
                            g.map
                                .get(pos)
                                .and_then(|t| t.resource)
                                .and_then(|r| g.rules.resources.get(r))
                                .is_some_and(|spec| spec.class == "bonus")
                        })
                        .count() as f64;
                    extra_yields.gold += 2.0 * bonus_n;
                }
            }
        }

        let mut bonus = self.yield_value(extra_yields, strategy);

        // Part 2: Frontier / young-city domestic jumpstart (applies on BOTH live and sim!).
        // Calibrated to `self.yield_value` scale (Food ~1.4, Prod ~2.0, Alliance +45.0).
        if domestic {
            if let Some(oc) = origin_city {
                let total_food = base_yields.food + extra_yields.food;
                let total_prod = base_yields.production + extra_yields.production;
                let origin_prod = g.city_yields(oc.id).production;
                if (oc.pop <= 5 || origin_prod < 10.0) && (total_prod > 0.0 || total_food > 0.0) {
                    let youth = if oc.pop <= 3 { 1.4 } else { 0.85 };
                    bonus += (total_prod * 2.5 + total_food * 1.5) * youth;
                }
            }
        }

        // Part 3: First-route Diplomatic Visibility (+1 Visibility = +3 Combat Strength).
        if !domestic && g.players[dest.owner].is_major() {
            let already_routed = g.routes.iter().any(|r| {
                r.owner == pid
                    && r.ends > g.turn
                    && g.cities.get(&r.dest).is_some_and(|c| c.owner == dest.owner)
            });
            if !already_routed {
                bonus += match strategy {
                    GrandStrategy::Conquest | GrandStrategy::Recovery => 14.0,
                    GrandStrategy::Diplomacy | GrandStrategy::Culture => 8.0,
                    _ => 6.0,
                };
            }
        }

        bonus
    }

    fn owns_suzerain_named(&self, g: &Game, pid: usize, name: &str) -> bool {
        g.players.iter().any(|m| {
            m.is_city_state() && m.alive && m.civ == name && g.suzerain_of(m.id) == Some(pid)
        })
    }
}

#[cfg(test)]
mod tests;
