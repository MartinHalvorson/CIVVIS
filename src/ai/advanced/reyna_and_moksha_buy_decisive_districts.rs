//! `reyna-and-moksha-buy-decisive-districts`: when Reyna (`contractor`) or
//! Moksha (`divine_architect`) enables district purchases with Gold or Faith,
//! buy decisive Spaceports, regional Amenity hubs, or victory-lane core
//! districts immediately out of safe surplus before routine spending drains
//! the treasury.
//!
//! **Why.** Buying a Spaceport in 1 turn with Reyna or Moksha saves 20-35
//! turns of construction in a Science race, and instant-buying an
//! Entertainment Complex / Water Park or core victory district turns surplus
//! late-game Gold/Faith directly into win tempo. Previously, `Action::BuyDistrict`
//! only competed inside generic `advanced_gold_spending` (after units and
//! buildings) and never ran for Faith purchases outside `score_sprint_buys`.
//!
//! **What the gene does.** Outside Recovery or a held civilian treasury, scans
//! legal `Action::BuyDistrict` options in safe cities (zero invested
//! production, not threatened or recently attacked) affordable above safe
//! Gold/Faith floors, and buys the highest-priority district:
//! 1. Spaceport (priority 1000)
//! 2. Entertainment Complex / Water Park in a sub-Ecstatic city (priority 500)
//! 3. Victory-lane core district (Campus, Theater Square, Holy Site,
//!    Commercial Hub, Harbor, Industrial Zone; priority 300)
//! Exact no-op while the gene is off.

use super::*;

const BUY_DISTRICT_ATTACK_MEMORY: u32 = 4;
const BUY_DISTRICT_GOLD_RESERVE: f64 = 160.0;
const BUY_DISTRICT_FAITH_RESERVE_COMMITTED: f64 = 600.0;
const BUY_DISTRICT_FAITH_RESERVE_OTHER: f64 = 150.0;

impl AdvancedAi {
    fn decisive_district_priority(&self, g: &Game, cid: u32, family: Name) -> Option<u32> {
        let target = self.active_victory_target(g);
        match family.as_str() {
            "spaceport" => Some(1000),
            "entertainment_complex" | "water_park" => {
                (g.city_amenity_surplus(&g.cities[&cid]) < 5).then_some(500)
            }
            "campus" => Some(if target == Some(VictoryTarget::Science) {
                350
            } else {
                260
            }),
            "theater_square" => Some(if target == Some(VictoryTarget::Culture) {
                350
            } else {
                260
            }),
            "holy_site" => (target == Some(VictoryTarget::Religion)).then_some(350),
            "industrial_zone" | "commercial_hub" | "harbor" => Some(280),
            _ => None,
        }
    }

    /// `reyna-and-moksha-buy-decisive-districts`: instant-buy one high-priority
    /// district via Reyna (`contractor`, Gold) or Moksha (`divine_architect`,
    /// Faith) from safe treasury surplus. Exact no-op while off.
    pub(super) fn buy_decisive_governor_district(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.reyna_and_moksha_buy_decisive_districts
            || self.base.minor
            || self.base.barb
            || self.base.civil_purchases_held
            || matches!(plan.strategy, GrandStrategy::Recovery)
        {
            return false;
        }
        let has_buyer = g.players[pid].governor_roster.values().any(|state| {
            state
                .promotions
                .iter()
                .any(|p| p == "contractor" || p == "divine_architect")
        });
        if !has_buyer {
            return false;
        }

        let gold_floor = self.purchase_upkeep_floor(g, pid, 0.0) + BUY_DISTRICT_GOLD_RESERVE;
        let faith_floor = match self.active_victory_target(g) {
            Some(VictoryTarget::Religion | VictoryTarget::Culture) => {
                BUY_DISTRICT_FAITH_RESERVE_COMMITTED
            }
            _ => BUY_DISTRICT_FAITH_RESERVE_OTHER,
        };

        let mut best: Option<(u32, f64, u32, Name, String, Action)> = None;
        for action in g.legal_purchase_actions(pid) {
            let Action::BuyDistrict {
                city,
                district,
                pos,
                ref currency,
            } = action
            else {
                continue;
            };
            if plan.threatened_city == Some(city) {
                continue;
            }
            let c = &g.cities[&city];
            if c.last_attacked > 0
                && g.turn.saturating_sub(c.last_attacked) <= BUY_DISTRICT_ATTACK_MEMORY
            {
                continue;
            }
            let item = Item::District { district, pos };
            if g.item_invested_production(city, &item) > f64::EPSILON {
                continue;
            }
            let family = g.district_family(district);
            let Some(priority) = self.decisive_district_priority(g, city, family) else {
                continue;
            };
            let Some(price) = g.purchase_quote(pid, &action) else {
                continue;
            };
            if !price.is_finite() || price <= 0.0 {
                continue;
            }
            let affordable = match currency.as_str() {
                "gold" => {
                    g.players[pid].gold_per_turn >= 0.0
                        && g.players[pid].gold + f64::EPSILON >= price + gold_floor
                }
                "faith" => g.players[pid].faith + f64::EPSILON >= price + faith_floor,
                _ => false,
            };
            if !affordable {
                continue;
            }
            let curr = currency.clone();
            let replace = best.as_ref().is_none_or(|(bp, bprice, bc, bd, _, _)| {
                priority > *bp
                    || (priority == *bp
                        && (price + f64::EPSILON < *bprice
                            || ((price - *bprice).abs() <= f64::EPSILON
                                && (city, district.as_str()) < (*bc, bd.as_str()))))
            });
            if replace {
                best = Some((priority, price, city, district, curr, action));
            }
        }

        let Some((_, price, city, district, currency, action)) = best else {
            return false;
        };
        if g.apply(pid, &action).is_ok() {
            think!(self.journal(), Economy, Decision,
                "{} instant-buys {} with {price:.0} {currency} via Governor promotion",
                g.cities[&city].name, district;
                "reyna-and-moksha-buy-decisive-districts: converts surplus Gold/Faith into instant district tempo");
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::*;

    #[test]
    fn off_by_default_in_both_controllers() {
        opt_in_off_in_both_controllers("reyna-and-moksha-buy-decisive-districts", |ai| {
            ai.reyna_and_moksha_buy_decisive_districts
        });
    }

    #[test]
    fn ranks_spaceport_ahead_of_amenity_hub_and_core_districts() {
        let mut g = Game::new_full(2, 40, 24, 483_196, 250, 0, false);
        let c1 = g.found_city_for(0, (8, 12), None);
        std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments).clear();
        let modeled = g.city_amenity_surplus(&g.cities[&c1]);
        std::sync::Arc::make_mut(&mut g.observed_city_amenity_adjustments).insert(c1, 1 - modeled);
        g.board_written();

        let mut ai = AdvancedAi::targeting(VictoryTarget::Science);
        ai.enable_reyna_and_moksha_buy_decisive_districts();
        let sp = ai
            .decisive_district_priority(&g, c1, crate::name!("spaceport"))
            .unwrap();
        let ec = ai
            .decisive_district_priority(&g, c1, crate::name!("entertainment_complex"))
            .unwrap();
        let cmp = ai
            .decisive_district_priority(&g, c1, crate::name!("campus"))
            .unwrap();
        assert!(sp > ec && ec > cmp);
    }
}
