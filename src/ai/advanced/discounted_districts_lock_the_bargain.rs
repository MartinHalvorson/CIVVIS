//! Opt-in gene `discounted-districts-lock-the-bargain`: exploit Gathering
//! Storm's 40% underbuilt specialty district discount (`25%` on Government
//! Plaza) and permanent placement cost lock-in.
//!
//! When an underbuilt core specialty district (`campus`, `commercial_hub`,
//! `harbor`, `industrial_zone`, `theater_square`, `government_plaza`) is
//! currently discounted in `Player::underbuilt_districts`, placing it locks in
//! both the `-40%` Production discount and the current era's base cost before
//! subsequent techs or civics inflate district prices and close the discount
//! window.
//!
//! This gene (1) adds a targeted ROI bonus in `district_production_value` when
//! a core district is currently discounted, and (2) runs a peacetime queue
//! claim that locks the highest-value 40%-discounted core district on a strong
//! plot without displacing urgent military, Settler, Builder, Granary, repair,
//! near-done, or victory-project queues.
//!
//! Off by default (`discounted_districts_lock_the_bargain = false`) and gated
//! on `self.plays_planning_rules()` for exact frozen/legacy rival parity.

use super::*;

const CORE_DISCOUNT_FAMILIES: [&str; 6] = [
    "campus",
    "commercial_hub",
    "harbor",
    "industrial_zone",
    "theater_square",
    "government_plaza",
];

const DISCOUNT_CLAIM_MAX_TURNS: f64 = 16.0;

impl AdvancedAi {
    pub fn enable_discounted_districts_lock_the_bargain(&mut self) {
        self.discounted_districts_lock_the_bargain = true;
    }

    pub fn disable_discounted_districts_lock_the_bargain(&mut self) {
        self.discounted_districts_lock_the_bargain = false;
    }

    /// Active underbuilt district discount fraction (`0.40` for core specialty
    /// districts, `0.25` for Government Plaza, `0.0` when not discounted).
    pub(super) fn core_district_discount_fraction(
        &self,
        g: &Game,
        pid: usize,
        district: Name,
    ) -> f64 {
        if !self.discounted_districts_lock_the_bargain
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
        {
            return 0.0;
        }
        let family = g.district_family(district);
        if !CORE_DISCOUNT_FAMILIES.contains(&family.as_str()) {
            return 0.0;
        }
        let Some(families) = g.players[pid].underbuilt_districts.as_ref() else {
            return 0.0;
        };
        if !families.contains(&family) {
            return 0.0;
        }
        if family == "government_plaza" {
            0.25
        } else {
            0.40
        }
    }

    fn district_site_adjacency_total(g: &Game, district: Name, pos: Pos) -> f64 {
        let y = g.district_adjacency_assuming(district, pos, None, None);
        y.science + y.culture + y.gold + y.production + y.faith + y.food
    }

    /// Production-value bonus when a core specialty district is currently
    /// discounted (`-25%` to `-40%` Production cost) in a safe city.
    pub(super) fn discounted_district_production_bonus(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        district: Name,
        pos: Pos,
        threatened: bool,
    ) -> f64 {
        if threatened {
            return 0.0;
        }
        let discount = self.core_district_discount_fraction(g, pid, district);
        if discount <= 0.0 {
            return 0.0;
        }
        let city = &g.cities[&cid];
        if city.loyalty < 76.0 {
            return 0.0;
        }
        let family = g.district_family(district);
        let adj = Self::district_site_adjacency_total(g, district, pos);
        if family != "government_plaza" && adj < 1.0 {
            return 0.0;
        }
        260.0 * (discount / 0.40) + 40.0 * adj.min(4.0)
    }

    fn discounted_district_claim_may_displace(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        head: &Item,
        plan: &StrategicPlan,
    ) -> bool {
        if matches!(
            head,
            Item::District { .. }
                | Item::Wonder { .. }
                | Item::Repair { .. }
                | Item::Project { .. }
        ) {
            return false;
        }
        if matches!(head, Item::Unit { unit } if unit == "settler" || unit == "builder" || unit == "trader")
        {
            return false;
        }
        if Self::active_queue_is_defensive(g, head)
            || self.early_settler_floor_holds(g, pid, cid, plan)
            || self.bound_granary_holds(g, pid, cid, plan, head)
            || self.backlog_builder_holds(g, pid, cid, plan, head)
            || self.idle_route_trader_holds(g, pid, cid, plan, head)
            || self.near_done_head_holds(g, pid, cid, plan, head)
            || self.capital_door_defender_holds(g, pid, cid, head)
            || self.post_peace_defender_holds(g, pid, head)
            || self.diplo_competition_holds(g, pid, cid, plan, head)
        {
            return false;
        }
        let cost = g.item_cost_for_city(pid, cid, head);
        let invested = g.item_invested_production(cid, head);
        !(cost > 0.0 && invested > 0.4 * cost)
    }

