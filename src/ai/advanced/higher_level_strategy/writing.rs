//! Compare a short Campus unlock with the time to reach Lumber Mills.

use super::*;

impl AdvancedAi {
    // Norway, 044030Z. At peace on turn 45 with 11 science remaining on
    // Writing, we took Horseback Riding and Construction for worked woods.
    // Writing finished on 70 and the first mill order came on 137.
    //
    // Drop only the optional production detour. The rest of the research
    // selector still handles military threats and the Science lane's own
    // Writing priority. Do not price a second boost on a host quote.
    pub(super) fn writing_before_mills(
        &self,
        g: &Game,
        pid: usize,
        science: f64,
        mill_cost: f64,
    ) -> bool {
        let writing = crate::name!("writing");
        if self
            .science_writing_before_the_luxury_goal(g, pid)
            .is_none()
            || !g.available_techs(pid).contains(&writing)
        {
            return false;
        }
        let cost = g
            .host_remaining_research_cost(pid, writing)
            .unwrap_or_else(|| g.tech_cost("writing"));
        cost > 0.0 && cost < mill_cost && cost <= science * g.game_speed.scale(4.0).max(1.0)
    }
}

#[cfg(test)]
mod tests;
