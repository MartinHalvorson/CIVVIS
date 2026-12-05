//! `duel-lead-keeps-the-offensive`: in a two-civilization world, a
//! threatened city puts a war into Recovery only while our army is short of
//! [`DUEL_LEAD_POWER_RATIO`] times the one rival's, not the
//! `RECOVERY_THREAT_POWER_RATIO` (2.0) that `recovery-needs-the-deficit`
//! asks of a six-player world.
//!
//! ## Why
//!
//! T11 duel civvis-t11-20261204T230639Z (Lv 8 Deity, 2P Pangaea, Domination
//! and Score only, Trajan against Australia): at war from t60 to t207, the
//! plan read "Recovery | at war and losing ground at home" on 79 of its 93
//! grand-strategy readings while our power stood at 549 against 281 (t95),
//! 614 / 452 (t113), 570 / 296 (t138) and 1081 / 737 (t164). Australia held
//! two cities at t80 (power 68 against our 480). Every one of those readings
//! fired on a threatened frontier city, and under Recovery
//! `recovery-holds-the-muster` kept every Siege row home ("no muster for
//! Sydney while the plan reads Recovery; the army stays home", 79 lines).
//! Brisbane fell in the one Conquest window (t75-t94); the capital was never
//! besieged. Australia re-armed, declared again at t219 and took Rome at t222:
//! in a 2P game that is the Conquest loss. Ostia (population 15) fell at t193
//! with the plan in Recovery at 853 power against 522, so the posture did not
//! save the city it was written around either.
//!
//! Over the 2P runs on disk (T9 and T11, 2026-12-03..05), 36 of the 108
//! grand-strategy readings taken at 1.25x the rival's power or more read
//! Recovery, every one of them "losing ground at home"; six-player runs read
//! 24 of 262.
//!
//! The 2.0 bar is a six-player measurement: over October 4-5 a Recovery turn
//! at twice the strongest rival's power or more lost a city within five turns
//! 4 times in 82, against 110 in 807 under parity. In a six-player world the
//! strongest rival is one of five armies that can join; in a duel it is the
//! whole opposition, so the power reading is complete and a lead of a quarter
//! is a lead. Nothing measured the band between 1.25x and 2x.
//!
//! ## What the gene does
//!
//! Only in a world whose roster holds exactly two majors (the seat and one
//! rival, whoever is alive; city-states, the Free Cities and the Barbarians
//! do not count): while our power is at least [`DUEL_LEAD_POWER_RATIO`] times
//! the opponent `assess` already compares against, a threatened city (or one
//! `war-threat-holds-recovery` still counts as threatened) does not put the
//! plan into Recovery. The threatened city is still named on the plan, so the
//! Objective Board's Defend rows and `besieged_city_item` answer it as
//! before; the plan falls through to the arms below (a finishing capital, the
//! lane), and the Siege rows `recovery-holds-the-muster` would hold home stay
//! on.
//!
//! The same lead also shuts `unchosen-war-takes-the-first-peace`'s early
//! white peace. That gate's finding is a war declared by an aggressor at 2.4x
//! our army; a duel we lead is the reverse. T11 duel
//! civvis-t11-20261205T004609Z (Lv 8 Deity, Byzantium): Byzantium declared at
//! t57, the plan read Recovery at t61 on 223 power against 143, and at t76 we
//! offered the peace on 339 against 251 ("no siege of ours against them is
//! feasible"); Byzantium re-armed, declared again at t106, took four cities
//! and the capital at t167 on 1,592 power against our 196.
//!
//! Below the ratio, behind on power, or in any world with a third major,
//! nothing changes. Journal: "duel-lead-keeps-the-offensive:" (the plan) and
//! the early peace gate's "duel-lead-keeps-the-offensive: we lead the one
//! rival".

use super::*;

/// Our army over the one rival's from which a threatened city no longer
/// pulls a two-civilization war into Recovery. The same 1.25 at which the
/// power-gap arm of `assess` already stops calling a war lost.
pub(super) const DUEL_LEAD_POWER_RATIO: f64 = 1.25;

/// Whether `pid` plays in a two-civilization world: the roster holds exactly
/// two majors, alive or not, and `pid` is one of them.
pub(super) fn two_major_world(g: &Game, pid: usize) -> bool {
    let majors = |p: &crate::game::Player| !p.is_minor && !p.is_barbarian && !p.is_free_city;
    g.players.get(pid).is_some_and(majors) && g.players.iter().filter(|p| majors(p)).count() == 2
}

impl AdvancedAi {
    /// `duel-lead-keeps-the-offensive`: whether a threatened city leaves this
    /// war out of Recovery, our army at `my_power` against `opponent_power`.
    /// `false` with the gene off.
    pub(super) fn duel_lead_keeps_the_offensive_at(
        &self,
        g: &Game,
        pid: usize,
        my_power: f64,
        opponent_power: f64,
    ) -> bool {
        self.duel_lead_keeps_the_offensive
            && two_major_world(g, pid)
            && my_power >= DUEL_LEAD_POWER_RATIO * opponent_power.max(1.0)
    }
}

#[cfg(test)]
mod tests;
