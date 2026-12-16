//! Choose an opening race before the adaptive seat has progress to compare.
//!
//! Early Diplomatic points and a Prophet are both scarce. A strategy chosen
//! only after points or conversions appear misses the decisions that earn
//! them. Use the ordinary targeted player for the chosen race so its research,
//! city queues and spending all follow the same plan. When the only other
//! way to win before the tally is to take every capital, or there is none,
//! open for Score. The duel planner can still take a winning offensive.
//! From four players, also open for Score if tourism is the only other
//! peaceful finish. In the six-player trial with Culture, Domination and
//! Score, most starts reached the turn limit. The points opening can
//! still defend against tourism by building up domestic Culture.
//! With only one or two rivals, start the Prophet race when we can switch
//! out of it. We need at most two foreign majorities to win, even in a
//! lobby that also allows Diplomacy.
//! In a larger game with both early races disabled, working towards
//! Science from the opening gives the first Campuses time to pay off.
//! Once assigned, leave changes to the existing handovers.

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
        let rules = &g.victory_conditions;
        // A points economy needs time to grow. More capitals to capture
        // make that plan at least as relevant as it is in a duel.
        let target = if majors >= 2
            && rules.score
            && !(rules.religious || rules.diplomatic || rules.science)
            && (!rules.culture || majors >= 4)
        {
            VictoryTarget::Score
        } else if majors >= 4 && rules.diplomatic {
            VictoryTarget::Diplomacy
        } else if majors >= 4 && !rules.religious && rules.science && rules.score {
            VictoryTarget::Science
        } else if majors >= 2
            && rules.religious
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
