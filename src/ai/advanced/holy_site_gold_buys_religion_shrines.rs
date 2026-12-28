//! `holy-site-gold-buys-religion-shrines`: Religion seats buy Shrines (and
//! Temples once founded) with surplus Gold in safe cities with standing Holy
//! Sites, and claim them on idle safe queues without waiting for passive
//! conversion.
//!
//! **Why (Series 3 forensics).** Live Religion seats trailed benchmark t75
//! Faith (13 vs 38) with second Shrines delayed 20-30 turns behind Settlers,
//! Archers, and Walls. Culture seats already Gold-buy Shrines
//! (`culture-gold-buys-the-shrines`), whereas Religion seats only attempted
//! Faith-buying them (unavailable without Jesuit Education / Valletta) and
//! skipped cities that had not passively converted yet. Gold-buying Shrines
//! accelerates Faith income immediately without delaying Settlers, Walls, or
//! defenders and without spending Faith needed for Missionaries and Apostles.
//!
//! **What the gene does.** On `VictoryTarget::Religion` outside Recovery:
//! 1. During the Gold purchase pass (when `civil_purchases_held` is false and
//!    `gold_per_turn >= 0.0`), buys the cheapest Shrine (priority 0) or Temple
//!    (priority 1, once religion is founded) in a safe city with a standing
//!    Holy Site whenever Gold clears `purchase_upkeep_floor + 90`.
//! 2. During `claim_idle_queues`, claims a safe idle city's missing Shrine
//!    (<= 10 turns) or Temple (<= 12 turns, once founded) on a standing Holy
//!    Site regardless of whether passive conversion has landed yet.
//! Exact no-op while the gene is off.

use super::*;

const RELIGION_SHRINE_ATTACK_MEMORY: u32 = 4;
const RELIGION_SHRINE_GOLD_RESERVE: f64 = 90.0;
const RELIGION_SHRINE_IDLE_MAX_TURNS: f64 = 10.0;
const RELIGION_TEMPLE_IDLE_MAX_TURNS: f64 = 12.0;

impl AdvancedAi {
    fn religion_shrine_target_active(&self, g: &Game, plan: &StrategicPlan) -> bool {
        self.holy_site_gold_buys_religion_shrines
            && !self.base.minor
            && !self.base.barb
            && !matches!(plan.strategy, GrandStrategy::Recovery)
            && self.active_victory_target(g) == Some(VictoryTarget::Religion)
    }

    fn religion_shrine_city_safe(g: &Game, cid: u32, plan: &StrategicPlan) -> bool {
        let city = &g.cities[&cid];
        plan.threatened_city != Some(cid)
            && (city.last_attacked == 0
                || g.turn.saturating_sub(city.last_attacked) > RELIGION_SHRINE_ATTACK_MEMORY)
    }

    fn next_holy_site_building(g: &Game, pid: usize, cid: u32) -> Option<(u8, Name)> {
        let city = &g.cities[&cid];
        if !g.city_has_district_family(city, crate::name!("holy_site")) {
            return None;
        }
        if let Some(Item::Building { building }) = BasicAi::civ_building(g, pid, cid, "shrine") {
            return Some((0, building));
        }
        if g.players[pid].religion.is_some() {
            if let Some(Item::Building { building }) = BasicAi::civ_building(g, pid, cid, "temple")
            {
                return Some((1, building));
            }
        }
        None
    }

