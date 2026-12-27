//! `stalled-expansion-hands-over-the-lane`: an assigned victory lane whose
//! settling has stalled leaves the Expansion half of its plan for its lane.
//!
//! With an assigned lane, `assess` reads Expansion ("the first half is
//! reserved for expansion and defense") while the empire holds fewer cities
//! than it wants and a site remains, until `phase_specialization_active`
//! turns on at half the clock (turn 125 of 250). Expansion weighs a beaker at
//! 1.2 against the Science lane's 4.2 and takes the expansion districts,
//! Great People and policies. The genes that ended it earlier at a fixed
//! clock or a fixed city count (`science-specializes-earlier`,
//! `science-core-ends-expansion`, `campus-through-expansion`) were cut by the
//! operator on 2026-11-28, and `lane-once-taken-holds` only holds a lane the
//! plan has already taken.
//!
//! The Indefinite Benchmarking Tourney's reviewer named the parked Science
//! lane (`science-lane-parked-for-expansion-until-t85`) in 6 of 40 games
//! played after `lane-once-taken-holds` was armed. It was on in all six and
//! never fired: each read Expansion from t1, so no lane was ever taken. Where
//! Expansion was still founding cities the waiting at least bought them
//! (130826Z: 12 cities by t113). Where it had stopped, it bought nothing:
//! - civvis-t7-20261128T142328Z (Lv 6, defeat): 4 cities from t52 to t100,
//!   Expansion to t129; 1 Campus at t100, science 35.6 against 145.3;
//! - civvis-t7-20261128T133512Z (Lv 8): 3 cities from t53 to t82, Expansion
//!   to t127; no Campus at t75, science 12.0 against 98.5;
//! - civvis-t7-20261128T130826Z (Lv 8): 4 cities from t38 to t62.
//!
//! So the plan reads the settling itself: once the empire holds a core of
//! [`EXPANSION_STALL_CORE_CITIES`] and its city count has not risen for
//! [`EXPANSION_STALL_TURNS`] standard turns (20 on Online), the plan follows
//! its lane. Settling does not need the plan to read Expansion: the Settler
//! pipeline reads `plan.desired_cities` and its payback window, which this
//! gene leaves alone. With the gene on and no `lane-once-taken-holds`, a new
//! city restarts the clock and the plan returns to Expansion; with both, the
//! lane holds. Recovery, denial and every branch above the lane still answer
//! first. Domination keeps its own army-checked hand-over. Off, nothing
//! moves and no state is kept.

use super::*;

/// Standard-speed turns without a new city after which settling counts as
/// stalled: 20 turns on Online, where the reviewed games sat 24-48.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn EXPANSION_STALL_TURNS() -> u32 { crate::ai::knobs::u(649, 30) }

/// The cities a lane holds before a stall hands the plan over: the smallest
/// core the reviewed stalls sat on.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn EXPANSION_STALL_CORE_CITIES() -> usize { crate::ai::knobs::z(648, 3) }

impl AdvancedAi {
    /// See the module: an assigned lane other than Domination, holding its
    /// core, whose city count has not risen for the stall window. False with
    /// the gene off.
    pub(super) fn stalled_expansion_hands_over_for(
        &self,
        g: &Game,
        target: VictoryTarget,
        cities: usize,
    ) -> bool {
        self.stalled_expansion_hands_over_the_lane
            && target != VictoryTarget::Domination
            && cities >= EXPANSION_STALL_CORE_CITIES()
            && self
                .stalled_expansion_clock
                .get()
                .is_some_and(|(_, since)| {
                    g.turn.saturating_sub(since) >= g.standard_duration(EXPANSION_STALL_TURNS())
                })
    }

    /// `assess` saw this seat hold `cities`: a new high starts the clock
    /// over. A lost city does not, and neither does founding it again. Kept
    /// only with the gene on.
    pub(super) fn note_city_count(&self, g: &Game, cities: usize) {
        if !self.stalled_expansion_hands_over_the_lane {
            return;
        }
        match self.stalled_expansion_clock.get() {
            Some((most, _)) if cities <= most => {}
            _ => self.stalled_expansion_clock.set(Some((cities, g.turn))),
        }
    }
}

#[cfg(test)]
mod tests;
