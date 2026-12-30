//! A native queued path can outlive the revelation that made it obsolete.
//! Reopen only the next committed launch milestone or its sole missing
//! direct prerequisite. The ordinary research priority ladder must select
//! both that goal and that exact step before the incumbent is replaced.
use super::*;

impl AdvancedAi {
    pub(super) fn revealed_launch_research_switch(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<(&'static str, Name)> {
        if !(self.revealed_launch_tech_takes_the_slot || self.large_no_barbarians_planning_game(g))
        {
            return None;
        }
        let current = g.players[pid].research.as_deref()?;
        let goal = self.science_endgame_research_goal(g, pid)?;
        let goal_name = Name::new(goal);
        if current == goal
            || self.tech_leads_to(g, current, goal)
            || !g.host_research_prerequisites_revealed(goal_name)
            || g.host_remaining_research_cost(pid, Name::new(current))
                .is_none()
            || g.host_remaining_research_cost(pid, goal_name).is_none()
        {
            return None;
        }
        let step = if g.host_can_research(pid, goal_name)? {
            goal_name
        } else {
            // civvis-t11-20261206T060847Z, t177. After Advanced AI
            // was selected, Firaxis revealed that Offworld Mission needed
            // Advanced Power Cells alone. Waiting for Advanced AI to finish
            // cost three turns. Only leave a randomized sibling for a
            // revealed branch, never a fixed technology on another road.
            if !matches!(goal, "smart_materials" | "offworld_mission")
                || g.rules.techs.get(current)?.random_costs.is_empty()
            {
                return None;
            }
            let mut missing = g.rules.techs[goal]
                .requires
                .iter()
                .copied()
                .filter(|tech| !g.players[pid].techs.contains(tech));
            let parent = missing.next()?;
            if missing.next().is_some()
                || !g.host_research_prerequisites_revealed(parent)
                || g.host_can_research(pid, parent) != Some(true)
                || g.host_remaining_research_cost(pid, parent).is_none()
            {
                return None;
            }
            parent
        };
        g.available_techs(pid)
            .contains(&step)
            .then_some((goal, step))
    }
}

#[cfg(test)]
mod tests;
