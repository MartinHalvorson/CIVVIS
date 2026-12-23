//! In a duel the rival can keep the only conversion route closed. Against
//! an opponent that kept declaring war, Sumeria reached 69 Apostles with
//! no converted enemy city. Keep a peaceful opening and our own offensive
//! intact. Once a defensive war persists, invest in a race we can finish.

use super::*;

impl AdvancedAi {
    pub(super) fn reconsider_religion_duel(&mut self, g: &Game, pid: usize) {
        let us = &g.players[pid];
        if !self.adaptive_early_victory
            || !self.religion_lane_hands_over
            || !self.victory_planning
            || self.victory_portfolio
            || self.forced_target_player.is_some()
            || self.victory_target != Some(VictoryTarget::Religion)
            || !g.victory_conditions.science
            || !g.victory_conditions.religious
            || !us.alive
            || us.team.is_some()
            || g.is_arena()
            || f64::from(g.turn) < g.game_speed.scale(80.0)
        {
            return;
        }
        let Some(faith) = us.religion.as_deref() else {
            return;
        };
        // The peace planner timestamps a transition from peace, excluding
        // our own declarations. An already active war on first observation
        // supplies no evidence about the aggressor.
        let mut rivals = g
            .players
            .iter()
            .filter(|p| p.id != pid && !p.is_minor && !p.is_barbarian && !p.is_free_city);
        let Some(rival) = rivals.next() else { return };
        if rivals.next().is_some()
            || !rival.alive
            || g.same_team(pid, rival.id)
            || !g.is_at_war(pid, rival.id)
            || g.civ_follows_religion(rival.id, faith)
        {
            return;
        }
        let Some(&since) = self.unchosen_war_since.get(&rival.id) else {
            return;
        };
        let turns = g.turn.saturating_sub(since);
        if turns < g.standard_duration(4) {
            return;
        }
        think!(self.journal(), Strategy, Strategy,
            "Switching the duel from Religion to Science";
            "adaptive-early-victory: the only rival declared war {} turns ago and still needs conversion", turns);
        self.retarget(VictoryTarget::Science);
    }
}

#[cfg(test)]
mod tests;
