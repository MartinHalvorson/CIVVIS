//! `stalled-conquest-takes-science`: a Domination-target seat that holds no
//! rival's original capital by [`STALLED_CONQUEST_STANDARD`] plays Science.
//!
//! A Domination victory needs every rival capital. Live King, 11-01/02
//! (random-leader 6p Continents, the culture / religious / domination roll):
//! - Domination seats won 0 of 13 decided games and lost 8 to Science and 5
//!   to Culture, at a median tech gap of −5 at t150.
//! - Religion seats won 6 of 20, every one by Science, at a median gap of −6:
//!   `religion-lane-hands-over` retargets a seat that lost the Prophet race
//!   (closed near t47) to Science, so it plays the Science lane from then on.
//! - Of the 9 Domination seats with traces, 8 held no rival capital at t150
//!   and 9 held none at t100; the first capitals fell at t103, t172-211 or
//!   never, and none of those seats won.
//!
//! With the gene on, once the standard clock passes
//! [`STALLED_CONQUEST_STANDARD`] (live turn 119/120 at Online speed) **and**
//! `phase_specialization_active` has opened (aligning Emperor–Deity, where
//! `domination-specializes-earlier` does not apply and specialization opens at
//! halfway turn 125 instead of King's turn 100), if no city of ours is
//! a rival major's original capital, the seat retargets to Science (else
//! Culture). A duel with only Conquest and Score has an earlier decision:
//! after a quarter of a normal game, if we are at peace with no foothold
//! or military advantage, develop the empire for the score count. In
//! civvis-t12-20261215T174136Z the game ran all the way to that count.
//! The retarget is permanent. Off, nothing changes.

use super::*;

/// Standard turns after which a capital-less conquest hands over: live turn
/// 120 at the seat's Online speed.
pub(crate) const STALLED_CONQUEST_STANDARD: u32 = 180;

impl AdvancedAi {
    /// Whether any city of ours is a rival major's original capital. The
    /// engine keeps `is_capital` on a captured capital with its
    /// `original_owner` (the Domination check in `Game::transfer_city` reads
    /// capitals the same way).
    pub(super) fn holds_a_rival_capital(g: &Game, pid: usize) -> bool {
        g.player_city_ids(pid).into_iter().any(|cid| {
            let city = &g.cities[&cid];
            city.is_capital
                && city.original_owner != pid
                && g.players
                    .get(city.original_owner)
                    .is_some_and(|owner| !owner.is_minor && !owner.is_barbarian)
        })
    }

    /// The lane a stalled conquest takes: Science, else Culture.
    fn stalled_conquest_lane(g: &Game) -> Option<VictoryTarget> {
        [VictoryTarget::Science, VictoryTarget::Culture]
            .into_iter()
            .find(|lane| g.victory_conditions.is_enabled(lane.as_str()))
    }

    /// Give conquest its opening. Decide while investment can still pay
    /// back, without abandoning an ongoing assault or a winning buildup.
    fn stalled_duel_can_score(&self, g: &Game, pid: usize) -> bool {
        let v = &g.victory_conditions;
        if !(v.domination && v.score)
            || v.science
            || v.culture
            || v.religious
            || v.diplomatic
            || self.forced_target_player.is_some()
            || g.is_arena()
        {
            return false;
        }
        let normal = g.game_speed.turn_limit();
        if !(normal / 4..=normal / 3).contains(&g.turn)
            || g.turn_limit().is_none_or(|end| end < 4 * normal / 5)
            || !super::duel_lead_keeps_the_offensive::two_major_world(g, pid)
            || !Self::holds_our_capital(g, pid)
            || g.player_city_ids(pid)
                .iter()
                .any(|cid| g.cities[cid].original_owner != pid)
        {
            return false;
        }
        g.players.iter().any(|other| {
            let id = other.id;
            id != pid && !other.is_minor && !other.is_barbarian && !other.is_free_city
                && !g.same_team(pid, id)
                && !g.is_at_war(pid, id)
                // No contact means no target. Never inspect the strength of
                // an unmet rival. Once met, keep a lead for the campaign.
                && (!g.has_met(pid, id) || (other.alive && g.military_power(pid) <= g.military_power(id)))
        })
    }

    /// See the module. Runs once a turn, before the turn reads its target.
    pub(super) fn hand_over_a_stalled_conquest(&mut self, g: &Game, pid: usize) {
        if !self.stalled_conquest_takes_science
            || self.victory_target != Some(VictoryTarget::Domination)
        {
            return;
        }
        if self.stalled_duel_can_score(g, pid) {
            think!(self.journal(), Strategy, Strategy,
                   "Playing the quiet duel for Score";
                   "stalled-conquest-takes-science: no captured city or known military lead by turn {}, score counts on turn {}",
                   g.turn, g.max_turns);
            self.retarget(VictoryTarget::Score);
            return;
        }
        if g.turn < g.standard_duration(STALLED_CONQUEST_STANDARD)
            || !self.phase_specialization_active(g)
            || Self::holds_a_rival_capital(g, pid)
        {
            return;
        }
        let Some(lane) = Self::stalled_conquest_lane(g) else {
            return;
        };
        think!(self.journal(), Strategy, Strategy,
               "Handing the Domination lane to {}", lane.as_str();
               "stalled-conquest-takes-science: turn {} and no rival capital is ours; a Domination victory needs every one",
               g.turn);
        self.retarget(lane);
    }
}

#[cfg(test)]
mod tests;
