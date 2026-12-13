//! Keep the selected Culture technology reachable across the research era window.

use super::*;

pub(super) const GOALS: [&str; 3] = ["printing", "radio", "computers"];

impl AdvancedAi {
    /// In civvis-t11-20261207T003440Z the host offered Flight on turn 135
    /// and Computers on 162. Older unfinished branches kept both outside
    /// the three-era window. Check the goal after priorities are resolved
    /// because a waiting Great Musician can also request Radio.
    pub(super) fn admit_tourism_steps(
        &self,
        g: &Game,
        pid: usize,
        selected: Option<&str>,
        available: &mut Vec<Name>,
    ) {
        let Some(goal) = selected.filter(|goal| GOALS.contains(goal)) else {
            return;
        };
        if g.victory_conditions.diplomatic
            || g.victory_conditions.religious
            || self.active_victory_target(g) != Some(VictoryTarget::Culture)
            || self.lane_lost
            || available.iter().any(|tech| {
                self.tech_leads_to(g, tech, goal) && Self::host_offers_research(g, pid, *tech)
            })
        {
            return;
        }
        // The shared host-offer filter still runs before any selection.
        for tech in g.available_techs(pid) {
            if self.tech_leads_to(g, &tech, goal) && !available.contains(&tech) {
                available.push(tech);
            }
        }
    }
}

#[cfg(test)]
mod tests;
