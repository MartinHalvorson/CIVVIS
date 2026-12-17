//! Which Government Plaza tiers a peaceful Culture seat builds. See
//! [`AdvancedAi::native_culture_plaza_economy`].

use super::{AdvancedAi, VictoryTarget};
use crate::ai::BasicAi;
use crate::game::Game;

impl AdvancedAi {
    /// Peaceful Native Culture uses the Hall's expansion economy and the
    /// Agency's extra, stronger spy instead of buildings for conquest. Only
    /// a positive host quote activates this preference; headless play and
    /// Science's separate queue-displacement policy keep their existing gates.
    pub(super) fn native_culture_plaza_economy(&self, g: &Game, pid: usize) -> bool {
        if self.victory_target != Some(VictoryTarget::Culture)
            || self.lane_lost
            || g.players.iter().any(|p| {
                p.id != pid && p.alive && !p.is_minor && !p.is_barbarian && g.is_at_war(pid, p.id)
            })
        {
            return false;
        }
        g.player_city_ids(pid).into_iter().any(|cid| {
            BasicAi::plaza_building_item_for(g, pid, cid, true).is_some_and(|item| {
                g.host_production_turns(cid, &item)
                    .is_some_and(|turns| turns.is_finite() && turns > 0.0)
            })
        })
    }
}

#[cfg(test)]
mod tests;
