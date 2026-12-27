//! `liquidity-buys-builders-and-production-buildings` (opt-in): during
//! peacetime with no threatened city and outside Recovery, deploys surplus Gold
//! strictly above the working treasury reserve into either a Builder (when
//! worked unimproved tiles significantly outpace Builder charges) or an instant
//! compounding production/trade building (`factory`, `shipyard`, `workshop`,
//! `lighthouse`, `market`, `water_mill`) in a city busy on a long build or
//! developed enough to compound immediately.
//!
//! Directly targets the proven `+20% Production` and `+20% Gold` win levers
//! using 100% live-bridged `Buy` / `BuyBuilding` actions while keeping the
//! war/upgrade reserve intact.
//!
//! Off by default (`AdvancedAi::legacy()` and frozen rival chairs stay
//! bit-identical). Grep the journal for
//! `liquidity-buys-builders-and-production-buildings:`.

use super::*;

/// Maximum active Builders afield before skipping liquidity Builder purchases.
const LIQUIDITY_MAX_BUILDERS_AFIELD: usize = 3;
/// Worked unimproved tiles must exceed existing Builder charges by at least this.
const LIQUIDITY_BUILDER_BACKLOG_MARGIN: usize = 4;
/// Minimum turns on a city's active queue head to qualify as "busy" for an
/// instant production building buyout even below pop 6.
const LIQUIDITY_BUSY_QUEUE_TURNS: f64 = 6.0;

const LIQUIDITY_BUILDINGS: [(&str, u8); 6] = [
    ("factory", 5),
    ("shipyard", 4),
    ("workshop", 3),
    ("lighthouse", 2),
    ("market", 2),
    ("water_mill", 1),
];

impl AdvancedAi {
    /// Spend surplus peacetime Gold strictly above `reserve` on at most one
    /// high-ROI Builder or instant production/trade building per turn.
    /// Exact no-op when off, frozen, at war with a major, threatened, or in
    /// Recovery.
    pub(super) fn liquidity_buys_builders_and_production_buildings(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        reserve: f64,
    ) -> bool {
        if !self.liquidity_buys_builders_and_production_buildings
            || !self.plays_planning_rules()
            || plan.strategy == GrandStrategy::Recovery
            || plan.threatened_city.is_some()
            || g.at_war_with_a_major(pid)
        {
            return false;
        }
        let bank = g.players[pid].gold;
        if bank + f64::EPSILON <= reserve {
            return false;
        }
        if self.liquidity_buy_builder(g, pid, reserve) {
            return true;
        }
        self.liquidity_buy_production_building(g, pid, reserve)
    }

    fn liquidity_buy_builder(&self, g: &mut Game, pid: usize, reserve: f64) -> bool {
        let mut builders_afield = 0usize;
        let mut charges = 0usize;
        for u in g.units.values() {
            if u.owner == pid && u.kind == "builder" {
                builders_afield += 1;
                charges += u.charges.max(0) as usize;
            }
        }
        if builders_afield >= LIQUIDITY_MAX_BUILDERS_AFIELD {
            return false;
        }
        let backlog = BasicAi::unimproved_worked_tiles(g, pid);
        if backlog < charges + LIQUIDITY_BUILDER_BACKLOG_MARGIN {
            return false;
        }
        let bank = g.players[pid].gold;
        let builder = crate::name!("builder");
        let item = Item::Unit { unit: builder };
        let best = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| {
                let price = g.unit_purchase_cost(pid, cid, "builder", "gold")?;
                if bank + f64::EPSILON < reserve + price || g.purchase_is_blocked(cid, &item) {
                    return None;
                }
                let local_backlog = BasicAi::unimproved_worked_tiles_in(g, pid, cid);
                let prod = g.city_yields(cid).production;
                Some((local_backlog, prod, cid, price))
            })
            .max_by(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| a.1.total_cmp(&b.1))
                    .then_with(|| b.2.cmp(&a.2))
            });
        let Some((local_backlog, _, cid, price)) = best else {
            return false;
        };
        let action = Action::Buy {
            city: cid,
            unit: builder,
            formation: 0,
            currency: "gold".to_string(),
        };
        if g.apply(pid, &action).is_ok() {
            let name = &g.cities[&cid].name;
            think!(self.journal(), Economy, Decision,
                "Liquidity buys a Builder in {name}";
                "liquidity-buys-builders-and-production-buildings: {price:.0} Gold above \
                 reserve {reserve:.0} (empire backlog {backlog} vs {charges} charges; local {local_backlog})");
            return true;
        }
        false
    }

    fn liquidity_buy_production_building(&self, g: &mut Game, pid: usize, reserve: f64) -> bool {
        let bank = g.players[pid].gold;
        let gpt = g.players[pid].gold_per_turn;
        type BuyKey = (u8, i32, std::cmp::Reverse<i64>, std::cmp::Reverse<u32>);
        let mut best: Option<(BuyKey, u32, Name, f64)> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4 {
                continue;
            }
            let busy_queue = city.queue.first().is_some_and(|head| {
                let t = self.production_build_turns(g, pid, cid, head);
                t.is_finite() && t >= LIQUIDITY_BUSY_QUEUE_TURNS
            });
            if !busy_queue && city.pop < 6 {
                continue;
            }
            for &(bname, priority) in &LIQUIDITY_BUILDINGS {
                let bkey = Name::new(bname);
                let Some(spec) = g.rules.buildings.get(bkey) else {
                    continue;
                };
                if gpt < spec.maintenance {
                    continue;
                }
                let Some(price) = g.building_purchase_cost(pid, cid, bname, "gold") else {
                    continue;
                };
                if bank + f64::EPSILON < reserve + price {
                    continue;
                }
                let item = Item::Building { building: bkey };
                if g.purchase_is_blocked(cid, &item) {
                    continue;
                }
                // Do not buy a building that is already nearly finished in queue.
                if city.queue.first() == Some(&item) {
                    let cost = g.item_cost_for_city(pid, cid, &item).max(1.0);
                    let invested = g.item_invested_production(cid, &item);
                    let left = self.production_build_turns(g, pid, cid, &item);
                    if invested / cost >= 0.4 || left <= 3.0 {
                        continue;
                    }
                }
                let key = (
                    priority,
                    city.pop,
                    std::cmp::Reverse(price.round() as i64),
                    std::cmp::Reverse(cid),
                );
                if best.as_ref().is_none_or(|cur| key > cur.0) {
                    best = Some((key, cid, bkey, price));
                }
            }
        }
        let Some((_, cid, building, price)) = best else {
            return false;
        };
        let action = Action::BuyBuilding {
            city: cid,
            building,
            currency: "gold".to_string(),
        };
        if g.apply(pid, &action).is_ok() {
            let name = &g.cities[&cid].name;
            think!(self.journal(), Economy, Decision,
                "Liquidity buys {} in {name}", crate::reasoning::plain(building.as_str());
                "liquidity-buys-builders-and-production-buildings: {price:.0} Gold above \
                 reserve {reserve:.0} to accelerate production immediately");
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;
