//! Inside `settle-sooner`: the lead scout surveys the next city site.
//!
//! ## Why
//!
//! A Settler asks a Loyalty forecast before it walks and again each turn of
//! the walk (`settle_site_frontier_loyalty_verdict`). On the live mirror the
//! forecast reads the host's own nearby-city pressure and the rival ground on
//! the board, and both hold only what the seat has seen.
//!
//! The owner's five-player hot seat game `p5-pericles-20261204T0221Z` (Online
//! speed), Macedon, capital Pella at civ6 (20, 9), resumed from its turn-10
//! save four times on 2026-12-04:
//!
//! - `settle-check-base_10`: a unit saw the Netherlands' ground at civ6
//!   (18, 17) on turn 16. On turn 19 the Settler refused civ6 (20, 13),
//!   (21, 13) and (22, 13), "the native nearby-city pressure would leave the
//!   city losing 6.0 Loyalty a turn", and founded at civ6 (18, 6): +17 a turn.
//! - `settle-check-fogb_10`: nobody looked south. The Settler left on turn 15
//!   for civ6 (22, 13), "worth 117.5", and founded at civ6 (20, 13) on turn
//!   21. The city read -2.6 Loyalty that turn, -8.4 on turn 30 and -17.2 in
//!   the Dark Age on turn 31. The Netherlands' ground was first seen on turn
//!   29, three tiles south of the city; their city stands four tiles from it.
//! - From the turn-20 save, twice (`settle-check-base_20x`, `-fogb_20x`): the
//!   Settler was already walking, founded at civ6 (21, 13) on turn 22, the
//!   Netherlands were met on turn 26 and the city was lost on turn 33.
//!
//! In each game the seat's Scout stood ten tiles north-west of the capital on
//! turn 10. The ground it never looked at lay four to eight tiles south.
//!
//! ## What it changes
//!
//! With `settle-sooner` on, the one lead scout (the unit that would follow a
//! rival lead) takes the fog round a city site before any other goal:
//!
//! - the sites are each walking Settler's destination, then the best site
//!   the capital's next Settler would be given that the Loyalty forecast
//!   passes ([`AdvancedAi::site_survey_plans`]: while the capital stands
//!   alone, and after that while a city has a Settler in its queue, up to
//!   [`SITE_SURVEY_CITY_LIMIT`] cities);
//! - the goal is fog within [`SITE_SURVEY_RADIUS`] tiles of the site that
//!   borders ground a charted walk reaches (`BasicAi::charted_fog_frontier`),
//!   held while it stands and picked by that walk
//!   (`BasicAi::charted_lead_goal`);
//! - a site with no such fog left is surveyed, and the next is read. With
//!   none the scout follows its lead or the ordinary sweep as before.
//!
//! Nothing holds the Settler: what the scout uncovers reaches the forecast
//! the Settler already asks every turn.
//!
//! ## What it costs
//!
//! The first build read five tiles round the site and planned a survey
//! whenever the seat had fewer than four cities. The real game from the
//! turn-10 save (`settle-check-fogd_10x`): the Scout looked south on turns 10
//! to 16, the Settler refused the three southern sites on turn 19, and
//! Macedon held three cities at +17 Loyalty on turn 34. A fog-honest engine
//! screen (64 maps, 256 seat-openings of 40 turns, against the same rules
//! without the survey) read that build at 16.8 fewer tiles seen by turn 40
//! (-23.2 to -10.7) and 0.30 fewer majors met (-0.4 to -0.1), with the third
//! city 1.0 turns sooner (-1.8 to -0.1): a scout that surveys site after site
//! does not leave home. So the disk is three tiles (the scout sees two past
//! the fog it walks to, and a rival city four to six tiles from the site has
//! ground inside that), and after the second city a survey is planned only
//! while a Settler is due.

use super::*;

/// How far round a city site the survey reads. The scout sees two tiles past
/// the fog it walks to, so the ground within five tiles of the site is seen:
/// the forecast's own `UNRESOLVED_MAJOR_BORDER_RADIUS`, inside which a rival
/// city presses a new city from its first turn.
pub(super) const SITE_SURVEY_RADIUS: i32 = 3;

/// The seat plans a survey for its first cities only: past them its own
/// cities press every near site and its neighbours are on the board. A
/// walking Settler's destination is surveyed at any size.
pub(super) const SITE_SURVEY_CITY_LIMIT: usize = 4;

