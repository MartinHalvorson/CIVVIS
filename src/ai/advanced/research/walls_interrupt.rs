//! Native capital warnings must not wait for an unrelated technology to finish.
//! Use the existing host research bank and eligibility contract to retain its work.
//!
//! A border city's warning did wait. `frontier-walls-before-the-surprise` named
//! Masonry the research goal, and a goal takes the slot only when it is empty.
//! In the filmed game `rhai5-ffa-20261226T121245Z` Mongolia, five times our
//! power, stood Warriors five tiles from Taiyuan on turn 53. The seat finished
//! Buttress first, learned Mining on 62 and Masonry on 63, and had walls in two
//! of five cities when the war came on 66. In 156 filmed Hot Seat seats Masonry
//! was missing 21 times when such a rival came within eight tiles, and ten of
//! those waited five turns or more for it.
use super::*;

/// Turns left under which the technology under way is finished first.
const NEARLY_LEARNED_TURNS: f64 = 2.0;

impl AdvancedAi {
    /// The next step toward Masonry when a border city's warning reads and
    /// something unrelated is under way.
    pub(super) fn frontier_walls_research_switch(&self, g: &Game, pid: usize) -> Option<Name> {
        self.frontier_walls_research_goal(g, pid)?;
        self.masonry_step_over_the_tech_under_way(g, pid)
    }

    /// Mining, or Masonry once Mining is known, where it may replace the
    /// technology under way, which keeps the work put into it. `None` while
    /// that technology is on the way to Masonry or to Archery, or has at most
    /// [`NEARLY_LEARNED_TURNS`] turns left, and where the live host has not
    /// confirmed the switch.
    pub(in crate::ai::advanced) fn masonry_step_over_the_tech_under_way(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<Name> {
        let masonry = crate::name!("masonry");
        let techs = &g.players[pid].techs;
        let current = g.players[pid].research.as_deref()?;
        if current == masonry.as_str()
            || self.tech_leads_to(g, current, masonry.as_str())
            || current == "archery"
            || (current == "animal_husbandry" && !techs.contains(&crate::name!("archery")))
        {
            return None;
        }
        let to_pay = g.host_remaining_research_cost(pid, Name::new(current));
        let left = to_pay
            .unwrap_or_else(|| (g.tech_cost(current) - g.players[pid].research_progress).max(0.0));
        if left <= Self::war_science_per_turn(g, pid) * NEARLY_LEARNED_TURNS {
            return None;
        }
        let step = if techs.contains(&crate::name!("mining")) {
            masonry
        } else {
            crate::name!("mining")
        };
        if !g.available_techs(pid).contains(&step) {
            return None;
        }
        if g.host_research_quotes.contains_key(&pid)
            && (!g.host_research_prerequisites_revealed(step)
                || g.host_can_research(pid, step) != Some(true)
                || to_pay.is_none()
                || g.host_remaining_research_cost(pid, step).is_none())
        {
            return None;
        }
        Some(step)
    }

    pub(super) fn capital_walls_research_switch(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<&'static str> {
        let current = g.players[pid].research.as_deref()?;
        let goal = crate::name!("masonry");
        if self.capital_walls_research_threat(g, pid).is_none()
            || g.players[pid].techs.contains(&goal)
            || current == goal.as_str()
            || self.tech_leads_to(g, current, goal.as_str())
            || !g.host_research_prerequisites_revealed(goal)
            || g.host_can_research(pid, goal) != Some(true)
            || !g.available_techs(pid).contains(&goal)
            || g.host_remaining_research_cost(pid, Name::new(current))
                .is_none()
            || g.host_remaining_research_cost(pid, goal).is_none()
        {
            return None;
        }
        Some("masonry")
    }
}

#[cfg(test)]
mod tests;
