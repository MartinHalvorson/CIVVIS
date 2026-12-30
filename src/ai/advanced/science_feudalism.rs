//! Take Feudalism while the first wave of Builders can still use Serfdom.
//!
//! On the six Deity Science seats that reached Feudalism in the ledger
//! window of December 23–29 (through 05:24 UTC), Defensive Tactics and
//! Feudalism came 21 to 33 turns apart. All six took Drama and Poetry,
//! Theology, Recorded History, Civil Service and Divine Right in between.
//! On civvis-t11-20261229T042750Z the host offered Feudalism on turn 54.
//! The seat had it by turn 75. Four new four-charge Builders appeared
//! in between, two at cities training them on the preceding turn.
//!
//! This costs time toward the second government. Only move a civic the
//! seat can start immediately, below emergency and victory unlocks. Use
//! the existing completion check for Builders that are already queued.

use super::{AdvancedAi, Game, GrandStrategy, Name, StrategicPlan, VictoryTarget};

impl AdvancedAi {
    fn science_builder_window(&self, g: &Game, pid: usize) -> bool {
        let large_nobarb = self.large_no_barbarians_planning_game(g);
        let target = self.active_victory_target(g);
        let eligible_lane =
            target == Some(VictoryTarget::Science) || (large_nobarb && target.is_none());
        if !(self.science_feudalism_for_builders || large_nobarb)
            || self.lane_lost
            || !eligible_lane
        {
            return false;
        }
        let civics = &g.players[pid].civics;
        civics.contains(&crate::name!("political_philosophy"))
            && !civics.contains(&crate::name!("divine_right"))
            && !civics.contains(&crate::name!("exploration"))
            && !civics.contains(&crate::name!("reformed_church"))
            && g.player_city_ids(pid).len() >= 3
    }

    pub(super) fn science_feudalism_goal(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        available: &[Name],
    ) -> Option<&'static str> {
        (self.science_builder_window(g, pid)
            && plan.strategy != GrandStrategy::Recovery
            && plan.threatened_city.is_none()
            && available.contains(&crate::name!("feudalism")))
        .then_some("feudalism")
    }

    pub(super) fn science_times_serfdom(&self, g: &Game, pid: usize) -> bool {
        self.science_builder_window(g, pid)
            && g.players[pid].civics.contains(&crate::name!("feudalism"))
            && !g.host_policy_change_blocked(pid)
    }
}

#[cfg(test)]
mod tests;
