//! Choose an opening race before the adaptive seat has progress to compare.
//!
//! Early Diplomatic points and a Prophet are both scarce. A strategy chosen
//! only after points or conversions appear misses the decisions that earn
//! them. Use the ordinary targeted player for the chosen race so its research,
//! city queues and spending all follow the same plan. Once assigned, leave
//! changes to the existing handovers, including a lost Prophet race.

use super::*;

impl AdvancedAi {
    /// Called after releasing any assignment the lobby disabled, before the
    /// first reader of the target. Also serves a controller restarted in the
    /// opening. Never redirect an enabled assignment or a counter-campaign.
    pub(super) fn choose_early_victory(&mut self, g: &Game, pid: usize) {
        if !self.adaptive_early_victory
            || !self.victory_planning
            || self.victory_target.is_some()
            || self.forced_target_player.is_some()
            || self.victory_portfolio
            || g.world_era > 1
            || g.is_arena()
        {
            return;
        }
        // Use the game's clock. Durations such as a trade agreement scale
        // differently. Enter only during the first tenth and leave at least
        // four fifths of a normal game on the lobby's clock in total.
        let normal = g.game_speed.turn_limit();
        if g.turn > normal / 10 || g.turn_limit().is_none_or(|end| end < 4 * normal / 5) {
            return;
        }
        let us = &g.players[pid];
        if !us.alive || us.is_minor || us.is_barbarian {
            return;
        }
        // Only the public lobby size matters here, never the strength,
        // identity or location of a civilization we have yet to meet.
        let mut majors = 0;
        for player in g.players.iter().filter(|p| !p.is_minor && !p.is_barbarian) {
            if g.same_team(pid, player.id) {
                return;
            }
            majors += 1;
        }
        if majors < 4 {
            return;
        }
        let target = if g.victory_conditions.diplomatic {
            VictoryTarget::Diplomacy
        } else if g.victory_conditions.religious
            && (us.religion.is_some()
                || us.prophet_pending
                || (self.religion_lane_hands_over
                    && Self::religion_handover_lane(g).is_some()
                    && us.civ != "Kongo"
                    && !Self::religion_race_lost(g, pid)))
        {
            // Only risk a contested founding when we can switch out if the
            // last Prophet goes elsewhere. The model has a civilization but
            // no separate leader identity for Kongo, so do not presume its
            // leader can found without evidence of our own Prophet.
            VictoryTarget::Religion
        } else {
            return;
        };
        think!(self.journal(), Strategy, Strategy,
            "Opening on {}", target.as_str();
            "adaptive-early-victory: no assigned race, {} turns available for the opening plan", g.max_turns.saturating_sub(g.turn));
        self.retarget(target);
    }
}

#[cfg(test)]
mod tests;