    /// `holy-site-gold-buys-religion-shrines`: buy one Shrine or Temple with
    /// surplus Gold in a safe Holy Site city. Exact no-op while off.
    pub(super) fn buy_religion_shrine_with_gold(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if self.base.civil_purchases_held
            || !self.religion_shrine_target_active(g, plan)
            || g.players[pid].gold_per_turn < 0.0
        {
            return false;
        }
        let floor = self.purchase_upkeep_floor(g, pid, 0.0) + RELIGION_SHRINE_GOLD_RESERVE;
        let gold = g.players[pid].gold;

        let mut best: Option<(u8, f64, u32, Name)> = None;
        for cid in g.player_city_ids(pid) {
            if !Self::religion_shrine_city_safe(g, cid, plan) {
                continue;
            }
            let Some((priority, building)) = Self::next_holy_site_building(g, pid, cid) else {
                continue;
            };
            let Some(price) = g.building_gold_purchase_cost(pid, cid, &building) else {
                continue;
            };
            if !price.is_finite() || price <= 0.0 || gold + f64::EPSILON < price + floor {
                continue;
            }
            let replace = best.as_ref().is_none_or(|(bp, bprice, bc, _)| {
                priority < *bp
                    || (priority == *bp && price.total_cmp(bprice).then(cid.cmp(bc)).is_lt())
            });
            if replace {
                best = Some((priority, price, cid, building));
            }
        }

        let Some((_, price, city, building)) = best else {
            return false;
        };
        if g.apply(
            pid,
            &Action::BuyBuilding {
                city,
                building,
                currency: "gold".to_string(),
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Faith, Decision,
            "{} buys {} with Gold ({price:.0} Gold) for Religion Faith tempo",
            g.cities[&city].name, building;
            "holy-site-gold-buys-religion-shrines: accelerates Shrine/Temple Faith without delaying units or spending Faith");
        true
    }

    /// `holy-site-gold-buys-religion-shrines`: idle-queue fallback claiming a
    /// safe Holy Site city's missing Shrine or Temple even before passive
    /// conversion lands. Exact no-op while off.
    pub(super) fn claim_religion_shrine_building(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.religion_shrine_target_active(g, plan) {
            return;
        }
        let memo = g.query_memo();
        let mut best: Option<(u8, f64, u32, Name)> = None;
        for cid in g.player_city_ids(pid) {
            if !g.cities[&cid].queue.is_empty() || !Self::religion_shrine_city_safe(g, cid, plan) {
                continue;
            }
            let Some((priority, building)) = Self::next_holy_site_building(g, pid, cid) else {
                continue;
            };
            let item = Item::Building { building };
            if !g.can_produce(pid, cid, &item) {
                continue;
            }
            let prod = g.city_yields(cid).production.max(1.0);
            let turns = g.item_remaining_cost_for_city(pid, cid, &item) / prod;
            let cap = if priority == 0 {
                RELIGION_SHRINE_IDLE_MAX_TURNS
            } else {
                RELIGION_TEMPLE_IDLE_MAX_TURNS
            };
            if turns > cap {
                continue;
            }
            let replace = best.as_ref().is_none_or(|(bp, bt, bc, _)| {
                priority < *bp || (priority == *bp && turns.total_cmp(bt).then(cid.cmp(bc)).is_lt())
            });
            if replace {
                best = Some((priority, turns, cid, building));
            }
        }
        drop(memo);

        let Some((_, turns, city, building)) = best else {
            return;
        };
        if g.apply(
            pid,
            &Action::Produce {
                city,
                item: Item::Building { building },
            },
        )
        .is_ok()
        {
            think!(self.journal(), Faith, Decision,
                "{} claims {} ({turns:.0} turns) on its standing Holy Site",
                g.cities[&city].name, building;
                "holy-site-gold-buys-religion-shrines: builds Shrine/Temple on idle queue even before passive conversion");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::opt_in_off_in_both_controllers;
    use super::super::VictoryTarget;
    use super::*;
    use crate::game::install_test_district;

    #[test]
    fn off_by_default_in_both_controllers() {
        opt_in_off_in_both_controllers("holy-site-gold-buys-religion-shrines");
    }

    #[test]
    fn gold_buys_shrine_in_unconverted_second_city_and_skips_other_lanes() {
        let mut g = Game::new_full(2, 40, 24, 483_196, 250, 0, false);
        let _c1 = g.found_city_for(0, (8, 12), None);
        let c2 = g.found_city_for(0, (12, 12), None);
        g.players[0].techs.insert(crate::name!("astrology"));
        g.players[0].gold = 600.0;
        g.players[0].gold_per_turn = 25.0;
        install_test_district(&mut g, c2, "holy_site");
        g.board_written();

        let plan = StrategicPlan {
            strategy: GrandStrategy::Religion,
            target_player: None,
            target_city: None,
            threatened_city: None,
            desired_cities: 4,
            assessed_turn: g.turn,
        };
        let mut sci = AdvancedAi::new(0);
        sci.enable_holy_site_gold_buys_religion_shrines();
        sci.set_victory_target(Some(VictoryTarget::Science));
        assert!(!sci.buy_religion_shrine_with_gold(&mut g, 0, &plan));

        let mut rel = AdvancedAi::new(0);
        rel.enable_holy_site_gold_buys_religion_shrines();
        rel.set_victory_target(Some(VictoryTarget::Religion));
        assert!(rel.buy_religion_shrine_with_gold(&mut g, 0, &plan));
        assert!(g.cities[&c2].buildings.contains(&crate::name!("shrine")));
    }
}