/// How many of the capital's ranked sites are asked the Loyalty forecast for
/// the one to plan a survey round.
const SITE_SURVEY_PLANNED_TRIES: usize = 4;

impl AdvancedAi {
    /// The sites the survey reads, in order: each walking Settler's
    /// destination, then the site the capital's next Settler would be given.
    pub(super) fn site_survey_sites(&self, g: &Game, pid: usize) -> Vec<Pos> {
        let mut sites: Vec<Pos> = self
            .settler_targets
            .iter()
            .filter(|(uid, _)| g.units.get(uid).is_some_and(|unit| unit.owner == pid))
            .map(|(_, site)| *site)
            .collect();
        if !Self::site_survey_plans(g, pid) {
            return sites;
        }
        let cities = g.player_city_ids(pid);
        let Some(capital) = cities
            .iter()
            .find(|cid| g.cities[cid].is_capital)
            .or(cities.first())
            .map(|cid| g.cities[cid].pos)
        else {
            return sites;
        };
        let refused = |site: Pos| {
            if self.base.loyalty_rate_alarm {
                self.settle_site_loyalty_verdict(g, pid, site)
            } else {
                self.settle_site_frontier_loyalty_verdict(g, pid, site)
            }
            .is_some()
        };
        let planned = self
            .settle_sites(g, pid, capital, 8)
            .into_iter()
            .map(|(site, _)| site)
            .take(SITE_SURVEY_PLANNED_TRIES)
            .find(|site| !refused(*site));
        if let Some(site) = planned {
            if !sites.contains(&site) {
                sites.push(site);
            }
        }
        sites
    }

    /// Whether the seat surveys a site for a Settler that is not yet walking:
    /// while its capital stands alone (the scout is at home and the first
    /// Settler is the next thing the capital trains), and after that while a
    /// city has a Settler in its queue, below [`SITE_SURVEY_CITY_LIMIT`].
    pub(super) fn site_survey_plans(g: &Game, pid: usize) -> bool {
        let cities = g.player_city_ids(pid);
        let training = |cid: &u32| {
            g.cities[cid]
                .queue
                .iter()
                .any(|item| matches!(item, Item::Unit { unit } if *unit == "settler"))
        };
        cities.len() < SITE_SURVEY_CITY_LIMIT && (cities.len() == 1 || cities.iter().any(training))
    }

    /// The fog the lead scout walks to next round a city site, if a site is
    /// left to survey. See the module note.
    pub(super) fn site_survey_goal(&self, g: &Game, pid: usize, uid: u32) -> Option<Pos> {
        if !self.settle_sooner || !self.base.charted_fog_goal {
            return None;
        }
        // The Board's capital reconnaissance keeps its unit.
        let assigned = self.objective_board_state.forces.iter().any(|force| {
            matches!(
                force.objective_key,
                crate::ai::advanced::objective_board::ObjectiveKey::FindCapital(_)
            ) && force.units.contains(&uid)
        });
        if assigned {
            return None;
        }
        // One scout surveys; any other keeps the ordinary sweep.
        let lead = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|other| self.distance_scout_available(g, pid, *other));
        if lead != Some(uid) {
            return None;
        }
        let frontier = self.base.charted_fog_frontier(g, pid, uid)?;
        let retired: Vec<Pos> = self
            .base
            .explore_dead
            .borrow()
            .get(&uid)
            .map(|goals| {
                goals
                    .iter()
                    .filter(|(_, expiry)| **expiry > g.turn)
                    .map(|(pos, _)| *pos)
                    .collect()
            })
            .unwrap_or_default();
        // The memo holds the sites for this turn and this much of the board:
        // the ranking and the forecast behind them are asked once, not once
        // for every step the scout takes.
        let key = (g.turn, pid, g.players[pid].explored.len());
        let memo = self.base.site_survey_memo.borrow().clone();
        let sites = match memo {
            Some((held, sites)) if held == key => sites,
            _ => {
                let sites = self.site_survey_sites(g, pid);
                *self.base.site_survey_memo.borrow_mut() = Some((key, sites.clone()));
                sites
            }
        };
        sites.into_iter().find_map(|site| {
            let candidates: Vec<Pos> = frontier
                .keys()
                .copied()
                .filter(|pos| g.wdist(site, *pos) <= SITE_SURVEY_RADIUS && !retired.contains(pos))
                .collect();
            self.base.charted_lead_goal(g, pid, uid, &candidates)
        })
    }
}

#[cfg(test)]
mod tests;
