//! `congress-cartography-outranks-the-plan`: a Congress seat's way to
//! Cartography is worth [`CONGRESS_CARTOGRAPHY_VALUE`], three times the
//! charting credit, while a living major is unmet.
//!
//! **Why (live T11 Deity, Online, Small Continents, 6 majors, Diplomatic
//! victory on).** `congress-seat-charts-the-rivals` makes a seat that races
//! the Congress a charting seat while a living major is unmet, because the
//! ballot offers only majors it has met and a vote that misses the result is
//! a lost Diplomatic Victory point. Its hull parts act; its research credit
//! did not move a frame when it shipped, and live it still does not.
//! Research ranks a technology at `(value + 35) / sqrt(cost)`
//! (`AdvancedAi::tech_value`), so the credit's 300 is worth 12 on Cartography
//! (cost 600), 17 on Buttress and 21 on Shipbuilding, while a lane plan's
//! mid-game picks score 30 to 50.
//! - civvis-t11-20261205T234131Z (Saladin, Religion seat, genome with
//!   `congress-seat-charts-the-rivals`): research took Education over
//!   Cartography 31 to 29 at t111, chose Cartography at t119 and knew it at
//!   t128. Its Galleys, laid down at Buttress from t90, could not cross Ocean
//!   until then; its Caravel claims came at t139 and t149 and it met its last
//!   major at t161.
//!   The t133 session's result was that major's, the seat's vote missed it,
//!   and it lost to a Science victory at t181 on 19 points.
//! - Before the charting gene, civvis-t11-20261205T120625Z and 171031Z both
//!   met the t112 winner at t113, one turn late, and lost on 19 points; they
//!   knew Cartography at t103 and t113.
//!
//! **What the gene does.** While `congress-seat-charts-the-rivals`'s research
//! credit is due (the Diplomatic victory on, from turn 70 Online, a living
//! major unmet: [`AdvancedAi::congress_seat_charting_research_due`]), each
//! technology on the way to Cartography is worth [`CONGRESS_CARTOGRAPHY_VALUE`]
//! more instead of `CARTOGRAPHY_VALUE`, for the lane charting seat and for a
//! Religion founder charting under `religion-seat-charts-the-rivals` alike.
//! The other gates of the credit stand: the empire touches water, Cartography
//! is not known and the technology leads to it. While
//! `statue-road-takes-celestial-navigation` still credits Celestial
//! Navigation (the Statue's Harbor, four points, a 120-cost node), the
//! charting credit stays at `CARTOGRAPHY_VALUE`, so the Statue's road comes
//! first. Once every living major is met, nothing changes. Off, nothing
//! changes.
//!
//! **Replayed** on 54 research choices of seven Diplomatic-on Deity games of
//! 2026-12-05, the three losses above and four wins (each the turn's first
//! state frame, from turn 70 to the live Cartography, with
//! fewer than five rivals met; the run's own genome plus
//! `congress-seat-charts-the-rivals`): the pick changes on 3, all toward
//! Cartography. 234131Z t111 Education to Cartography; 120625Z t80 Education
//! to Buttress (it knew Cartography at t103); the win 195125Z t100 Education
//! to Cartography. The other 51 stand: the war's modernization goal
//! (234131Z t87-107), a step already on the way or Cartography itself, the
//! Statue's road, or a pick the credit does not reach (a seat with no coastal
//! city). A build without the Statue's stand-down also turned 234131Z t72
//! from Celestial Navigation to Mathematics; with it, that pick stands.

use super::*;

/// What a step toward Cartography is worth to a Congress seat with a living
/// major unmet: three times `CARTOGRAPHY_VALUE`, so Cartography itself ranks
/// at about 37 more and its cheaper steps at 52-64 more.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn CONGRESS_CARTOGRAPHY_VALUE() -> f64 { crate::ai::knobs::f(345, 900.0) }

impl AdvancedAi {
    /// The Congress seat's Cartography credit: [`CONGRESS_CARTOGRAPHY_VALUE`]
    /// while the gene is on, `congress-seat-charts-the-rivals`'s research
    /// credit is due and the Statue's road has no Celestial Navigation left to
    /// credit, else `None`. The caller has checked the credit's other gates
    /// (coast, Cartography unknown, a step toward it).
    pub(super) fn congress_cartography_credit(&self, g: &Game, pid: usize) -> Option<f64> {
        (self.congress_cartography_outranks_the_plan
            && self.congress_seat_charting_research_due(g, pid)
            && self.statue_road_research_value(g, pid, "celestial_navigation") == 0.0)
            .then_some(CONGRESS_CARTOGRAPHY_VALUE())
    }
}

#[cfg(test)]
mod tests;
