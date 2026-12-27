//! `stuck-trade-slot-reclaims-the-market`: while the empire's trade route
//! capacity stands below one slot per
//! [`TRADE_FLOOR_CITIES_PER_DISTRICT`] cities (plus Foreign Trade's own), a
//! standing Commercial Hub's Market or Harbor's Lighthouse (the building that
//! carries the slot) takes the head of its city's queue back, after every
//! routine writer has run.
//!
//! **Why (T7 benchmark, 2026-12-04, Lv 4-8, six of the last 40 reviewed
//! games).** Trade capacity stood at 1 at t50, t75 and t100 while the
//! empire grew to 6-10 cities, and reached 3-8 only by t150. In the shipped
//! rules the Hub and Harbor add no slot; only their Market or Lighthouse
//! does (`Game::trade_capacity`). The turn snapshots show the districts
//! standing long before the buildings:
//!
//! - `civvis-t7-20261204T082003Z`: Cumae's Hub stood from t60, its Market
//!   from t110. `trade-district-before-the-library` claimed it on t68 and
//!   t88-t108, and the same turn a deterrent, a holdable-land Settler, a
//!   Theater Square, the Art and Archaeological Museums
//!   (`culture-theater-buildings-pass-the-claims`) and a Holy Site took the
//!   head back. Mediolanum's Market was claimed 56 times over t98-t131.
//! - `T114248Z`: Hubs stood in Rome from t70 and Puteoli from t80; both
//!   Markets came at t119-t122, all three at once, because a war with Gaul
//!   (t80-t135) closed the peacetime claim.
//! - `T105503Z`: Mecca's Hub from t80, its Market bought at t105.
//!   `T112744Z`: Lalibela's Harbor from t120, its Lighthouse by t150.
//!
//! A Market is 60 Production at Online, two or three turns in those cities,
//! for a route worth 4-8 Gold a turn and the +25% tourism per rival a route
//! reaches.
//!
//! **The gene.** At three cities or more, with Foreign Trade's slot in hand
//! and capacity below `1 + cities / 3`, each calm city with a standing Hub
//! or Harbor and no trade building, whose Market or Lighthouse finishes
//! within [`STUCK_MARKET_ONLINE_TURNS`] Online turns, puts it at the head of
//! its queue, the fastest first, at most as many as the capacity is short.
//! A calm city is ours, not the plan's threatened city, not attacked within
//! four turns, and, while a major is at war with us, out of the war's reach.
//! The building goes ahead of districts, ordinary buildings and Settlers or
//! Builders. Everything else keeps its queue: anything finishing this turn,
//! saved work within two turns of done under `near-done-work-finishes`,
//! soldiers, ships, Traders, Spies and religious units, projects, wonders,
//! Walls and the trade claim's kept buildings (Shrine, Temple, Granary,
//! Water Mill, Monument, Library), and a Settler the early floor holds. It
//! runs before `paused-district-finishes`, `near-done-work-finishes` and the
//! defence handoffs, which keep the last word. Off, nothing changes.
//!
//! Grep the journal for `stuck-trade-slot-reclaims-the-market:`.

use super::trade_district_follows_the_campus::{
    TRADE_CLAIM_KEPT_BUILDINGS, TRADE_FLOOR_CITIES_PER_DISTRICT,
};
use super::*;
use crate::shared_sort::SharedSort;

/// The slowest Market or Lighthouse, in Online turns, that retakes the head.
/// Both are 60 Production at Online; eight turns opens a 7.5-Production city.
#[allow(non_snake_case)]
#[inline(always)]
pub(crate) fn STUCK_MARKET_ONLINE_TURNS() -> f64 { crate::ai::knobs::f(1707, 8.0) }

impl AdvancedAi {
    /// [`STUCK_MARKET_ONLINE_TURNS`] at this game's speed.
    fn stuck_market_max_turns(g: &Game) -> f64 {
        STUCK_MARKET_ONLINE_TURNS() * g.game_speed.cost_percent() as f64
            / crate::setup::GameSpeed::Online.cost_percent() as f64
    }

    /// Route slots the empire is short of the floor: `1 + cities / 3`
    /// against the capacity it holds. Zero below three cities and before
    /// Foreign Trade's first slot.
    pub(super) fn stuck_trade_slot_shortfall(g: &Game, pid: usize) -> usize {
        let cities = g.player_city_ids(pid).len();
        let capacity = g.trade_capacity(pid);
        if cities < TRADE_FLOOR_CITIES_PER_DISTRICT || capacity < 1 {
            return 0;
        }
        let floor = 1 + (cities / TRADE_FLOOR_CITIES_PER_DISTRICT) as i64;
        floor.saturating_sub(capacity).max(0) as usize
    }