    /// Whether `item` at the head of `cid` is a discounted core district
    /// claimed by `discounted-districts-lock-the-bargain`.
    pub(super) fn discounted_district_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.discounted_districts_lock_the_bargain
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || g.at_war_with_a_major(pid)
            || plan.threatened_city == Some(cid)
        {
            return false;
        }
        let Item::District { district, .. } = item else {
            return false;
        };
        let Some(city) = g.cities.get(&cid) else {
            return false;
        };
        if city.owner != pid
            || city.queue.first() != Some(item)
            || city.loyalty < 76.0
            || !g.can_produce(pid, cid, item)
        {
            return false;
        }
        // Once placed as a foundation on the map, `underbuilt_districts` may
        // refresh after locking the 40% price; keep it if still discounted or
        // already invested.
        self.core_district_discount_fraction(g, pid, *district) >= 0.25
            || g.item_invested_production(cid, item) > 0.0
    }

    /// Peacetime claim: lock the best 40%-discounted core specialty district
    /// on a strong site before tech/civic inflation closes the bargain window.
    pub(super) fn claim_discounted_district(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.discounted_districts_lock_the_bargain
            || !self.plays_planning_rules()
            || self.base.minor
            || self.base.barb
            || g.at_war_with_a_major(pid)
            || plan.threatened_city.is_some()
        {
            return;
        }
        let Some(underbuilt) = g.players[pid].underbuilt_districts.as_ref() else {
            return;
        };
        if !underbuilt
            .iter()
            .any(|f| CORE_DISCOUNT_FAMILIES.contains(&f.as_str()))
        {
            return;
        }
        let mut best: Option<(f64, u32, Item, f64)> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if city.loyalty < 76.0
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                || self.pillaged_repair_item(g, pid, cid).is_some()
                || self.paused_district_finish_item(g, pid, cid).is_some()
            {
                continue;
            }
            if let Some(head) = city.queue.first() {
                if !self.discounted_district_claim_may_displace(g, pid, cid, head, plan) {
                    continue;
                }
            }
            for item in g.producible_items(pid, cid) {
                let Item::District { district, pos } = item else {
                    continue;
                };
                let discount = self.core_district_discount_fraction(g, pid, district);
                if discount < 0.35 {
                    continue;
                }
                let family = g.district_family(district);
                let adj = Self::district_site_adjacency_total(g, district, pos);
                let min_adj = match family.as_str() {
                    "industrial_zone" | "commercial_hub" | "harbor" => 1.0,
                    _ => 2.0,
                };
                if adj < min_adj {
                    continue;
                }
                let turns = self.production_build_turns(g, pid, cid, &item);
                if !turns.is_finite() || turns > DISCOUNT_CLAIM_MAX_TURNS {
                    continue;
                }
                let family_weight = match family.as_str() {
                    "industrial_zone" => 1.30,
                    "commercial_hub" | "harbor" => 1.20,
                    "campus" => 1.15,
                    _ => 1.0,
                };
                let score = family_weight * (20.0 + 8.0 * adj) / (4.0 + turns);
                if best.as_ref().is_none_or(|(old_score, old_cid, _, _)| {
                    (score, std::cmp::Reverse(cid)) > (*old_score, std::cmp::Reverse(*old_cid))
                }) {
                    best = Some((score, cid, item, turns));
                }
            }
        }
        let Some((_, cid, item, turns)) = best else {
            return;
        };
        let name = g.cities[&cid].name.clone();
        let label = Self::plain_item(&item);
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: item.clone(),
            },
        )
        .is_ok()
        {
            think!(self.journal(), Economy, Decision,
                "{name} locks the 40%-discounted {label}";
                "discounted-districts-lock-the-bargain: {turns:.1} turns");
        }
    }
}

#[cfg(test)]
mod tests;
