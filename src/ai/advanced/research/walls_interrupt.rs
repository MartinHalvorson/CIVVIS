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

impl AdvancedAi {
    /// The next step toward Masonry when a border city's warning reads and
    /// something unrelated is under way.
    pub(super) fn frontier_walls_research_switch(&self, g: &Game, pid: usize) -> Option<Name> {
        self.frontier_walls_research_goal(g, pid)?;
        self.masonry_step_over_the_tech_under_way(g, pid)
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