    /// Whether `cid` is calm enough to spend its next turns on the Market:
    /// see the module.
    fn stuck_market_city_calm(&self, g: &Game, pid: usize, cid: u32, plan: &StrategicPlan) -> bool {
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        let memory = super::hint_runs_the_claims::HINT_ATTACK_MEMORY();
        if city.owner != pid
            || plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= memory)
        {
            return false;
        }
        let at_major_war = g.at_war_with_a_major(pid);
        !(at_major_war && self.hint_city_in_reach_of_war(g, pid, cid))
    }

    /// Whether the queue head `head` of `cid` waits for the Market: see the
    /// module.
    pub(super) fn stuck_market_passes(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        head: &Item,
    ) -> bool {
        let invested = g.item_invested_production(cid, head);
        let remaining = g.item_cost_for_city(pid, cid, head) - invested;
        if remaining <= g.city_yields(cid).production {
            return false;
        }
        if self.near_done_work_finishes
            && invested > 0.0
            && self.production_build_turns(g, pid, cid, head)
                <= super::near_done_work_finishes::NEAR_DONE_MAX_TURNS()
        {
            return false;
        }
        match head {
            Item::Building { building } => {
                let Some(spec) = g.rules.buildings.get(building) else {
                    return false;
                };
                let family = spec.replaces.unwrap_or(*building);
                spec.trade_route_capacity <= 0
                    && !spec.is_wall()
                    && !TRADE_CLAIM_KEPT_BUILDINGS.contains(&family.as_str())
            }
            Item::District { .. } => true,
            Item::Unit { unit } => {
                (*unit == "builder" || *unit == "settler")
                    && !self.early_settler_floor_holds(g, pid, cid, plan)
            }
            _ => false,
        }
    }

    /// Whether `head` is the trade-route building `cid` would immediately
    /// reclaim under `stuck-trade-slot-reclaims-the-market` if a routine
    /// claim displaced it with a Builder (live Game 3 `p1` Niani t59–61
    /// ping-ponged `builder <-> market` on every frame).
    pub(super) fn stuck_trade_slot_market_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        head: &Item,
    ) -> bool {
        if !self.stuck_trade_slot_reclaims_the_market
            || Self::stuck_trade_slot_shortfall(g, pid) == 0
            || Self::trade_claim_building(g, pid, cid).as_ref() != Some(head)
            || !self.stuck_market_city_calm(g, pid, cid, plan)
        {
            return false;
        }
        let turns = g.host_production_turns(cid, head).unwrap_or_else(|| {
            let remaining =
                g.item_cost_for_city(pid, cid, head) - g.item_invested_production(cid, head);
            remaining.max(0.0) / g.city_yields(cid).production.max(0.5)
        });
        turns.is_finite() && turns <= Self::stuck_market_max_turns(g)
    }

    /// See the module: while the capacity is short, the fastest calm cities'
    /// Markets and Lighthouses take their heads back. Exact no-op with the
    /// gene off.
    pub(super) fn claim_stuck_trade_slot_market(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
    ) {
        if !self.stuck_trade_slot_reclaims_the_market {
            return;
        }
        let shortfall = Self::stuck_trade_slot_shortfall(g, pid);
        if shortfall == 0 {
            return;
        }
        let max_turns = Self::stuck_market_max_turns(g);
        let mut leading = 0usize;
        let mut candidates: Vec<(f64, u32, Item, Option<Item>)> = Vec::new();
        for cid in g.player_city_ids(pid) {
            let Some(building) = Self::trade_claim_building(g, pid, cid) else {
                continue;
            };
            let head = g.cities[&cid].queue.first().cloned();
            if head.as_ref() == Some(&building) {
                leading += 1;
                continue;
            }
            if !g.can_produce(pid, cid, &building)
                || !self.stuck_market_city_calm(g, pid, cid, plan)
            {
                continue;
            }
            let turns = g.host_production_turns(cid, &building).unwrap_or_else(|| {
                let remaining = g.item_cost_for_city(pid, cid, &building)
                    - g.item_invested_production(cid, &building);
                remaining.max(0.0) / g.city_yields(cid).production.max(0.5)
            });
            if !(turns.is_finite() && turns <= max_turns) {
                continue;
            }
            if head
                .as_ref()
                .is_some_and(|head| !self.stuck_market_passes(g, pid, cid, plan, head))
            {
                continue;
            }
            candidates.push((turns, cid, building, head));
        }
        candidates.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let capacity = g.trade_capacity(pid);
        let cities = g.player_city_ids(pid).len();
        for (turns, cid, building, head) in candidates
            .into_iter()
            .take(shortfall.saturating_sub(leading))
        {
            if g.apply(
                pid,
                &Action::Produce {
                    city: cid,
                    item: building.clone(),
                },
            )
            .is_err()
            {
                continue;
            }
            let name = &g.cities[&cid].name;
            let what = Self::plain_item(&building);
            let ahead = head.map_or_else(
                || "an idle queue".to_string(),
                |item| format!("{} (it keeps its progress)", Self::plain_item(&item)),
            );
            think!(self.journal(), Cities, Decision,
                   "{name} takes its {what} back for a trade route slot";
                   "stuck-trade-slot-reclaims-the-market: capacity {capacity} for {cities} cities, \
                    {shortfall} short of one slot per {TRADE_FLOOR_CITIES_PER_DISTRICT}; \
                    {turns:.1} turns, ahead of {ahead}");
        }
    }
}

#[cfg(test)]
mod tests;
