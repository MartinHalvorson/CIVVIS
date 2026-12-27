//! `monumentality-faith-buys-civilians`: during a Golden or Heroic Age with
//! the `monumentality` Dedication active, spend surplus Faith (and peacetime
//! 30%-discounted Gold) to buy Settlers, Traders, and 4-move Builders
//! (`Action::Buy { currency: "faith" | "gold" }`).
//!
//! Why: The game engine (`src/game/actions.rs::monumentality_purchase`) fully
//! implements Monumentality Faith purchasing for `settler`, `builder`,
//! `trader`, and `archaeologist`, plus the 30% Faith/Gold discount on
//! Settlers and Builders and +2 Builder movement — yet `src/ai/` never buys
//! civilians with Faith during Monumentality. Converting banked Faith into
//! 30%-discounted Settlers (preferring Magnus `provision` cities for zero
//! population loss) and 4-move Builders (preferring Liang cities for +1
//! charge) accelerates city count and tile development across every victory
//! lane without consuming city Production.

use super::*;

const MAX_FAITH_BUYS_PER_TURN: usize = 2;

fn has_governor_established(
    g: &Game,
    pid: usize,
    cid: u32,
    governor: &str,
    promotion: Option<&str>,
) -> bool {
    g.players[pid].governors.get(governor).is_some_and(|state| {
        state.city == Some(cid)
            && state.disabled_until <= g.turn
            && promotion.is_none_or(|p| state.promotions.contains(p))
    })
}

fn city_is_safe_for_civilian_buy(g: &Game, pid: usize, cid: u32, plan: &StrategicPlan) -> bool {
    let Some(city) = g.cities.get(&cid) else {
        return false;
    };
    if city.owner != pid
        || plan.threatened_city == Some(cid)
        || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
    {
        return false;
    }
    // Civilians cannot stack on another friendly civilian occupying the city.
    !g.unit_ids_at(city.pos)
        .iter()
        .any(|id| g.units[id].owner == pid && g.rules.units[g.units[id].kind].class != "military")
}

fn unimproved_workable_tiles_in_city(g: &Game, cid: u32) -> usize {
    let Some(city) = g.cities.get(&cid) else {
        return 0;
    };
    city.owned_tiles
        .iter()
        .filter(|&&pos| {
            pos != city.pos
                && g.wdist(city.pos, pos) <= 3
                && g.map.get(pos).is_some_and(|tile| {
                    !g.rules.is_water(tile)
                        && tile.terrain != "mountain"
                        && tile.district.is_none()
                        && (tile.improvement.is_none() || tile.pillaged)
                })
        })
        .count()
}

impl AdvancedAi {
    fn monumentality_active(g: &Game, pid: usize) -> bool {
        matches!(g.players[pid].age.as_str(), "golden" | "heroic")
            && g.players[pid].dedications.contains("monumentality")
    }

    fn monumentality_faith_reserve(&self, g: &Game, pid: usize, plan: &StrategicPlan) -> f64 {
        let mut reserve = self.culture_band_bank(g, pid);
        let religious_seat = plan.strategy == GrandStrategy::Religion
            || self.active_victory_target(g) == Some(VictoryTarget::Religion);
        if religious_seat && g.players[pid].religion.is_some() {
            reserve = reserve.max(140.0);
        }
        reserve
    }

