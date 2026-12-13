//! Give the first worked Mines a head start on the Apprenticeship Eureka.

use super::super::science_road_builds::SCIENCE_ROAD_IMPROVEMENT_PREMIUM;
use super::*;

impl AdvancedAi {
    /// The usual Science planner waits until Apprenticeship is close and
    /// enough charges are in hand. A Mine under a citizen earns Production
    /// immediately, so a Builder can start the set while those charges are
    /// still being trained. Only pay what the existing planner did not pay.
    pub(super) fn worked_mine_head_start(
        &self,
        g: &Game,
        pid: usize,
        pos: Pos,
        improvement: &str,
    ) -> f64 {
        if improvement != "mine"
            || g.victory_conditions.diplomatic
            || g.victory_conditions.religious
            || self.lane_lost
            || !matches!(
                self.active_victory_target(g),
                Some(VictoryTarget::Science | VictoryTarget::Culture)
            )
            || g.map.tiles[&pos].improvement.is_some()
            || g.players[pid]
                .techs
                .contains(&crate::name!("apprenticeship"))
            || Self::boost_in_hand(g, pid, "apprenticeship", true)
        {
            return 0.0;
        }
        let Some(boost) = g
            .rules
            .techs
            .get("apprenticeship")
            .and_then(|t| t.boost.as_ref())
        else {
            return 0.0;
        };
        if boost.trigger != "improvement:mine" {
            return 0.0;
        }
        let (have, need) = g.boost_progress(pid, boost);
        if have >= need {
            return 0.0;
        }
        (SCIENCE_ROAD_IMPROVEMENT_PREMIUM - self.science_road_builder_premium(g, pos, improvement))
            .max(0.0)
    }
}

#[cfg(test)]
mod tests;
