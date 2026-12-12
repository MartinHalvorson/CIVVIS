//! `governor-holds-the-frontier-site`: a Settler may found where the host
//! measures a Loyalty loss a Governor would cover, when a Governor can be
//! posted there; and a city of ours losing Loyalty a Governor would save
//! gets one.
//!
//! ## Why (live Deity Arabia `civvis-t12-20261212T023847Z`, rival Science victory t152)
//!
//! The seat founded four cities by t48 and never another. Two Settlers,
//! built t47 and t57, walked until the game ended at t152; one stood on one
//! tile from t69 to t105. Replayed with the game's forced genome
//! (`civvis_orders --mirror --resumed --explain`), every turn read "Settler is
//! stranded ... no legal site is reachable", each candidate refused on its
//! Loyalty forecast ("would leave the city losing 3.0 Loyalty a turn and
//! revolting in about 34 turns") or as inside a rival's sphere.
//!
//! The host's own settler-lens readings (`settlement_loyalty` plots) offered
//! sites a Governor would hold: -3 and -4 a turn at t60, -4, -4 and -7 at
//! t80, -3 to -6 at t140. An established Governor adds 8 Loyalty a turn to
//! its city (`Game::city_loyalty_per_turn`), Praetorium 2 more. The seat had
//! one Governor at t50 and two at t80 against four cities, its titles spent
//! on promotions.
//!
//! ## What the gene does
//!
//! 1. **The site.** For a plot the live host has measured (on a native
//!    board, any plot: the forecast sees every city), the Loyalty veto
//!    passes a site whose forecast loss, plus
//!    [`FRONTIER_GOVERNOR_MARGIN`], is no more than a Governor's cover, when
//!    more Governors can be posted than our cities already need. The
//!    measured reading includes every rival city, seen or not, so the
//!    sphere veto (which guards against cities the forecast cannot see)
//!    yields to it too.
//! 2. **The Governor.** Before the title loop, each city of ours with no
//!    Governor seated that would revolt within the forecast horizon, and
//!    that a Governor would turn to gaining, gets one, the nearest flip
//!    first: a new appointment if a title is free (Victor first, who
//!    establishes in three turns and defends a border city, else the plan's
//!    least-wanted Governor), else an unseated Governor, else one moved from
//!    a city other than the capital that keeps gaining Loyalty without it.
//!    The plan's first Governor never moves.
//!
//! Step 1 waits for a Settler of ours to have walked
//! [`GOVERNOR_STRANDED_STANDARD`] standard turns: a seat whose Settlers find
//! safe ground founds where it did. Step 2 does not wait: the Settler that
//! founded the city is gone by the next turn, and a city a Governor would
//! save is worth one whoever founded it.
//!
//! A Governor's cover is 8 plus `governor_loyalty`. Postable Governors:
//! unspent titles, unseated Governors, and Governors seated outside the
//! capital in a city at 90 Loyalty or more that gains Loyalty without them.
//! Off, every path is byte-identical.

use super::*;
use crate::game::GovernorState;

/// Loyalty a turn a covered site keeps after its Governor: room for the
/// rival cities that grow while the new city does.
pub(super) const FRONTIER_GOVERNOR_MARGIN: f64 = 2.0;

/// Standard turns a Settler of ours walks before the gene acts.
pub(super) const GOVERNOR_STRANDED_STANDARD: u32 = 12;

/// A donor city keeps at least this much Loyalty for its Governor to leave.
const DONOR_MIN_LOYALTY: f64 = 90.0;

impl AdvancedAi {
    /// Whether a Settler of ours has walked [`GOVERNOR_STRANDED_STANDARD`]
    /// standard turns (`settler_walk_started`).
    pub(super) fn frontier_settler_stranded(&self, g: &Game, pid: usize) -> bool {
        let patience = g.standard_duration(GOVERNOR_STRANDED_STANDARD);
        self.settler_walk_started.iter().any(|(uid, started)| {
            g.units
                .get(uid)
                .is_some_and(|unit| unit.owner == pid && unit.kind == "settler")
                && g.turn.saturating_sub(*started) >= patience
        })
    }

    /// Loyalty a turn an established Governor adds to its city.
    pub(super) fn governor_loyalty_cover(g: &Game, pid: usize) -> f64 {
        8.0 + g.policy_effect(pid, crate::name!("governor_loyalty"))
    }

    /// Whether a Governor sits in `cid`.
    fn city_has_governor(g: &Game, pid: usize, cid: u32) -> bool {
        g.players[pid]
            .governor_roster
            .values()
            .any(|state| state.city == Some(cid))
    }

    /// A seated Governor that may leave its city: outside the capital, the
    /// city full enough and still gaining Loyalty without it.
    fn governor_may_leave(g: &Game, pid: usize, state: &GovernorState) -> bool {
        state.disabled_until <= g.turn
            && state
                .city
                .and_then(|cid| g.cities.get(&cid))
                .is_some_and(|city| {
                    city.owner == pid
                        && !city.is_capital
                        && city.loyalty >= DONOR_MIN_LOYALTY
                        && g.city_loyalty_per_turn(city) - Self::governor_loyalty_cover(g, pid)
                            >= 0.0
                })
    }

