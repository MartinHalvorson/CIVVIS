//! Keep the selected Culture technology reachable across the research era window.

use super::*;

impl AdvancedAi {
    /// Called only when Culture already owns the research decision. In
    /// civvis-t11-20261207T003440Z the host offered Flight on turn 135 and
    /// Computers on 162. Older unfinished branches kept both outside the
    /// three-era window, leaving the scorer with no step toward the goal.
    pub(super) fn tourism_research_goal(
        &self,
        g: &Game,
        pid: usize,
        available: &mut Vec<Name>,
    ) -> Option<&'static str> {
        let goal = ["printing", "radio", "computers"]
            .into_iter()
            .find(|tech| !g.players[pid].techs.contains(&Name::new(tech)))?;
        if !g.victory_conditions.diplomatic
            && !g.victory_conditions.religious
            && self.active_victory_target(g) == Some(VictoryTarget::Culture)
            && !self.lane_lost
            && !available.iter().any(|tech| {
                self.tech_leads_to(g, tech, goal) && Self::host_offers_research(g, pid, *tech)
            })
        {
            // Preserve the usual prerequisite ordering while a step fits.
            // The shared host-offer filter still runs before any selection.
            for tech in g.available_techs(pid) {
                if self.tech_leads_to(g, &tech, goal) && !available.contains(&tech) {
                    available.push(tech);
                }
            }
        }
        Some(goal)
    }
}

#[cfg(test)]
mod tests;
