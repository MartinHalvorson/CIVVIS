//! The selected Science beeline may cross the rolling research window.
//!
//! The ordinary window keeps useful old branches in view. An explicitly
//! assigned Science seat already bypasses it for a legal victory milestone;
//! this opt-in also admits its legal prerequisite steps. Goal precedence and
//! the existing prerequisite scorer continue to decide what is researched.
//! An adaptive seat facing a rival space race can recover a Rocketry chain
//! that the window excluded entirely.

use super::{AdvancedAi, VictoryTarget};
use crate::game::Game;
use crate::name::Name;

impl AdvancedAi {
    pub(super) fn admit_science_chain_steps(
        &self,
        g: &Game,
        pid: usize,
        victory_goal: Option<&str>,
        selected_goal: Option<&str>,
        available: &mut Vec<Name>,
    ) {
        let Some(goal) = selected_goal else { return };
        if !self.science_chain_crosses_window || !g.victory_conditions.science {
            return;
        }
        match self.victory_target {
            Some(VictoryTarget::Science) if victory_goal == Some(goal) => {}
            // Greece 20261215T123133Z took Ballistics and Castles on turns
            // 124 and 127 with both Flight and Replaceable Parts available.
            // Rocketry starts a Spaceport build. Later research can overlap
            // that work, so keep the usual window once the port is unlocked.
            None if goal == "rocketry"
                && !g.victory_conditions.diplomatic
                && !g.victory_conditions.religious
                && !available
                    .iter()
                    .any(|tech| self.tech_leads_to(g, tech, goal))
                && Self::rocketry_race_signal(g, pid).is_some() => {}
            _ => return,
        }
        for tech in g.available_techs(pid) {
            if self.tech_leads_to(g, &tech, goal) && !available.contains(&tech) {
                available.push(tech);
            }
        }
    }
}

#[cfg(test)]
mod tests;
