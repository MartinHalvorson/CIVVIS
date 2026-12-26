//! `congress-cartography-leads-the-beeline`: a Congress seat on a research
//! goal that Cartography leads to takes the goal's Cartography branch first
//! while a living major is unmet.
//!
//! **Why (live T11/T12 Deity, Online, 6 majors, Diplomatic victory on).**
//! `congress-seat-charts-the-rivals` and `congress-cartography-outranks-the-plan`
//! price the way to Cartography for a seat that races the Congress, because
//! the ballot offers only majors it has met. Both act on the research score.
//! A named research goal (`research.rs`, the goal pick) reads that score only
//! through `beeline-orders-by-value`, and only among its own steps; without
//! it, the goal takes its cheapest step. And while
//! `statue-road-takes-celestial-navigation` still credits Celestial
//! Navigation, the Cartography credit stands down to 300 so the Statue's road
//! goes first; but a Rocketry goal never leads to Celestial Navigation, so
//! under that goal the stand-down only puts Cartography behind the goal's
//! other steps:
//! - civvis-t12-20261206T034511Z (Science seat, Real Strategy rivals; it never
//!   knew Celestial Navigation): `rocketry-before-the-landing` took
//!   Shipbuilding, Mathematics and Buttress (t110-121) and then, with
//!   Cartography one step away, Education (t128). Rocketry's goal then gave
//!   way to a hidden-tree goal and Cartography came only at t161-172. Two of
//!   the five majors were never met (it won on 24 points anyway).
//!
//! **What the gene does.** While the Congress seat's charting research credit
//! is due (`AdvancedAi::congress_seat_charting_research_due`: the Diplomatic
//! victory on, from turn 70 Online, a living major unmet), the empire touches
//! the coast and Cartography is unknown, and the turn's research goal is one
//! **Cartography leads to**, a goal pick that is not on the way to Cartography
//! gives way to a step that is: the best by research value under
//! `beeline-orders-by-value`, else the cheapest. Every such step is itself on
//! the way to the goal, so the goal costs the same research; only the order
//! changes. A goal pick already on the way to Cartography stands, as does one
//! the Statue's road credits. A turn whose pick is a direct pick (a defensive
//! line, the ground army's recovery, a science milestone or production step)
//! or the hidden-tree opening is left alone, as is a goal Cartography does not
//! lead to (a war's modernization, Machinery, Chemistry, a hidden future-era
//! goal). Once every living major is met, nothing changes. Off, nothing
//! changes.
//!
//! **Replayed** on 39 research choices of ten Diplomatic-on Deity games of
//! 2026-12-05/06 (each the turn's first state frame, from turn 70 to the live
//! Cartography, with fewer than five rivals met, where the live seat
//! journalled a pick toward Rocketry; the run's own genome plus both Congress
//! charting genes): the pick changes on 1, 034511Z t128 Education to
//! Cartography. The other 38 stand: 31 already on the way to Cartography or
//! Cartography itself, six of a seat with no coastal city (171031Z), and one
//! ground-army recovery pick (174658Z t94).

use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};

impl AdvancedAi {
    /// The goal step this gene puts in place of `goal_pick` on the way to
    /// `goal`: a step toward Cartography, while the gene acts, Cartography
    /// leads to `goal` and `goal_pick` is neither on the way to Cartography
    /// nor credited by the Statue's road; `None` otherwise. See the module.
    pub(super) fn congress_cartography_beeline_step(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        available: &[Name],
        goal: &str,
        goal_pick: Option<Name>,
    ) -> Option<Name> {
        if !self.congress_cartography_leads_the_beeline
            || goal == "cartography"
            || g.players[pid].techs.contains(&crate::name!("cartography"))
            || !self.congress_seat_charting_research_due(g, pid)
            || !self.tech_leads_to(g, "cartography", goal)
            || !BasicAi::empire_is_coastal(g, pid)
        {
            return None;
        }
        if goal_pick.is_some_and(|pick| {
            self.tech_leads_to(g, pick.as_str(), "cartography")
                || self.statue_road_research_value(g, pid, pick.as_str()) > 0.0
        }) {
            return None;
        }
        let steps: Vec<Name> = available
            .iter()
            .filter(|tech| self.tech_leads_to(g, tech, "cartography"))
            .cloned()
            .collect();
        let step = if self.beeline_orders_by_value {
            self.beeline_step(g, pid, strategy, &steps, true)
        } else {
            steps.iter().copied().min_by(|a, b| {
                self.beeline_step_cost(g, a.as_str(), true)
                    .chip_cmp(&self.beeline_step_cost(g, b.as_str(), true))
                    .then(a.cmp(b))
            })
        }?;
        let (unmet, _) = BasicAi::contact_fleet_missing_majors(g, pid);
        think!(self.journal(), Research, Detail,
               "Cartography's branch leads the {} beeline: {}", plain(goal), plain(&step);
               "congress-cartography-leads-the-beeline: {unmet} major(s) unmet and the \
                Congress ballot names only majors we have met; Cartography is on the way to \
                {}, so the goal costs the same research", plain(goal));
        Some(step)
    }
}

#[cfg(test)]
mod tests;
