//! `congress-cartography-leads-the-beeline`: a Congress seat on a research
//! goal that Cartography leads to takes the goal's Cartography branch first
//! while a living major is unmet.
//!
//! **Why (live T11/T12 Deity, Online, 6 majors, Diplomatic victory on).**
//! `congress-seat-charts-the-rivals` and `congress-cartography-outranks-the-plan`
//! price the way to Cartography for a seat that races the Congress, because
//! the ballot offers only majors it has met. Both act on the research
//! *score*, which only decides a turn no named goal owns. A named goal
//! (`research.rs`, the goal pick) takes the goal's **cheapest** legal step,
//! so a Rocketry or Seasteads beeline that runs through Cartography (cost
//! 600) takes every cheaper branch first and reaches it last:
//! - civvis-t12-20261206T034511Z (Science seat): `rocketry-before-the-landing`
//!   took Shipbuilding, Mathematics and Buttress (t110-121) and then, with
//!   Cartography one step away, Education (t128, cost 390 against 600);
//!   Rocketry's goal then gave way to a hidden-tree goal and Cartography came
//!   only at t161-172. Two of the five majors were never met (it won on 24
//!   points anyway).
//! - Of the 22 Diplomatic-on Deity games of 2026-12-04/06, 15 had
//!   Rocketry-goal picks before Cartography with a major unmet (14 Science
//!   seats and the Religion seat 171031Z), among them the losses 041353Z,
//!   064713Z, 065838Z, 112745Z, 171031Z and 174658Z; 112745Z, 171031Z and
//!   174658Z never met every major.
//!
//! **What the gene does.** While the Congress seat's charting research credit
//! is due (`AdvancedAi::congress_seat_charting_research_due`: the Diplomatic
//! victory on, from turn 70 Online, a living major unmet), the empire touches
//! the coast and Cartography is unknown, and the turn's research goal is one
//! **Cartography leads to**, the goal's step is the cheapest available
//! technology on the way to Cartography instead of the cheapest on the way to
//! the goal. Every such step is itself on the way to the goal, so the goal
//! costs the same research; only the order changes. A turn whose pick is a
//! direct pick (a defensive line, the ground army's recovery, a science
//! milestone or production step) or the hidden-tree opening is left alone, as
//! is a goal Cartography does not lead to (a war's modernization, Machinery,
//! Chemistry, a hidden future-era goal). Once every living major is met, nothing changes. Off,
//! nothing changes.

use super::*;

impl AdvancedAi {
    /// The goal step this gene takes on the way to `goal`: the cheapest
    /// available technology leading to Cartography, while the gene acts and
    /// Cartography leads to `goal`; `None` otherwise. See the module.
    pub(super) fn congress_cartography_beeline_step(
        &self,
        g: &Game,
        pid: usize,
        available: &[Name],
        goal: &str,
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
        let step = available
            .iter()
            .filter(|tech| self.tech_leads_to(g, tech, "cartography"))
            .min_by(|a, b| {
                self.beeline_step_cost(g, pid, a.as_str(), true)
                    .total_cmp(&self.beeline_step_cost(g, pid, b.as_str(), true))
                    .then(a.cmp(b))
            })
            .cloned()?;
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
