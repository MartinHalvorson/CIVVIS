//! `statue-moves-to-the-faster-harbor`: a Statue of Liberty in production
//! moves to another city of ours that finishes it in well under the turns
//! the first city still needs.
//!
//! **Why (calibrated Deity proxy, 2026-12-15, live genome with
//! `diplomat-budgets-the-congress` and the Statue genes).** The Statue's
//! Harbor goes to the strongest coastal city when
//! `diplo-seat-statue-harbor` first runs, around t90-116. When Civil
//! Engineering lands 15-40 turns later, the wonder claim
//! (`diplo-seat-wonder-claim`) puts the Statue in the only city with a site,
//! however slow it has become. The Harbor claim keeps running while the
//! Statue is open, and gives a stronger coastal city its own Harbor once
//! that city outgrows the first. The Statue stays where it started:
//!
//! - seed 2026121599017: Baltimore took the Statue at t131 on 10 Production
//!   (62 turns). Boston built its Harbor at t155 (1.7 turns) and Nan Madol at
//!   t160. The seat lost to Science at t176 on 18 points, with the Statue at
//!   617 of 620. Four more points were the win.
//! - seed 2026121599012: Mbanza Mpangu took it at t131 on 14 Production (44
//!   turns). Mbanza Mbata built its Harbor at t161 (1.0 turns). The seat lost
//!   at t167 on 17 points, with the Statue at 552.
//!
//! In those 30 games five wins also built it at 7-14 Production over 36-60
//! turns.
//!
//! **What it does.** With the gene on, whenever the wonder claim runs and one
//! of our cities has the Statue at the head of its queue, the claim checks
//! our other cities that may produce it: not the plan's threatened city, not
//! attacked within four turns, behind the front while the war hold is open
//! only to the rear, and with a head that may wait (the claim's own checks).
//! It takes the one that would finish soonest from its own saved work. The
//! Statue moves there only when that city's turns, times
//! [`STATUE_MOVE_SLACK`], are within the turns the current city still needs,
//! the move saves at least [`STATUE_MOVE_MIN_SAVED_STANDARD_TURNS`] standard
//! turns, and the wonder lands before the turn limit. The old city keeps its
//! saved work (`Game::do_produce`) and builds what its governor would start,
//! or the cheapest building, project or unit. With the gene off nothing
//! changes.

use super::diplo_wonder_claim::STATUE_OF_LIBERTY;
use super::*;

/// The faster city's turns, times this, must be within the turns the
/// current city still needs: the move pays for itself only when the new city
/// is much faster.
pub(super) const STATUE_MOVE_SLACK: f64 = 1.5;

/// The fewest standard turns a move must save (5 on Online).
pub(super) const STATUE_MOVE_MIN_SAVED_STANDARD_TURNS: f64 = 10.0;

impl AdvancedAi {
    /// Turns `cid` needs to finish `item`: the host's quote where the board
    /// carries one, else its remaining cost (net of the city's saved work)
    /// at the city's Production and wonder multiplier.
    pub(super) fn statue_turns_in(g: &Game, pid: usize, cid: u32, item: &Item) -> f64 {
        g.host_production_turns(cid, item)
            .filter(|turns| turns.is_finite() && *turns >= 0.0)
            .unwrap_or_else(|| {
                let rate = g.city_yields(cid).production.max(0.5)
                    * g.item_prod_mult(pid, cid, Some(item)).max(0.01);
                g.item_remaining_cost_for_city(pid, cid, item).max(0.0) / rate
            })
    }

