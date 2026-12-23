//! Two opt-in genes that bring the Statue of Liberty's road forward in a game
//! with the Diplomatic victory on.
//!
//! **Why (282 simulated Deity games against rivals calibrated to stock
//! Civilization VI, every victory on, 2026-12-23).** Our seat won 122, all by
//! Diplomacy. It lived through and lost 134 more, 110 of them to a rival's
//! Science victory at a median turn 162, and **118 of the 134 ended on 16 to
//! 19 of the twenty points**. The Statue of Liberty is four points. Of those
//! 118:
//!
//! - 77 had both the Harbor and Civil Engineering, and the civic came last;
//! - 11 had both and the Harbor came last;
//! - 30 never had both.
//!
//! Winning seats adopted Civil Engineering at a median turn 117, the losing
//! ones at 130. In 125 live games of 12-12 to 12-23 with the Diplomatic victory
//! on, a median 20 turns of Culture after turn 50 went to civics off its road
//! (Divine Right in 117 games, Theology 110, Diplomatic Service 67, The
//! Enlightenment 64, Colonialism 49).
//!
//! Three rules hold the civic back (`AdvancedAi::diplo_statue_civic_goal` and
//! its place in `research.rs`): it waits for a tier-two government civic, it
//! waits for the Harbor to stand or be queued, and it ranks below the match
//! point's Global Warming Mitigation (one point, an era-8 civic), the museum
//! and Cold War goals and the decisive window's unit civics.
//!
//! **`statue-civic-comes-first`.** From [`STATUE_ROAD_SOONER_STANDARD`] (turn
//! 60 on Online), a Science, Culture or Diplomatic seat whose wonder claim is
//! on names Civil Engineering as its civic goal, once a city of ours holds,
//! queues or can now build a Harbor that leaves the Statue a site. The goal
//! comes right after the first government and ahead of the three groups above.
//! Its road (Civil Service, Feudalism, Guilds, Medieval Faires, Humanism,
//! Mercantilism) is the government ladder's own, so what waits is Divine Right
//! and what follows Mercantilism. A Religious seat keeps its own civic order.
//!
//! **`statue-harbor-from-sixty`.** The Harbor claim of
//! `diplo-seat-statue-harbor-2` opens at the same turn 60 instead of 90 for a
//! Science, Culture or Religious seat.
//!
//! Off, or with the Diplomatic victory off, nothing changes.

use super::diplo_seat_statue_harbor_2::EVERY_LANE_STATUE_FROM_STANDARD;
use super::*;

/// Standard turns before either gene acts: 60 on Online.
pub(super) const STATUE_ROAD_SOONER_STANDARD: u32 = 90;

impl AdvancedAi {
    /// `statue-civic-comes-first`: Civil Engineering, or `None`. See the
    /// module.
    pub(super) fn statue_civic_comes_first_goal(
        &self,
        g: &Game,
        pid: usize,
    ) -> Option<&'static str> {
        if !self.statue_civic_comes_first
            || !g.victory_conditions.diplomatic
            || g.turn < g.standard_duration(STATUE_ROAD_SOONER_STANDARD)
            || self.active_victory_target(g) == Some(VictoryTarget::Religion)
            || g.players[pid]
                .civics
                .contains(&crate::name!("civil_engineering"))
            || !self.diplo_wonder_claim_on(g)
            || !Self::statue_still_open(g)
        {
            return None;
        }
        g.player_city_ids(pid)
            .into_iter()
            .any(|cid| {
                g.cities
                    .get(&cid)
                    .is_some_and(|city| Self::has_statue_harbor(g, city))
                    || Self::statue_harbor_site(g, pid, cid).is_some()
            })
            .then_some("civil_engineering")
    }

    /// The standard turn from which every racing lane reaches for the Statue:
    /// `diplo-seat-statue-harbor-2`'s own, or this module's under
    /// `statue-harbor-from-sixty`.
    pub(super) fn every_lane_statue_turn(&self) -> u32 {
        if self.statue_harbor_from_sixty {
            STATUE_ROAD_SOONER_STANDARD
        } else {
            EVERY_LANE_STATUE_FROM_STANDARD
        }
    }
}

#[cfg(test)]
mod tests;
