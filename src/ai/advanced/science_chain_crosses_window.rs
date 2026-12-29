//! The selected Science beeline may cross the rolling research window.
//!
//! The ordinary window keeps useful old branches in view. An explicitly
//! assigned Science seat already bypasses it for a legal victory milestone;
//! this opt-in also admits its legal prerequisite steps. Goal precedence and
//! the existing prerequisite scorer continue to decide what is researched.
//! An adaptive seat facing a rival space race can recover a Rocketry chain
//! that the window excluded entirely.

use super::science_threat_denial::SCIENCE_THREAT_TECH_LEAD;
use super::{AdvancedAi, VictoryTarget};
use crate::game::Game;
use crate::name::Name;

/// The world era (0 = Ancient) from which a technology lead opens the race:
/// the Industrial era, when Rocketry's own prerequisites (Sanitation, Steam
/// Power) start to be researched.
const ROCKETRY_RACE_WORLD_ERA: usize = 4;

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
        let large_nobarb = self.large_no_barbarians_planning_game(g);
        if !(self.science_chain_crosses_window || large_nobarb) || !g.victory_conditions.science {
            return;
        }
        match self.victory_target {
            Some(VictoryTarget::Science) if victory_goal == Some(goal) => {}
            _ if large_nobarb
                && victory_goal == Some(goal)
                && (self.raced_target() == Some(VictoryTarget::Science)
                    || self.science_drive_active()) => {}
            // Greece 20261215T123133Z took Ballistics and Castles on turns
            // 124 and 127 with both Flight and Replaceable Parts available.
            // Rocketry starts a Spaceport build. Later research can overlap
            // that work, so keep the usual window once the port is unlocked.
            None if goal == "rocketry"
                && !g.victory_conditions.diplomatic
                && (!g.victory_conditions.religious || large_nobarb)
                && !available
                    .iter()
                    .any(|tech| self.tech_leads_to(g, tech, goal))
                && Self::rocketry_race_open(g, pid) => {}
            _ => return,
        }
        for tech in g.available_techs(pid) {
            if self.tech_leads_to(g, &tech, goal) && !available.contains(&tech) {
                available.push(tech);
            }
        }
    }

    /// The host's public technology count for `pid`.
    fn rocketry_race_public_techs(g: &Game, pid: usize) -> usize {
        g.observed_public_empire_stats
            .get(&pid)
            .and_then(|stats| stats.techs)
            .unwrap_or(g.players[pid].techs.len())
    }

    /// Whether the space race is on for `pid`: a rival has landed a space
    /// project, shows a Spaceport, or (from the Industrial era) leads us by
    /// [`SCIENCE_THREAT_TECH_LEAD`] technologies.
    fn rocketry_race_open(g: &Game, pid: usize) -> bool {
        if g.players.iter().any(|rival| {
            rival.id != pid
                && rival.alive
                && rival.is_major()
                && Self::science_denial_stages(g, rival.id) > 0
        }) {
            return true;
        }
        let ours = Self::rocketry_race_public_techs(g, pid);
        g.players.iter().any(|rival| {
            rival.id != pid
                && rival.alive
                && rival.is_major()
                && !g.shares_the_win(pid, rival.id)
                && g.has_met(pid, rival.id)
                && (Self::science_denial_pad(g, pid, rival.id).is_some()
                    || (g.world_era >= ROCKETRY_RACE_WORLD_ERA
                        && Self::rocketry_race_public_techs(g, rival.id)
                            >= ours + SCIENCE_THREAT_TECH_LEAD))
        })
    }
}

#[cfg(test)]
mod tests;
