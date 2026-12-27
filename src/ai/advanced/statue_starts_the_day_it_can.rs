//! `statue-starts-the-day-it-can`: the Statue of Liberty is claimed the first
//! turn a city can build it, past the claim's 30-turn bar and in an empire of
//! fewer than three cities.
//!
//! **Why (374 simulated Emperor games against RHAI-strength rivals, every
//! victory on, 2026-12-23).** Our seat lived to the end of 127 and won 28, all
//! by Diplomacy. Of the 99 it lived through and lost, at a median turn 165,
//! 67 ended within three of the twenty points. Among the living, 19 of 35 with
//! a wonder's points won, and 9 of 92 without.
//!
//! In the 91 of those games whose Statue road was recorded:
//!
//! - 58 seats had both the Harbor and Civil Engineering, at a median turn 119
//!   with 43 turns still to come, enough at 17 Production a turn;
//! - 28 of them waited ten turns or more to start and 10 never did. The claim
//!   takes nothing slower than
//!   [`DIPLO_WONDER_MAX_TURNS`](super::diplo_wonder_claim::DIPLO_WONDER_MAX_TURNS),
//!   and the city beside the Harbor makes 10-25 Production, so 620 is out of
//!   reach of the bar until late;
//! - 25 of the lost seats started it and did not finish, some within a few
//!   turns of the end.
//!
//! `statue-claim-counts-to-twenty` passes the bar only once the points make
//! twenty as the wonder lands, which is about turn 150. But the four points
//! are worth two Congress sessions whenever they land: they bring the
//! twentieth point 40 turns nearer on Online.
//!
//! **What it does.** The wonder claim (`diplo_wonder_item`) also takes a
//! wonder that pays [`DIPLO_FINISHER_POINTS`] or more when it lands before the
//! turn limit and within [`STATUE_PATIENCE_STANDARD_TURNS`], and it does not
//! ask for `DIPLO_WONDER_MIN_CITIES`. The claim's other rules stand: never in a
//! threatened or freshly struck city, never ahead of a defender or a head that
//! may not wait, and past the bar only in the city that finishes it soonest or
//! nearly so. Off, nothing changes.
//!
//! **Measured (825 paired Deity maps, every victory on, against the
//! `firaxis-faithful` chairs, Science and Diplomatic seats, 2026-12-23).** On
//! top of the live strategies of the day, wins went from 401 to 421: 30 maps
//! gained, 10 lost, z 3.2. The Statue started a median 7 turns sooner and wins
//! came 2.7 turns sooner. Against RHAI-strength rivals (54 Emperor maps) it
//! changed nothing: those seats lose cities faster than they build it.

use super::diplo_wonder_claim::DIPLO_FINISHER_POINTS;
use super::*;

/// The slowest Statue this gene starts, in standard turns (60 on Online).
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn STATUE_PATIENCE_STANDARD_TURNS() -> u32 { crate::ai::knobs::u(1670, 90) }

impl AdvancedAi {
    /// Whether the claim starts a wonder worth `points`, `turns` from done
    /// with `clock` turns left, whatever its 30-turn bar says. False with the
    /// gene off or with Diplomatic Victory off.
    pub(super) fn statue_starts_today(
        &self,
        g: &Game,
        points: f64,
        turns: f64,
        clock: f64,
    ) -> bool {
        self.statue_starts_the_day_it_can
            && g.victory_conditions.diplomatic
            && points >= DIPLO_FINISHER_POINTS()
            && turns <= clock
            && turns <= f64::from(g.standard_duration(STATUE_PATIENCE_STANDARD_TURNS()))
    }
}

#[cfg(test)]
mod tests;