    fn try_buy_monumentality_settler(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        currency: &str,
        budget: f64,
    ) -> bool {
        if budget <= 0.0
            || plan.threatened_city.is_some()
            || g.policy_effect(pid, crate::name!("no_settling")) > 0.0
        {
            return false;
        }
        let cids = g.player_city_ids(pid);
        let n_cities = cids.len();
        let settlers_alive = g
            .units
            .values()
            .filter(|u| u.owner == pid && u.kind == "settler")
            .count();
        let settlers_queued = cids
            .iter()
            .filter(|cid| {
                g.cities[cid]
                    .queue
                    .iter()
                    .any(|item| matches!(item, Item::Unit { unit } if *unit == "settler"))
            })
            .count();
        let cap = plan.desired_cities.max(6);
        if n_cities + settlers_alive + settlers_queued >= cap {
            return false;
        }

        let item = Item::Unit {
            unit: crate::name!("settler"),
        };
        let mut best: Option<(u8, i32, i64, u32)> = None;
        for cid in cids {
            if !city_is_safe_for_civilian_buy(g, pid, cid, plan)
                || g.purchase_is_blocked(cid, &item)
            {
                continue;
            }
            let city = &g.cities[&cid];
            let has_provision = has_governor_established(g, pid, cid, "magnus", Some("provision"));
            if !has_provision && city.pop < if n_cities <= 3 { 2 } else { 3 } {
                continue;
            }
            let Some(price) = g
                .unit_purchase_cost(pid, cid, "settler", currency)
                .filter(|p| *p <= budget + 1e-9)
            else {
                continue;
            };
            let has_ancestral_hall = city.buildings.contains(&crate::name!("ancestral_hall"));
            let tier = if has_provision {
                0
            } else if has_ancestral_hall {
                1
            } else {
                2
            };
            let key = (tier, -city.pop, (price * 100.0).round() as i64, cid);
            if best.is_none_or(|old| key < old) {
                best = Some(key);
            }
        }
        let Some((_, _, _, cid)) = best else {
            return false;
        };
        g.apply(
            pid,
            &Action::Buy {
                city: cid,
                unit: crate::name!("settler"),
                formation: 0,
                currency: currency.to_string(),
            },
        )
        .is_ok()
    }

    fn try_buy_monumentality_trader(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        budget: f64,
    ) -> bool {
        if budget <= 0.0 || plan.threatened_city.is_some() {
            return false;
        }
        let capacity = g.trade_capacity(pid);
        let afield = g
            .units
            .values()
            .filter(|u| u.owner == pid && u.kind == "trader")
            .count() as i64;
        let queued = g
            .cities
            .values()
            .filter(|c| {
                c.owner == pid
                    && c.queue
                        .iter()
                        .any(|item| matches!(item, Item::Unit { unit } if *unit == "trader"))
            })
            .count() as i64;
        if capacity - g.active_routes(pid) - afield - queued <= 0 {
            return false;
        }

        let item = Item::Unit {
            unit: crate::name!("trader"),
        };
        let mut best: Option<(i64, u32)> = None;
        for cid in g.player_city_ids(pid) {
            if !city_is_safe_for_civilian_buy(g, pid, cid, plan)
                || g.purchase_is_blocked(cid, &item)
            {
                continue;
            }
            let Some(price) = g
                .unit_purchase_cost(pid, cid, "trader", "faith")
                .filter(|p| *p <= budget + 1e-9)
            else {
                continue;
            };
            let key = ((price * 100.0).round() as i64, cid);
            if best.is_none_or(|old| key < old) {
                best = Some(key);
            }
        }
        let Some((_, cid)) = best else {
            return false;
        };
        g.apply(
            pid,
            &Action::Buy {
                city: cid,
                unit: crate::name!("trader"),
                formation: 0,
                currency: "faith".to_string(),
            },
        )
        .is_ok()
    }