    /// Where the Statue at the head of `from` should move, and the turns it
    /// needs there and still needs in `from`. `None` with the gene off, when
    /// `from` is not building the Statue, or when no city beats it by the
    /// slack and the minimum saving. See the module.
    pub(super) fn statue_move_target(
        &self,
        g: &Game,
        pid: usize,
        from: u32,
        plan: &StrategicPlan,
    ) -> Option<(u32, Item, f64, f64)> {
        if !self.statue_moves_to_the_faster_harbor {
            return None;
        }
        let head = g.cities.get(&from)?.queue.first()?;
        if !matches!(head, Item::Wonder { wonder, .. } if *wonder == STATUE_OF_LIBERTY) {
            return None;
        }
        let _memo = g.query_memo();
        let remaining = Self::statue_turns_in(g, pid, from, head);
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
        let (turns, to, item) = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|&cid| cid != from && self.claim_open_behind_the_front(cid))
            .filter(|&cid| {
                let city = &g.cities[&cid];
                plan.threatened_city != Some(cid)
                    && !(city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
            })
            .filter(|&cid| {
                g.cities[&cid].queue.first().is_none_or(|head| {
                    !(self.early_settler_floor_holds(g, pid, cid, plan)
                        || self.bound_granary_holds(g, pid, cid, plan, head)
                        || self.capital_monument_holds(g, pid, cid, plan, head)
                        || self.deterrence_unit_holds(g, pid, head)
                        || self.idle_route_trader_holds(g, pid, cid, plan, head)
                        || self.backlog_builder_holds(g, pid, cid, plan, head)
                        || self.capped_aqueduct_holds(g, pid, cid, plan, head)
                        || Self::queued_wall_breaker(g, head)
                        || !Self::culture_theater_may_defer(g, pid, cid, head, at_major_war))
                })
            })
            .flat_map(|cid| {
                Self::diplo_wonder_items(g, pid, cid, |name, _| *name == STATUE_OF_LIBERTY)
                    .into_iter()
                    .map(move |(item, _)| (cid, item))
            })
            .map(|(cid, item)| (Self::statue_turns_in(g, pid, cid, &item), cid, item))
            .filter(|(turns, _, _)| turns.is_finite())
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?;
        let saved = remaining - turns;
        (turns * STATUE_MOVE_SLACK <= remaining
            && saved >= g.standard_duration(STATUE_MOVE_MIN_SAVED_STANDARD_TURNS as u32) as f64
            && turns <= clock)
            .then_some((to, item, turns, remaining))
    }

    /// See the module. The city now building the Statue takes what its
    /// governor would start (its saved work stays), then the faster city
    /// takes the Statue. A refused second step puts the Statue back.
    pub(super) fn move_the_statue_to_the_faster_city(
        &self,
        g: &mut Game,
        pid: usize,
        from: u32,
        plan: &StrategicPlan,
    ) {
        let Some((to, item, turns, remaining)) = self.statue_move_target(g, pid, from, plan) else {
            return;
        };
        let Some(statue) = g.cities[&from].queue.first().cloned() else {
            return;
        };
        let Some(replacement) = self
            .preview_live_production(g, pid, from)
            .filter(|item| !matches!(item, Item::Wonder { .. }))
            .or_else(|| Self::diplo_finisher_stand_in(g, pid, from))
        else {
            return;
        };
        if g.apply(
            pid,
            &Action::Produce {
                city: from,
                item: replacement.clone(),
            },
        )
        .is_err()
        {
            return;
        }
        if g.apply(
            pid,
            &Action::Produce {
                city: to,
                item: item.clone(),
            },
        )
        .is_err()
        {
            let _ = g.apply(
                pid,
                &Action::Produce {
                    city: from,
                    item: statue,
                },
            );
            return;
        }
        let (old, new) = (g.cities[&from].name.clone(), g.cities[&to].name.clone());
        think!(self.journal(), Cities, Decision,
               "The Statue of Liberty moves from {old} to {new}";
               "statue-moves-to-the-faster-harbor: {new} finishes it in {turns:.0} turns, \
                {old} still needs {remaining:.0}; {old} keeps its work and builds the {}",
               Self::plain_item(&replacement));
    }
}

#[cfg(test)]
mod tests;
