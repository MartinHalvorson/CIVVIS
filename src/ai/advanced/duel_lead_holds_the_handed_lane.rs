//! `duel-lead-holds-the-handed-lane`: once `duel-lead-hands-over-the-lane`
//! has handed a two-civilization Domination seat from Expansion to its lane
//! (our army at [`DUEL_LEAD_POWER_RATIO`] times the one rival's), the lane
//! keeps the plan while our power stays at
//! [`DUEL_HANDED_LANE_RELEASE_RATIO`] times the rival's or more. Below that
//! the latch lets go and the hand-over needs the full quarter's lead again.
//!
//! ## Why
//!
//! The bench reviewer named `conquest-lane-parked-for-expansion` in 14 of 40
//! reviewed games. In most of them the army never led (our power at 0.15-0.79
//! times the rival's on every Expansion reading from t40), which no plan
//! switch can answer. One game shows the hand-over itself letting go:
//!
//! - civvis-t11-20261208T045702Z (Lv 8, Deity duel, both hand-over genes
//!   armed): t88 "Grand strategy: conquest | following the assigned victory
//!   lane", 501 power against Inca's 400 (1.25x). The campaign staged 441
//!   of the 443 strength Coba's Siege row asked for on its ring by t91. At
//!   t93 the reading was 525 against 445 (1.18x), under the 1.25x bar, and
//!   the plan went back to "Expansion | the first half is reserved for
//!   expansion and defense" (t98: 512 against 437, 1.17x, still Expansion).
//!   Friendship was offered to Inca at t99, which forbids the war. By t103
//!   Inca stood at 741; the game was lost at t121 with no city taken.
//!
//! A single bar for entering and leaving makes the plan flap on a 5% wobble
//! in either army's strength. Every reading in that window still led the
//! rival. A latch with a lower release bar is the usual answer: the lane
//! that was handed over on a real lead keeps the plan while the lead lasts,
//! and lets go once it is gone.
//!
//! ## What the gene does
//!
//! It carries `duel-lead-hands-over-the-lane` (the gene works alone or with
//! it), so the same two-major world, Domination lane, opening-band cities
//! and met, reachable rival are required. When the hand-over fires the
//! latch is set; while it is set the bar is
//! [`DUEL_HANDED_LANE_RELEASE_RATIO`] instead of [`DUEL_LEAD_POWER_RATIO`].
//! A reading below the release bar clears it. The campaign's own
//! declaration gates (edge, breaker, breach, coalition) are untouched, and
//! every branch above the lane (Recovery, denial) still answers first.
//! Journal: "duel-lead-holds-the-handed-lane:".

use super::duel_lead_keeps_the_offensive::DUEL_LEAD_POWER_RATIO;
use super::*;

/// The lead a handed duel lane must keep: a tenth over the one rival.
/// 045702Z's two fallback readings stood at 1.18x and 1.17x.
#[allow(non_snake_case)]
#[inline(always)]
pub(super) fn DUEL_HANDED_LANE_RELEASE_RATIO() -> f64 { crate::ai::knobs::f(513, 1.10) }

impl AdvancedAi {
    /// The power ratio the duel hand-over asks for: the release bar while
    /// this gene holds a latched hand-over, the quarter's lead otherwise.
    pub(super) fn duel_hand_over_bar(&self) -> f64 {
        if self.duel_lead_holds_the_handed_lane && self.duel_lane_handed.get() {
            DUEL_HANDED_LANE_RELEASE_RATIO()
        } else {
            DUEL_LEAD_POWER_RATIO()
        }
    }

    /// Record whether the duel hand-over fired on this reading. State is
    /// kept only with the gene on, so the stock agent carries none.
    pub(super) fn note_duel_hand_over(&self, fired: bool) {
        if self.duel_lead_holds_the_handed_lane {
            self.duel_lane_handed.set(fired);
        }
    }
}

#[cfg(test)]
mod tests;