    /// Governors this seat could post to a frontier city now. See the module.
    pub(super) fn postable_governors(g: &Game, pid: usize) -> usize {
        let roster = &g.players[pid].governor_roster;
        g.governor_titles_available(pid)
            + roster
                .values()
                .filter(|state| {
                    (state.city.is_none() && state.disabled_until <= g.turn)
                        || Self::governor_may_leave(g, pid, state)
                })
                .count()
    }

    /// Cities of ours with no Governor that would revolt within the forecast
    /// horizon and that a Governor would turn to gaining Loyalty, the nearest
    /// flip first: `(city, turns to flip)`.
    pub(super) fn frontier_cities_needing_a_governor(g: &Game, pid: usize) -> Vec<(u32, f64)> {
        let cover = Self::governor_loyalty_cover(g, pid);
        let mut cities: Vec<(u32, f64)> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| !Self::city_has_governor(g, pid, *cid))
            .filter_map(|cid| {
                let city = &g.cities[&cid];
                let rate = g.city_loyalty_per_turn(city);
                (rate < -f64::EPSILON && rate + cover > 0.0)
                    .then(|| (cid, city.loyalty / -rate))
                    .filter(|(_, turns)| *turns <= SETTLE_TARGET_LOYALTY_RISK_TURNS)
            })
            .collect();
        cities.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        cities
    }

    /// `governor-holds-the-frontier-site`: whether a city founded at `site`
    /// stands with a Governor posted to it. False with the gene off, on the
    /// live host for a plot it has not measured, and when no Governor is free.
    pub(super) fn governor_holds_the_site(
        &self,
        g: &Game,
        pid: usize,
        site: Pos,
        forecast: &SiteForecast,
    ) -> bool {
        // On the live host only a plot the host measured: its reading holds
        // every rival city, seen or not. A native board's forecast already
        // sees every city.
        let measured = g.native_settlement_pressure(pid, site).is_some();
        if !self.governor_holds_the_frontier_site
            || (!measured && !g.host_observed.is_empty())
            || !self.frontier_settler_stranded(g, pid)
        {
            return false;
        }
        let covered =
            Self::site_forecast_revolt(g, pid, site, forecast).is_none_or(|(per_turn, _)| {
                -per_turn + FRONTIER_GOVERNOR_MARGIN <= Self::governor_loyalty_cover(g, pid)
            });
        covered
            && Self::postable_governors(g, pid)
                > Self::frontier_cities_needing_a_governor(g, pid).len()
    }

    /// See the module, step 2. Runs before the title loop.
    pub(super) fn post_frontier_governors(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.governor_holds_the_frontier_site {
            return;
        }
        let strategy = self.governor_title_strategy(g, pid, plan.strategy);
        let priority = self.governor_priority_for(g, pid, strategy);
        // The plan's first Governor keeps its post: a Pingala or Magnus does
        // its work in the empire's best city, not in a new one.
        let primary = priority.first().copied().unwrap_or_default();
        for (cid, turns) in Self::frontier_cities_needing_a_governor(g, pid) {
            let name = g.cities[&cid].name.clone();
            // A free title: Victor first (three turns to establish, and he
            // defends a border city), else the plan's least-wanted Governor.
            if g.governor_titles_available(pid) > 0 {
                let pick = std::iter::once("victor")
                    .chain(priority.iter().rev().copied())
                    .find(|governor| {
                        *governor != primary
                            && g.rules.governors.contains_key(*governor)
                            && !g.players[pid].governor_roster.contains_key(*governor)
                    });
                if let Some(governor) = pick {
                    if g.apply(
                        pid,
                        &Action::AppointGovernor {
                            governor: Name::new(governor),
                            city: cid,
                        },
                    )
                    .is_ok()
                    {
                        think!(self.journal(), Government, Decision,
                               "{} takes {name}, which is losing Loyalty", plain(governor);
                               "governor-holds-the-frontier-site: it revolts in about {:.0} turns \
                                and a Governor's {:.0} a turn turns it",
                               turns.ceil(), Self::governor_loyalty_cover(g, pid));
                        continue;
                    }
                }
            }
            // An unseated Governor, else one whose city keeps gaining without it
            // (the most loyal donor first); never the plan's first Governor.
            let mover = g.players[pid]
                .governor_roster
                .iter()
                .filter(|(governor, _)| governor.as_str() != primary)
                .filter(|(_, state)| state.city.is_none() && state.disabled_until <= g.turn)
                .map(|(governor, _)| (governor.to_string(), f64::INFINITY))
                .chain(
                    g.players[pid]
                        .governor_roster
                        .iter()
                        .filter(|(governor, _)| governor.as_str() != primary)
                        .filter(|(_, state)| Self::governor_may_leave(g, pid, state))
                        .map(|(governor, state)| {
                            let donor = &g.cities[&state.city.unwrap()];
                            (governor.to_string(), g.city_loyalty_per_turn(donor))
                        }),
                )
                .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
                .map(|(governor, _)| governor);
            let Some(governor) = mover else {
                continue;
            };
            if g.apply(
                pid,
                &Action::ReassignGovernor {
                    governor: Name::new(&governor),
                    city: cid,
                },
            )
            .is_ok()
            {
                think!(self.journal(), Government, Decision,
                       "{} moves to {name}, which is losing Loyalty", plain(&governor);
                       "governor-holds-the-frontier-site: it revolts in about {:.0} turns \
                        and a Governor's {:.0} a turn turns it",
                       turns.ceil(), Self::governor_loyalty_cover(g, pid));
            }
        }
    }
}

#[cfg(test)]
mod tests;
