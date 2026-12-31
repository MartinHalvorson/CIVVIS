//! A native queued path can outlive the revelation that made it obsolete.
//! Reopen the next committed launch milestone or a confirmed prerequisite.
//! The research priority ladder must select both that goal and that exact
//! step before the incumbent is replaced.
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
            // cost three turns. Leave a randomized sibling only for
            // a revealed branch with a single missing parent.
            if !matches!(goal, "smart_materials" | "offworld_mission") {
                return None;
            }
            let missing: Vec<_> = g.rules.techs[goal]
                .requires
                .iter()
                .copied()
                .filter(|tech| !g.players[pid].techs.contains(tech))
                .collect();
            if missing.is_empty()
                || missing.iter().any(|&parent| {
                    !g.host_research_prerequisites_revealed(parent)
                        || g.host_can_research(pid, parent) != Some(true)
                        || g.host_remaining_research_cost(pid, parent).is_none()
                })
            {
                return None;
            }
            if !g.rules.techs.get(current)?.random_costs.is_empty() {
                let [parent] = missing.as_slice() else {
                    return None;
                };
                *parent
            } else if goal == "offworld_mission" {
                self.stalled_expedition_step(g, pid, Name::new(current), &missing)?
            } else {
                return None;
            }
        };
        g.available_techs(pid)
            .contains(&step)
            .then_some((goal, step))
    }

    /// On turn 159 of Series 5 Game 12 a launched expedition was stuck
    /// at 2/25 light-years. The host offered all four remaining parents
    /// of Offworld Mission, but kept researching Stealth Technology.
    /// With the slot free, Science chose Predictive Systems.
    fn stalled_expedition_step(
        &self,
        g: &Game,
        pid: usize,
        current: Name,
        parents: &[Name],
    ) -> Option<Name> {
        let flight = g.observed_public_empire_stats.get(&pid)?;
        let distance = flight.science_victory_points?;
        if !g.players[pid]
            .science_projects
            .contains("exoplanet_expedition")
            || flight.science_victory_points_per_turn? != 0.0
            || !(distance > 0.0 && distance < flight.science_victory_points_needed?)
            || !g.host_can_research(pid, current)?
        {
            return None;
        }
        // Finish a technology due this turn. Require every alternative
        // to be a necessary, immediately available step to the lasers.
        let science = Self::seat_science_per_turn(g, pid);
        let left = g.host_remaining_research_cost(pid, current)?;
        let available = g.available_techs(pid);
        if !(science > 0.0 && left > science)
            || parents.iter().any(|p| !available.contains(p))
            || g.host_research_eligibility
                .get(&pid)?
                .iter()
                .any(|(tech, can)| *can && *tech != current && !parents.contains(tech))
        {
            return None;
        }
        self.beeline_step(g, pid, GrandStrategy::Science, parents, true)
    }
}

#[cfg(test)]
mod tests;