    fn try_buy_monumentality_builder(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        currency: &str,
        budget: f64,
    ) -> bool {
        if budget <= 0.0 {
            return false;
        }
        let cids = g.player_city_ids(pid);
        let n_cities = cids.len();
        let unimproved_total: usize = cids
            .iter()
            .map(|&cid| unimproved_workable_tiles_in_city(g, cid))
            .sum();
        if unimproved_total == 0 {
            return false;
        }
        let builders_alive = g
            .units
            .values()
            .filter(|u| u.owner == pid && u.kind == "builder")
            .count();
        let builders_queued = cids
            .iter()
            .filter(|cid| {
                g.cities[cid]
                    .queue
                    .iter()
                    .any(|item| matches!(item, Item::Unit { unit } if *unit == "builder"))
            })
            .count();
        let desired_builders = unimproved_total.div_ceil(3).clamp(1, n_cities.min(6));
        if builders_alive + builders_queued >= desired_builders {
            return false;
        }

        let item = Item::Unit {
            unit: crate::name!("builder"),
        };
        let mut best: Option<(u8, std::cmp::Reverse<usize>, i64, u32)> = None;
        for cid in cids {
            if !city_is_safe_for_civilian_buy(g, pid, cid, plan)
                || g.purchase_is_blocked(cid, &item)
            {
                continue;
            }
            let Some(price) = g
                .unit_purchase_cost(pid, cid, "builder", currency)
                .filter(|p| *p <= budget + 1e-9)
            else {
                continue;
            };
            let has_liang = has_governor_established(g, pid, cid, "liang", None);
            let local_unimproved = unimproved_workable_tiles_in_city(g, cid);
            let key = (
                if has_liang { 0 } else { 1 },
                std::cmp::Reverse(local_unimproved),
                (price * 100.0).round() as i64,
                cid,
            );
            if best.is_none_or(|old| key < old) {
                best = Some(key);
            }
        }
        let Some((_, _, _, cid)) = best else {
            return false;
        };
        g.apply(
            pid,
            &Action::Buy {
                city: cid,
                unit: crate::name!("builder"),
                formation: 0,
                currency: currency.to_string(),
            },
        )
        .is_ok()
    }

