//! `losing-war-skips-expansion`: a major war we are losing never hands the
//! plan to Expansion.
//!
//! Shipped, `assess` puts a war into Recovery on the power gap (our army
//! under four fifths of the opponent's) until `bounded-recovery` calls the
//! posture stale, `RECOVERY_POSTURE_LIMIT` standard turns into the war (12 on
//! Online speed). A Science seat never takes the power-gap arm at all. From
//! then on the ladder falls through to the lane, and inside the first half of
//! the game the lane reads "the first half is reserved for expansion and
//! defense": the plan walks Settlers into the war and drops Recovery's
//! military weights while the enemy army is still two to four times ours.
//!
//! The Indefinite Benchmarking Tourney's reviewer named it in 3 of 40 Lv 8
//! games on 2026-12-06 (`grand-strategy-flips-expansion-during-losing-war`):
//! - 000650Z (Science seat): Sumeria declared at t25; Expansion from t39 at
//!   94 against 179, Recovery only again at t67 (218 against 365), Angkor
//!   Thom fell at t77;
//! - 055424Z: the Ottomans' war from t37; Recovery to Expansion at t45, 12
//!   turns in, at 120 against 411; one city founded in 19 turns while power
//!   fell to 196 against 533;
//! - 082039Z: Persia's war from t46; Expansion at t54, 12 turns in, at 148
//!   against 504; no city founded after t51, Yiyang stormed at t79.
//!
//! With the gene on, an assessment that lands on Expansion while a major war
//! (not our own raid) is running and our power is still under four fifths of
//! the opponent's holds Recovery instead. Every other lane the stale bound
//! releases to (Science, Culture, a counter, Conquest) is untouched, so this
//! is bounded by the expansion window and by the war: peace, or an army that
//! closes the gap, releases the plan exactly as shipped. Off, nothing moves.

use super::*;

/// Whether an Expansion plan is a losing war the empire should defend
/// instead. `major_war` is a running major war that is not our own raid;
/// the ratio is the shipped power-gap arm's.
pub(super) fn expansion_in_a_losing_war(
    strategy: GrandStrategy,
    major_war: bool,
    my_power: f64,
    opponent_power: f64,
) -> bool {
    strategy == GrandStrategy::Expansion && major_war && my_power * 1.25 < opponent_power
}

impl AdvancedAi {
    /// See the module. Returns the plan unchanged with the gene off.
    pub(super) fn losing_war_skips_expansion_for(
        &self,
        strategy: GrandStrategy,
        because: &'static str,
        major_war: bool,
        my_power: f64,
        opponent_power: f64,
    ) -> (GrandStrategy, &'static str) {
        if !self.losing_war_skips_expansion
            || !expansion_in_a_losing_war(strategy, major_war, my_power, opponent_power)
        {
            return (strategy, because);
        }
        think!(self.journal(), Strategy, Detail,
               "losing-war-skips-expansion: the war stays in Recovery";
               "the plan read Expansion, but power {my_power:.0} is under four fifths of the \
                opponent's {opponent_power:.0}; Settlers wait for peace or the army");
        (GrandStrategy::Recovery, "a losing war is no time to expand")
    }
}

#[cfg(test)]
mod tests;
