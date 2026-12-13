//! Help a waiting Great Musician reach the Broadcast Center across the era window.

use super::*;

impl AdvancedAi {
    /// In civvis-t11-20261207T003440Z the host offered Flight on turn 135
    /// but older unfinished branches kept it outside the three-era window.
    /// Only cross that window if the musician's Radio request won the slot
    /// and no offered step in the normal window can make progress.
    pub(super) fn admit_musician_steps(&self, g: &Game, pid: usize, available: &mut Vec<Name>) {
        if g.victory_conditions.diplomatic
            || g.victory_conditions.religious
            || self.active_victory_target(g) != Some(VictoryTarget::Culture)
            || self.lane_lost
            || available.iter().any(|tech| {
                self.tech_leads_to(g, tech, "radio") && Self::host_offers_research(g, pid, *tech)
            })
        {
            return;
        }
        // The shared host-offer filter still runs before any selection.
        for tech in g.available_techs(pid) {
            if self.tech_leads_to(g, &tech, "radio") && !available.contains(&tech) {
                available.push(tech);
            }
        }
    }
}

#[cfg(test)]
mod tests;