    /// Spend surplus Faith (and peacetime 30%-discounted Gold) on Settlers,
    /// Traders, and 4-move Builders while Monumentality Golden Age is active.
    /// Exact no-op while `monumentality_faith_buys_civilians` is off.
    pub(super) fn monumentality_faith_buy_civilians(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> usize {
        if !self.monumentality_faith_buys_civilians
            || !self.plays_planning_rules()
            || !Self::monumentality_active(g, pid)
        {
            return 0;
        }
        let mut bought = 0usize;
        let faith_reserve = self.monumentality_faith_reserve(g, pid, plan);
        for _ in 0..MAX_FAITH_BUYS_PER_TURN {
            let faith_budget = g.players[pid].faith - faith_reserve;
            if faith_budget <= 0.0 {
                break;
            }
            let did = self.try_buy_monumentality_settler(g, pid, plan, "faith", faith_budget)
                || self.try_buy_monumentality_trader(g, pid, plan, faith_budget)
                || self.try_buy_monumentality_builder(g, pid, plan, "faith", faith_budget);
            if !did {
                break;
            }
            bought += 1;
        }

        // Also capture the 30% Monumentality Gold discount on one needed
        // Settler or 4-move Builder at peace when treasury is well above
        // upkeep & defense reserves.
        if !g.at_war_with_a_major(pid) && plan.threatened_city.is_none() {
            let n_cities = g.player_city_ids(pid).len() as f64;
            let gold_reserve = (200.0 + n_cities * 30.0).max(
                self.purchase_upkeep_floor(g, pid, 0.0)
                    + self.watched_capital_defender_reserve(g, pid),
            );
            let gold_budget = g.players[pid].gold - gold_reserve;
            if gold_budget > 0.0
                && (self.try_buy_monumentality_settler(g, pid, plan, "gold", gold_budget)
                    || self.try_buy_monumentality_builder(g, pid, plan, "gold", gold_budget))
            {
                bought += 1;
            }
        }
        bought
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monumentality_fixture() -> (Game, u32) {
        let mut g = Game::new_full(2, 24, 16, 42_941, 200, 0, false);
        g.turn = 55;
        let cap = g.player_city_ids(0)[0];
        let cap_pos = g.cities[&cap].pos;
        g.cities.get_mut(&cap).unwrap().pop = 5;
        g.players[0].age = "golden".to_string();
        g.players[0].dedications.insert("monumentality".to_string());
        g.players[0].faith = 450.0;
        g.players[0].gold = 50.0;
        // Clear any pre-existing friendly civilian standing on cap_pos.
        let stale: Vec<u32> = g
            .units
            .values()
            .filter(|u| {
                u.owner == 0 && u.pos == cap_pos && g.rules.units[u.kind].class != "military"
            })
            .map(|u| u.id)
            .collect();
        for id in stale {
            g.remove_unit(id);
        }
        g.board_written();
        (g, cap)
    }

    #[test]
    fn opt_in_off_by_default_in_new_and_legacy() {
        assert!(!AdvancedAi::new().monumentality_faith_buys_civilians);
        assert!(!AdvancedAi::legacy().monumentality_faith_buys_civilians);
        let mut ai = AdvancedAi::new();
        ai.enable_monumentality_faith_buys_civilians();
        assert!(ai.monumentality_faith_buys_civilians);
        ai.disable_monumentality_faith_buys_civilians();
        assert!(!ai.monumentality_faith_buys_civilians);
    }

    #[test]
    fn monumentality_golden_age_buys_settler_with_faith_and_prefers_magnus_provision() {
        let (mut g_off, cap) = monumentality_fixture();
        // Add a second pop-5 city holding Magnus with Provision so the buyer
        // chooses it over the capital for zero pop loss.
        let cap_pos = g_off.cities[&cap].pos;
        let second_pos = g_off
            .map
            .tiles
            .iter()
            .find_map(|(&pos, tile)| {
                (!g_off.rules.is_water(tile)
                    && tile.terrain != "mountain"
                    && g_off.wdist(cap_pos, pos) >= 4
                    && g_off.wdist(cap_pos, pos) <= 6)
                    .then_some(pos)
            })
            .expect("second city site");
        let second = g_off
            .found_city_for(0, second_pos, None)
            .expect("founded second city");
        g_off.cities.get_mut(&second).unwrap().pop = 4;
        g_off.players[0].governors.insert(
            "magnus".to_string(),
            crate::game::GovernorState {
                city: Some(second),
                assigned_turn: 40,
                disabled_until: 0,
                promotions: ["provision".to_string()].into_iter().collect(),
            },
        );
        g_off.board_written();
        let mut g_on = g_off.clone();

        let off = AdvancedAi::targeting(VictoryTarget::Science);
        let plan_off = off.assess(&g_off, 0);
        assert_eq!(
            off.monumentality_faith_buy_civilians(&mut g_off, 0, &plan_off),
            0
        );
        assert_eq!(g_off.players[0].faith, 450.0);

        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_monumentality_faith_buys_civilians();
        let plan_on = on.assess(&g_on, 0);
        let bought = on.monumentality_faith_buy_civilians(&mut g_on, 0, &plan_on);
        assert!(
            bought >= 1,
            "on: Monumentality spends Faith on Settler/Builder"
        );
        assert!(
            g_on.units
                .values()
                .any(|u| u.owner == 0 && u.kind == "settler" && u.pos == second_pos),
            "on: Settler was Faith-bought in the Magnus Provision city"
        );
        assert!(g_on.players[0].faith < 450.0);
    }

    #[test]
    fn normal_age_with_monumentality_does_not_buy_with_faith() {
        let (mut g, _) = monumentality_fixture();
        g.players[0].age = "normal".to_string();
        g.board_written();
        let mut on = AdvancedAi::targeting(VictoryTarget::Science);
        on.enable_monumentality_faith_buys_civilians();
        let plan = on.assess(&g, 0);
        assert_eq!(
            on.monumentality_faith_buy_civilians(&mut g, 0, &plan),
            0,
            "Normal Age Monumentality does not unlock Faith civilian buys"
        );
    }
}
