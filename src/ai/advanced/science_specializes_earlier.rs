//! `science-specializes-earlier`: an assigned Science lane leaves the
//! development half at a third of the clock, as an assigned Culture lane
//! already does, instead of halfway.
//!
//! With an assigned lane, the grand strategy reads Expansion while the empire
//! holds fewer cities than it wants and a site remains, until
//! `phase_specialization_active` turns on at half the clock (turn 125 of
//! 250). Expansion weighs a beaker at 1.2 against the Science lane's 4.2,
//! names the Commercial Hub its district and the Merchant its Great Person,
//! and takes the expansion government and policy lists.
//! `campus-through-expansion` already gives a Science seat's Campus family the
//! lane's weights inside Expansion; everything else stays on Expansion's.
//!
//! Measured on the live Immortal 6p Continents seat (2026-11-02/03, 31
//! games):
//! - The seat never reached its city target (8-10 wanted, a median of 5 held
//!   at t100), so Expansion lasted to the halfway clock: 55% of the logged
//!   strategy turns. Every decided game was lost to a rival's science victory
//!   at t188-215.
//! - Even the best game was level on techs at t100 but six behind at t150. It
//!   built its Spaceport at t170 and finished its fourth launch at t214; the
//!   winner was done at t215.
//! - Religion seats that lost the Prophet race were handed to Science at
//!   about t40 and then waited in Expansion to t125 too.
//!
//! The Culture lane's tourism buildup has started at the first third since it
//! was written. Under this gene the Science lane's starts there as well. The
//! clock and every other lane are unchanged; off, nothing moves.

use super::*;

impl AdvancedAi {
    /// See the module: an assigned Science lane past the first third of the
    /// game clock. False with the gene off, for any other lane, or on an
    /// unclocked game.
    pub(super) fn science_buildup(&self, g: &Game) -> bool {
        if self.commits_to_science_sooner(g) {
            return true;
        }
        if !self.science_specializes_earlier
            || self.victory_target != Some(VictoryTarget::Science)
            || g.max_turns == 0
        {
            return false;
        }
        let limit = g.max_turns.min(g.game_speed.turn_limit());
        let large_multi_major = self.plays_planning_rules()
            && g.map.width >= 80
            && g.players
                .iter()
                .filter(|player| player.alive && player.is_major())
                .count()
                >= 6;
        if large_multi_major {
            g.turn.saturating_mul(5) >= limit.saturating_mul(2)
        } else {
            g.turn.saturating_mul(3) >= limit
        }
    }

    /// EXPERIMENT: a Science seat at a league table of ten, where the race ends near turn
    /// 150 and not 250, leaves the development half at turn 75, half of that race
    /// (`exp_commit`), or with `exp_commit_sooner` beside it at turn 50, a third. Asked on
    /// the seat's own turn, so the player who moves is the seat.
    fn commits_to_science_sooner(&self, g: &Game) -> bool {
        let pid = g.current;
        let held = |coin: &str| {
            (g.players.get(pid)).is_some_and(|player| player.counters.contains_key(coin))
        };
        let from = match (held("exp_commit"), held("exp_commit_sooner")) {
            (false, _) => return false,
            (true, false) => 75,
            (true, true) => 50,
        };
        g.turn >= from && self.plays_the_league_space_race(g, pid)
    }
}

#[cfg(test)]
mod tests;
