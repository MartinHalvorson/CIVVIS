//! `gold-buys-the-idle-trader`: while a trade route slot has no route and no
//! Trader afield to answer it and no city of ours is threatened, the treasury
//! buys the Trader for Gold above the purchase upkeep floor. During a major
//! war, only safe rear cities away from the front may sell and Gold needed for
//! immediately legal military unit upgrades is reserved first. A safe city one
//! turn from finishing a Trader for the last slot keeps that work and the
//! Gold. Otherwise the buyer prefers a city training one (its Production then
//! goes to the next item), else the safe origin
//! (`BasicAi::safe_trade_origin_for_controller`) that sells it cheapest. One
//! purchase a turn.
//!
//! **Why (live Emperor GC, 51 games of 10-17/18).** The first route slot
//! stood empty at t30 in 45 games, at t40 in 37, at t50 in 29 and at t60 in
//! 24, while the treasury held a median 121 to 150 Gold from t20 to t60 on
//! +7 to +10 a turn, and a Trader sold for about 95. `trader-fills-the-idle-route`
//! claims a production queue for the Trader, but it yields to the Settler
//! floor, the Granary, the deterrent and every protected head, so the slot
//! waits. A route of the time pays 3 to 6 Gold, or Food and Production to
//! the origin, every turn and lays a road. `gold-buys-the-settler` never
//! bought because a Settler's price climbs past the income. A Trader's does
//! not, and the bank already holds it.
//!
//! Called in the purchase phase after the city-saving and breaker purchases.
//! Off, nothing runs.

use super::*;

