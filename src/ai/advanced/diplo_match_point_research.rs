//! `diplo-match-point-beelines-the-points`: a Diplomatic seat near its
//! victory researches Seasteads and adopts Global Warming Mitigation first.
//!
//! **Why.** Each is one Diplomatic Victory Point (`tech_seasteads_diplovp`,
//! `civic_mitigation_grant_diplovp`), and near the bar Congress stops paying:
//! live Emperor civvis-20261030T111154Z stood on 18 of 20 from t180 to its
//! loss to Culture at t213. At t200 every rival voted B on us, 19 votes, out
//! of the Favor's reach, and Global Warming Mitigation's point at t198 is what
//! held the 18. Seasteads never landed. The lane's research goal names it only
//! under a Diplomacy plan (`phase_specialization_active`); from t197 the plan
//! read Recovery and research went to Satellites, Electricity and Predictive
//! Systems.
//!
//! **What the gene does.** For an assigned Diplomatic seat that has not lost
//! its lane, on [`DIPLO_MATCH_POINT_DVP`] points or more: the research goal is
//! Seasteads until it is known, and the civic goal is Global Warming
//! Mitigation until it is adopted, whatever the plan says. Both slot in ahead
//! of the plan's own lane arms and behind the wartime, barbarian, endgame and
//! science-race goals.
//!
//! Off, below the bar, or for a seat not assigned Diplomacy, nothing changes.

use super::*;

/// Diplomatic Victory Points from which the seat buys its last points in
/// the trees. Four short: two Congress sessions' worth on a good day, and the
/// point at which rivals start to vote B on the leader.
pub(super) const DIPLO_MATCH_POINT_DVP: i64 = 16;

/// Once the Statue of Liberty is no longer open (already built or unavailable),
/// no four-point wonder jump remains and Civil Engineering cannot be displaced.
/// Start the Future-era Seasteads and Global Warming Mitigation climb from
/// fourteen points so Recovery detours do not strand the seat short of twenty.
pub(super) const DIPLO_POST_STATUE_MATCH_POINT_DVP: i64 = 14;

impl AdvancedAi {
    /// Diplomatic Victory Points still earnable from the tech and civic trees
    /// (Seasteads and Global Warming Mitigation, one point each).
    fn remaining_diplo_tree_points(g: &Game, pid: usize) -> i64 {
        let player = &g.players[pid];
        let seasteads = i64::from(!player.techs.contains(&crate::name!("seasteads")));
        let mitigation = i64::from(
            !player
                .civics
                .contains(&crate::name!("global_warming_mitigation")),
        );
        seasteads + mitigation
    }

    fn diplo_match_point(&self, g: &Game, pid: usize) -> bool {
        if !g.victory_conditions.diplomatic {
            return false;
        }
        let dvp = g.players[pid].dvp;
        let banked = self.diplo_finisher_banked_points(g, pid);
        // `every-lane-beelines-match-point-dvp`: any planning seat (any
        // assigned lane, including a lost lane) at match point climbs toward
        // Seasteads and Global Warming Mitigation unless its Exoplanet
        // Expedition is already flying. Exact no-op while off.
        if self.every_lane_beelines_match_point_dvp && self.plays_planning_rules() {
            let launched_exoplanet = g.players[pid]
                .science_projects
                .contains("exoplanet_expedition");
            if !launched_exoplanet {
                if dvp + banked >= DIPLO_MATCH_POINT_DVP {
                    return true;
                }
                if dvp >= DIPLO_POST_STATUE_MATCH_POINT_DVP && !Self::statue_still_open(g) {
                    return true;
                }
            }
        }
        if !self.diplo_match_point_beelines || self.lane_lost {
            return false;
        }
        if self.victory_target == Some(VictoryTarget::Diplomacy) {
            if dvp + banked >= DIPLO_MATCH_POINT_DVP {
                return true;
            }
            return dvp >= DIPLO_POST_STATUE_MATCH_POINT_DVP && !Self::statue_still_open(g);
        }
        // Any non-Diplomatic seat within unblockable tech/civic tree reach of
        // 20/20 (including a banked finisher Statue) takes Seasteads and/or
        // Global Warming Mitigation for an unblockable immediate win.
        let tree_points = Self::remaining_diplo_tree_points(g, pid);
        if self.victory_planning {
            tree_points > 0 && dvp + banked + tree_points >= crate::game::DIPLOMATIC_VICTORY_POINTS
        } else {
            tree_points > 0 && dvp + banked >= 19
        }
    }

    /// The research goal at a Diplomatic match point: Seasteads until known.
    pub(super) fn diplo_match_point_tech(&self, g: &Game, pid: usize) -> Option<&'static str> {
        (self.diplo_match_point(g, pid)
            && !g.players[pid].techs.contains(&crate::name!("seasteads")))
        .then_some("seasteads")
    }

    /// A seat that reached the Future era through Nuclear Fusion can still
    /// have Electricity and Flight outstanding. The rolling era window then
    /// hides the victory point even after the host offers it outright.
    pub(super) fn admit_offered_seasteads(
        &self,
        g: &Game,
        pid: usize,
        selected: Option<&str>,
        available: &mut Vec<Name>,
    ) {
        let point = crate::name!("seasteads");
        if selected == Some("seasteads")
            && g.victory_conditions.diplomatic
            && self.diplo_match_point_tech(g, pid) == selected
            && !available.contains(&point)
            && g.host_research_prerequisites_revealed(point)
            && g.host_can_research(pid, point) == Some(true)
            && g.available_techs(pid).contains(&point)
        {
            available.push(point);
        }
    }

    /// The civic goal at a Diplomatic match point: Global Warming Mitigation
    /// until adopted. With `statue-civic-before-the-match-point` it waits
    /// while the Statue of Liberty's Civil Engineering goal stands.
    pub(super) fn diplo_match_point_civic(&self, g: &Game, pid: usize) -> Option<&'static str> {
        (self.diplo_match_point(g, pid)
            && !g.players[pid]
                .civics
                .contains(&crate::name!("global_warming_mitigation"))
            && !self.statue_civic_goes_first(g, pid))
        .then_some("global_warming_mitigation")
    }
}

#[cfg(test)]
mod tests;
