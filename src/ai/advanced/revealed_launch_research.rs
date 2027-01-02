//! A native queued path can outlive the revelation that made it obsolete.
//! Reopen the next committed launch milestone or a confirmed prerequisite.
//! The research priority ladder must select both that goal and that exact
//! step before the incumbent is replaced.
use super::*;

/// A detour with no more than this left of it, in turns of Science, is finished.
const DETOUR_TURNS_LEFT: f64 = 0.5;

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
        } else if !matches!(goal, "smart_materials" | "offworld_mission") {
            return None;
        } else if g.rules.techs.get(current)?.random_costs.is_empty() {
            self.detour_gives_way(g, pid, Name::new(current), goal_name)?
        } else {
            // civvis-t11-20261206T060847Z, t177. After Advanced AI
            // was selected, Firaxis revealed that Offworld Mission needed
            // Advanced Power Cells alone. Waiting for Advanced AI to finish
            // cost three turns. Leave a randomized sibling only for
            // a revealed branch with a single missing parent.
            let missing: Vec<_> = g.rules.techs[goal]
                .requires
                .iter()
                .copied()
                .filter(|tech| !g.players[pid].techs.contains(tech))
                .collect();
            let [parent] = missing.as_slice() else {
                return None;
            };
            if !g.host_research_prerequisites_revealed(*parent)
                || g.host_can_research(pid, *parent) != Some(true)
                || g.host_remaining_research_cost(pid, *parent).is_none()
            {
                return None;
            }
            *parent
        };
        g.available_techs(pid)
            .contains(&step)
            .then_some((goal, step))
    }

    /// A fixed technology off the road gives the slot to the next one on it, once
    /// the host has shown the whole road.
    ///
    /// On turn 159 of Series 5 Game 12 a launched expedition was stuck at 2/25
    /// light-years. The host offered all four remaining parents of Offworld
    /// Mission, but kept researching Stealth Technology. On turn 140 of Game 18
    /// Robotics had finished early and the host gave the slot to Stealth
    /// Technology itself, with Advanced Power Cells and Offworld Mission left to
    /// learn and the expedition on its way at one light-year a turn. Each turn on
    /// the detour is a turn later for every laser.
    fn detour_gives_way(&self, g: &Game, pid: usize, current: Name, goal: Name) -> Option<Name> {
        if !g.host_can_research(pid, current)? {
            return None;
        }
        // Finish a technology that is nearly done. What was spent on any other
        // stays with it.
        let science = Self::seat_science_per_turn(g, pid);
        let left = g.host_remaining_research_cost(pid, current)?;
        if !(science > 0.0 && left > DETOUR_TURNS_LEFT * science) {
            return None;
        }
        let road = Self::hidden_goal_road(g, pid, goal)?;
        let available = g.available_techs(pid);
        let steps: Vec<Name> = road
            .into_iter()
            .filter(|tech| {
                available.contains(tech)
                    && g.host_can_research(pid, *tech) == Some(true)
                    && g.host_remaining_research_cost(pid, *tech).is_some()
            })
            .collect();
        self.beeline_step(g, pid, GrandStrategy::Science, &steps, true)
    }
}

#[cfg(test)]
mod tests;