impl AdvancedAi {
    /// See the module. True when a Trader was bought. Exact no-op with the
    /// gene off.
    pub(in crate::ai::advanced) fn idle_trader_purchase(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.gold_buys_the_idle_trader || plan.threatened_city.is_some() {
            return false;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        let capacity = g.trade_capacity(pid);
        let afield = g
            .player_unit_ids(pid)
            .into_iter()
            .filter(|uid| g.units[uid].kind == "trader")
            .count() as i64;
        let open_slots = capacity - g.active_routes(pid) - afield;
        if open_slots <= 0 {
            return false;
        }
        let war_upgrade_reserve: f64 = if at_major_war {
            g.player_unit_ids(pid)
                .into_iter()
                .filter(|uid| {
                    g.rules
                        .units
                        .get(g.units[uid].kind)
                        .is_some_and(|spec| spec.class == "military")
                })
                .filter_map(|uid| g.unit_gold_upgrade_offer(pid, uid))
                .map(|(_, gold, _)| gold)
                .sum()
        } else {
            0.0
        };
        // `watched-capital-keeps-its-defender-gold`: the capital's missing
        // defenders keep their price in the bank. Zero with the gene off.
        let budget = g.players[pid].gold
            - self.purchase_upkeep_floor(g, pid, 0.0)
            - self.watched_capital_defender_reserve(g, pid)
            - war_upgrade_reserve;
        if budget <= 0.0 {
            return false;
        }
        let rear = at_major_war.then(|| self.cities_away_from_the_front(g, pid, plan));
        let trader = Item::Unit {
            unit: crate::name!("trader"),
        };
        // `trader-braves-the-far-raid`: only a raid in reach holds the origin. The old
        // test while the gene is off. It lays out every route from the city, so it is
        // asked last, and of no more cities than it takes to find one.
        let may_send_one = |cid: u32| {
            let attacked = g.cities[&cid].last_attacked;
            !(attacked > 0 && g.turn.saturating_sub(attacked) <= 4)
                && g.can_produce(pid, cid, &trader)
                && self.idle_route_origin_safe(g, pid, cid)
        };
        // (not already training one, price, city): the city training a
        // Trader first, then the cheapest, then the lowest id.
        let mut sellers: Vec<(bool, i64, u32)> = Vec::new();
        for cid in g.player_city_ids(pid) {
            if rear.as_ref().is_some_and(|set| !set.contains(&cid)) {
                continue;
            }
            let city = &g.cities[&cid];
            let finishes_its_own = open_slots == 1
                && city.queue.first() == Some(&trader)
                && city.production > 0.0
                && g.host_production_turns(cid, &trader) == Some(1.0);
            // Byblos had 40 of 42 Production in its sixth Trader on turn 97.
            // Buying it cost 165 Gold. It had no moves until turn 98, when
            // the city would have finished it. The last slot is spoken for
            // even if a different city offers a cheaper Trader.
            if finishes_its_own {
                if may_send_one(cid) {
                    think!(self.journal(), Economy, Detail,
                        "{} finishes its Trader for the last slot", city.name;
                        "gold-buys-the-idle-trader: the city's Trader completes next turn"; city.pos);
                    return false;
                }
                continue;
            }
            let Some(price) = g
                .unit_purchase_cost(pid, cid, "trader", "gold")
                .filter(|price| *price <= budget + 1e-9)
            else {
                continue;
            };
            if g.purchase_is_blocked(cid, &trader) {
                continue;
            }
            let training = city
                .queue
                .iter()
                .any(|item| matches!(item, Item::Unit { unit } if *unit == "trader"));
            sellers.push((!training, (price * 100.0).round() as i64, cid));
        }
        sellers.sort_unstable();
        let Some((_, price, cid)) = sellers.into_iter().find(|&(_, _, cid)| may_send_one(cid))
        else {
            return false;
        };
        if self.trader_waits_for_luxury_builder(g, pid, plan, budget) {
            think!(self.journal(), Economy, Detail,
                "The first Trader waits for the Builder";
                "gold-buys-the-opening-builder: two new luxuries within reach and the Builder within six turns of income");
            return false;
        }
        if g.apply(
            pid,
            &Action::Buy {
                city: cid,
                unit: crate::name!("trader"),
                formation: 0,
                currency: "gold".into(),
            },
        )
        .is_err()
        {
            return false;
        }
        think!(self.journal(), Economy, Decision,
            "{} buys a Trader for the empty route slot", g.cities[&cid].name;
            "gold-buys-the-idle-trader: {} slot(s), {} route(s), {} Trader(s) afield; {:.0} Gold",
            capacity, g.active_routes(pid), afield, price as f64 / 100.0);
        self.explain_far_raid_trader(g, pid, cid, "buys");
        true
    }

    /// Mapuche t17 paid 80 of its 89 Gold for a Trader. Irrigation was
    /// underway beside Tea and Spices, but no Builder arrived before t60.
    /// Give the opening Builder a few turns to close that price gap only
    /// when two different luxuries can then serve the growing cities.
    fn trader_waits_for_luxury_builder(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        budget: f64,
    ) -> bool {
        let player = &g.players[pid];
        if !self.gold_buys_the_opening_builder
            || g.victory_conditions.diplomatic
            || g.victory_conditions.religious
            || self.active_victory_target(g) != Some(VictoryTarget::Science)
            || g.active_routes(pid) != 0
            || player.gold_per_turn <= 0.0
            || player.counters.get("trained:builder").copied().unwrap_or(0) > 0
        {
            return false;
        }
        let shortfall = self.opening_builder_reserve(g, pid, plan) - budget;
        if shortfall <= 0.0 || shortfall > 6.0 * player.gold_per_turn {
            return false;
        }

        let mut jobs = Vec::new();
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if matches!(city.queue.first(), Some(Item::Unit { unit }) if *unit == "builder") {
                return false;
            }
            for &pos in &city.owned_tiles {
                let Some(tile) = g.map.get(pos) else { continue };
                let Some(resource) = tile.resource else {
                    continue;
                };
                if tile.owner_city == Some(cid)
                    && tile.improvement.is_none()
                    && g.resource_visible_to(pid, resource.as_str())
                    && g.rules
                        .resources
                        .get(resource)
                        .is_some_and(|spec| spec.class == "luxury")
                    && g.resource_access_count(pid, resource.as_str()) == 0
                {
                    jobs.push((pos, resource));
                }
            }
        }
        if !jobs.iter().any(|&(_, resource)| resource != jobs[0].1) {
            return false;
        }
        let pair = |board: &Game| {
            let mut first = None;
            for &(pos, resource) in &jobs {
                if first == Some(resource) {
                    continue;
                }
                if board
                    .valid_builder_improvements(pid, pos)
                    .iter()
                    .any(|name| {
                        board.rules.improvements[name].resources.contains(&resource)
                            || board.rules.resources[&resource].improvement == *name
                    })
                {
                    if first.is_some() {
                        return true;
                    }
                    first = Some(resource);
                }
            }
            false
        };
        if pair(g) {
            return true;
        }
        // Only count the technology actually being researched and only if
        // it will finish in the same short window. Keep the real board intact.
        let Some(tech) = player.research.as_deref().map(Name::new) else {
            return false;
        };
        let science: f64 = g
            .player_city_ids(pid)
            .iter()
            .map(|&cid| g.city_yields(cid).science)
            .sum();
        if g.science_left(pid, tech) > 6.0 * science {
            return false;
        }
        let mut next = g.speculative_clone();
        next.players[pid].techs.insert(tech);
        pair(&next)
    }
}
