//! `last-points-take-any-wonder`: a seat within six of the twenty Diplomatic
//! points also builds the Potala Palace (one point) or the Mahabodhi Temple
//! (two), whatever victory it was assigned, beside the Statue of Liberty.
//!
//! **Why.** Of 37 live games with the Diplomatic victory on that our seat
//! lived through and lost, 21 ended on 16 to 19 points, and in at least 4 of
//! the 21 a city of ours was offered one of these two wonders with the turns
//! to finish it. It is the same in 471 simulated Deity games against
//! stock-strength rivals, where every win is Diplomatic: of the 124 seats that
//! lived and lost, 17 stood on 19 points and 14 on 18, most of them with the
//! Statue unfinished or without a coast for it.
//!
//! The claim (`diplo-seat-wonder-claim`) leaves those points: a Science,
//! Culture or Religious seat takes only the four-point Statue, and no seat
//! builds two of the point wonders at once.
//!
//! **What it does.** For a seat the wonder claim serves, with the Diplomatic
//! victory on and [`LAST_POINTS_FROM`] points or more, one lesser wonder is
//! claimed in the city that finishes it soonest within the claim's own 30
//! turns and before the turn limit, while the Statue goes up elsewhere. The
//! claim's other rules stand: never in a threatened or freshly struck city,
//! never ahead of a head that may not wait. It also leaves alone:
//!
//! - a city that can build the Statue, or has its Harbor, while the Statue is
//!   open and nobody of ours is building it;
//! - a Spaceport under construction.
//!
//! A lesser wonder at a queue's head no longer stops the Statue's claim in
//! another city. Off, nothing changes.

use super::diplo_wonder_claim::{diplomatic_points, DIPLO_FINISHER_POINTS, DIPLO_WONDER_MAX_TURNS};
use super::*;

/// The points from which the lesser wonders count: six short of twenty. The
/// Statue's four and two more end the game, and rivals begin to vote points
/// away from a seat at about fifteen.
pub(super) const LAST_POINTS_FROM: i64 = 14;

impl AdvancedAi {
    /// Whether the gene acts for this seat this turn.
    fn last_points_wonder_on(&self, g: &Game, pid: usize) -> bool {
        self.last_points_take_any_wonder
            && g.victory_conditions.diplomatic
            && g.players[pid].dvp >= LAST_POINTS_FROM
            && self.diplo_wonder_claim_on(g)
    }

    /// Whether a wonder worth `points` at a queue's head keeps the claim from
    /// starting the Statue in another city. Always, with the gene off.
    pub(super) fn point_wonder_bars_the_statue(&self, points: f64) -> bool {
        points > 0.0 && (!self.last_points_take_any_wonder || points >= DIPLO_FINISHER_POINTS)
    }

    /// See the module. Exact no-op with the gene off.
    pub(super) fn claim_last_points_wonder(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.last_points_wonder_on(g, pid) {
            return;
        }
        let cities = g.player_city_ids(pid);
        let heads: Vec<f64> = cities
            .iter()
            .filter_map(|cid| g.cities[cid].queue.first())
            .map(|head| diplomatic_points(g, head))
            .collect();
        if heads
            .iter()
            .any(|points| *points > 0.0 && *points < DIPLO_FINISHER_POINTS)
        {
            return;
        }
        let statue_waits = Self::statue_still_open(g)
            && !heads.iter().any(|points| *points >= DIPLO_FINISHER_POINTS);
        let clock = g
            .turn_limit()
            .map_or(f64::INFINITY, |limit| limit.saturating_sub(g.turn) as f64);
        let at_major_war = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_barbarian
                && !other.is_minor
                && g.is_at_war(pid, other.id)
        });
        let mut best: Option<(f64, f64, u32, Item)> = None;
        for cid in cities {
            if self.last_points_city_is_busy(g, pid, cid, plan, statue_waits, at_major_war) {
                continue;
            }
            let production = g.city_yields(cid).production.max(0.5);
            for (item, points) in
                Self::diplo_wonder_items(g, pid, cid, |_, points| points < DIPLO_FINISHER_POINTS)
            {
                let turns = g.host_production_turns(cid, &item).unwrap_or_else(|| {
                    let remaining = g.item_cost_for_city(pid, cid, &item)
                        - g.item_invested_production(cid, &item);
                    remaining.max(0.0) / production
                });
                if turns <= DIPLO_WONDER_MAX_TURNS.min(clock)
                    && best
                        .as_ref()
                        .is_none_or(|(soonest, most, ..)| (turns, -points) < (*soonest, -*most))
                {
                    best = Some((turns, points, cid, item));
                }
            }
        }
        let Some((turns, points, cid, item)) = best else {
            return;
        };
        let name = g.cities[&cid].name.clone();
        let claim = Action::Produce {
            city: cid,
            item: item.clone(),
        };
        if g.apply(pid, &claim).is_ok() {
            think!(self.journal(), Cities, Decision,
                   "{name} claims the {} for the last Diplomatic points", Self::plain_item(&item);
                   "last-points-take-any-wonder: {points:.0} more on {}, {turns:.1} turns",
                   g.players[pid].dvp);
        }
    }

    /// Whether `cid` is no place for a lesser wonder this turn: threatened or
    /// freshly struck, wanted for the Statue, or at work on a head that may
    /// not wait.
    fn last_points_city_is_busy(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        statue_waits: bool,
        at_major_war: bool,
    ) -> bool {
        let city = &g.cities[&cid];
        let struck = city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4;
        if struck || plan.threatened_city == Some(cid) {
            return true;
        }
        let harbor = |item: &Item| {
            matches!(item, Item::District { district, .. }
                if g.district_family(*district) == "harbor")
        };
        if statue_waits
            && (g.city_has_district_family(city, crate::name!("harbor"))
                || city.queue.iter().any(harbor)
                || !Self::diplo_wonder_items(g, pid, cid, |_, points| {
                    points >= DIPLO_FINISHER_POINTS
                })
                .is_empty())
        {
            return true;
        }
        city.queue.first().is_some_and(|head| {
            matches!(head, Item::District { district, .. }
                if g.district_family(*district) == "spaceport")
                || self.early_settler_floor_holds(g, pid, cid, plan)
                || self.bound_granary_holds(g, pid, cid, plan, head)
                || self.deterrence_unit_holds(g, pid, head)
                || self.idle_route_trader_holds(g, pid, cid, plan, head)
                || self.backlog_builder_holds(g, pid, cid, plan, head)
                || self.capped_aqueduct_holds(g, pid, cid, plan, head)
                || Self::queued_wall_breaker(g, head)
                || !Self::culture_theater_may_defer(g, pid, cid, head, at_major_war)
        })
    }
}

#[cfg(test)]
mod tests;
