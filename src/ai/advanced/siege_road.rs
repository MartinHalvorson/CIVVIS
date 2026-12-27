//! Whether a civilization whose closed borders shut a land road reads weak
//! enough to declare on: the reading `racer-blocker-declares` takes (see
//! `advanced/silent_counter.rs`).

use super::AdvancedAi;
use crate::game::Game;

#[cfg(test)]
mod tests;

/// `closed-border-blocker-declares`: our military over a blocker's steady
/// reading (and its suzerain's, for a city-state) at or over which its
/// closed borders are declared on: the blocker at half our power or under.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn BLOCKER_POWER_RATIO() -> f64 { crate::ai::knobs::f(98, 2.0) }

impl AdvancedAi {
    /// `closed-border-blocker-declares`: whether `blocker` may be declared on
    /// for its closed borders: alive, at peace with us and a legal campaign
    /// target (met, no friendship or alliance, a city-state not ours or a
    /// friend's), with our military [`BLOCKER_POWER_RATIO`] times its steady
    /// reading and [`super::one_war::CRUSHING_PEAK_FLOOR`] times its 30-turn
    /// peak. A city-state's suzerain, when it has one at peace with us, must
    /// read as weak too: its war comes with the city-state's.
    pub(super) fn closed_border_blocker_is_weak(
        &self,
        g: &Game,
        pid: usize,
        blocker: usize,
    ) -> bool {
        let Some(player) = g.players.get(blocker) else {
            return false;
        };
        if blocker == pid
            || !player.alive
            || player.is_barbarian
            || g.is_at_war(pid, blocker)
            || !self.campaign_target_legal(g, pid, blocker)
        {
            return false;
        }
        let ours = g.military_power(pid);
        let weak = |rival: usize| {
            ours >= BLOCKER_POWER_RATIO() * self.steady_rival_power(g, rival).max(1.0)
                && ours
                    >= super::one_war::CRUSHING_PEAK_FLOOR()
                        * self.peak_rival_power(g, rival).max(1.0)
        };
        weak(blocker)
            && (!player.is_minor
                || g.suzerain_of(blocker)
                    .is_none_or(|suzerain| g.is_at_war(pid, suzerain) || weak(suzerain)))
    }
}
