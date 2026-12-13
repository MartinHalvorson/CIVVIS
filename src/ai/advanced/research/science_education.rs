//! Open Universities for existing Libraries before the early Harbor package.

use super::*;

impl AdvancedAi {
    pub(super) fn science_education_before_harbor(&self, g: &Game, pid: usize) -> bool {
        self.research_economy
            && self.active_victory_target(g) == Some(VictoryTarget::Science)
            && g.victory_conditions.science
            && !g.victory_conditions.diplomatic
            && !g.players[pid].techs.contains(&crate::name!("education"))
            && Self::education_ready_campus_cities(g, pid) > 0
    }
}
